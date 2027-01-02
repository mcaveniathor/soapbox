// Denoiser for Solari's ray-traced lighting (see denoise.rs).
//
// Solari leaves a few noisy samples per pixel in the main texture. This
// works on the lighting alone ("demodulated": divided by the surface colour)
// so that blurring it never smears texture or colour edges:
//
// 1. `temporal`: reproject last frame's lighting with the motion vectors and
//    blend this frame in, over up to MAX_HISTORY frames. History is thrown
//    away where the surface under the pixel changed (normal or distance).
// 2. `atrous`, three times with growing gaps: an edge-aware blur that only
//    mixes pixels on the same surface with similar brightness. How hard it
//    blurs falls off as the history gets longer, so a settled image keeps
//    its sharp shadows. The first pass's result becomes next frame's history.
//    The last pass multiplies the surface colour back in and writes the
//    main texture.
//
// Glossy surfaces (the window glass) reflect the scene, and a reflection
// doesn't move with the surface's motion vectors or share its neighbours'
// lighting. So they keep only a few frames of history, and blur only with
// other glossy pixels of very similar brightness, in the finest pass only:
// the reflection stays sharp.

import bevy_pbr::deferred::types::{unpack_24bit_normal, unpack_flags, DEFERRED_FLAGS_FOG_ENABLED_BIT, DEFERRED_FLAGS_UNLIT_BIT};
import bevy_pbr::render::{fog, mesh_view_types};
import bevy_pbr::render::rgb9e5::rgb9e5_to_vec3_;
import bevy_render::utils::octahedral_decode;
import bevy_render::view::View;

struct Params {
    // Gap between taps of the blur, in pixels.
    step: i32,
    // 1 on the last blur pass: write the result to the main texture.
    final_pass: u32,
    _pad0: u32,
    _pad1: u32,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var gbuffer: texture_2d<u32>;
@group(0) @binding(2) var depth_buffer: texture_depth_2d;
@group(0) @binding(3) var motion_vectors: texture_2d<f32>;
@group(0) @binding(4) var view_target: texture_storage_2d<rgba16float, read_write>;
// Lighting in: rgb, history length in a.
@group(0) @binding(5) var input: texture_2d<f32>;
// Surface in: world normal in xyz, distance from the camera in w (0 for sky).
@group(0) @binding(6) var input_aux: texture_2d<f32>;
@group(0) @binding(7) var output: texture_storage_2d<rgba16float, write>;
@group(0) @binding(8) var output_aux: texture_storage_2d<rgba32float, write>;
@group(0) @binding(9) var<uniform> params: Params;

@group(0) @binding(10) var<uniform> mist: mesh_view_types::Fog;
@group(0) @binding(11) var<uniform> lights: mesh_view_types::Lights;

// Solari skips the forward pass. Apply distance fog once, outside the lighting history.
fn distance_fog(color: vec4<f32>, s: Surface) -> vec4<f32> {
    var scattering = vec3(0.0);
    if mist.directional_light_color.a > 0.0 {
        let direction = normalize(s.position - view.world_position);
        for (var i = 0u; i < lights.n_directional_lights; i++) {
            let light = lights.directional_lights[i];
            let alignment = max(dot(direction, light.direction_to_light), 0.0);
            scattering += pow(alignment, mist.directional_light_exponent) * light.color.rgb * view.exposure;
        }
    }
    switch mist.mode {
        case mesh_view_types::FOG_MODE_LINEAR: { return fog::linear_fog(mist, color, s.distance, scattering); }
        case mesh_view_types::FOG_MODE_EXPONENTIAL: { return fog::exponential_fog(mist, color, s.distance, scattering); }
        case mesh_view_types::FOG_MODE_EXPONENTIAL_SQUARED: { return fog::exponential_squared_fog(mist, color, s.distance, scattering); }
        case mesh_view_types::FOG_MODE_ATMOSPHERIC: { return fog::atmospheric_fog(mist, color, s.distance, scattering); }
        default: { return color; }
    }
}

const MAX_HISTORY: f32 = 32.0;
const GLOSSY_HISTORY: f32 = 8.0;
// Perceptual roughness below which a surface counts as glossy.
const GLOSSY_ROUGHNESS: f32 = 0.3;
// Below this the surface colour is too dark to divide by safely.
const MIN_ALBEDO: f32 = 0.03;

struct Surface {
    normal: vec3<f32>,
    position: vec3<f32>,
    distance: f32,
    albedo: vec3<f32>,
    emissive: vec3<f32>,
    flags: u32,
}

fn view_size() -> vec2<u32> {
    return vec2<u32>(view.main_pass_viewport.zw);
}

fn world_position(px: vec2<u32>, depth: f32) -> vec3<f32> {
    let uv = (vec2<f32>(px) + 0.5) / vec2<f32>(view_size());
    let ndc = (uv - vec2(0.5)) * vec2(2.0, -2.0);
    let p = view.world_from_clip * vec4(ndc, depth, 1.0);
    return p.xyz / p.w;
}

fn load_surface(px: vec2<u32>, depth: f32) -> Surface {
    let g = textureLoad(gbuffer, px, 0);
    let base = unpack4x8unorm(g.r);
    // Diffuse colour for non-metals, reflection colour for metals: the base colour either way.
    let albedo = pow(base.rgb, vec3(2.2));
    let position = world_position(px, depth);
    return Surface(
        octahedral_decode(unpack_24bit_normal(g.a)),
        position,
        length(position - view.world_position),
        max(albedo, vec3(MIN_ALBEDO)),
        rgb9e5_to_vec3_(g.g),
        unpack_flags(g.a),
    );
}

fn is_glossy(px: vec2<u32>) -> bool {
    return unpack4x8unorm(textureLoad(gbuffer, px, 0).r).a < GLOSSY_ROUGHNESS;
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

@compute @workgroup_size(8, 8, 1)
fn temporal(@builtin(global_invocation_id) id: vec3<u32>) {
    let px = id.xy;
    let size = view_size();
    if any(px >= size) { return; }

    let depth = textureLoad(depth_buffer, px, 0);
    if depth == 0.0 {
        textureStore(output, px, vec4(0.0));
        textureStore(output_aux, px, vec4(0.0));
        return;
    }
    let s = load_surface(px, depth);
    let color = textureLoad(view_target, px).rgb;
    let lighting = max(color - s.emissive, vec3(0.0)) / s.albedo;

    // Bilinear reprojection, keeping only taps that saw the same surface.
    let uv = (vec2<f32>(px) + 0.5) / vec2<f32>(size);
    let prev = (uv - textureLoad(motion_vectors, px, 0).xy) * vec2<f32>(size) - 0.5;
    let base = vec2<i32>(floor(prev));
    let f = fract(prev);
    var history = vec4(0.0);
    var weight = 0.0;
    for (var i = 0; i < 4; i++) {
        let o = vec2<i32>(i & 1, i >> 1);
        let q = base + o;
        if any(q < vec2(0)) || any(q >= vec2<i32>(size)) { continue; }
        let aux = textureLoad(input_aux, q, 0);
        let h = textureLoad(input, q, 0);
        let same = aux.w > 0.0 && h.a > 0.0 && dot(aux.xyz, s.normal) > 0.9
            && abs(aux.w - s.distance) < 0.03 * s.distance;
        if !same { continue; }
        let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        history += h * w;
        weight += w;
    }

    var result: vec4<f32>;
    if weight > 0.01 {
        history /= weight;
        let count = min(history.a + 1.0, select(MAX_HISTORY, GLOSSY_HISTORY, is_glossy(px)));
        // Damp fireflies: one sample can't be far brighter than what's been seen here.
        var sample = lighting;
        let cap = 8.0 * luminance(history.rgb) + 0.02;
        let l = luminance(sample);
        if count > 4.0 && l > cap { sample *= cap / l; }
        result = vec4(mix(history.rgb, sample, 1.0 / count), count);
    } else {
        result = vec4(lighting, 1.0);
    }
    textureStore(output, px, result);
    textureStore(output_aux, px, vec4(s.normal, s.distance));
}

// B3-spline weights for the 5x5 a-trous kernel.
const KERNEL = array<f32, 3>(0.375, 0.25, 0.0625);

@compute @workgroup_size(8, 8, 1)
fn atrous(@builtin(global_invocation_id) id: vec3<u32>) {
    let px = id.xy;
    let size = view_size();
    if any(px >= size) { return; }

    let center = textureLoad(input, px, 0);
    let aux = textureLoad(input_aux, px, 0);
    if aux.w == 0.0 {
        // Sky (or no surface): nothing to filter, and the main texture stays as it is.
        textureStore(output, px, center);
        return;
    }
    let depth = textureLoad(depth_buffer, px, 0);
    let position = world_position(px, depth);
    let lc = luminance(center.rgb);
    // Expected noise falls with the square root of the frames averaged.
    let glossy = is_glossy(px);
    let sigma = select(2.0, 1.0, glossy) * (lc + 0.01) / sqrt(max(center.a, 1.0));

    var sum = vec3(0.0);
    var total = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let q = vec2<i32>(px) + vec2(x, y) * params.step;
            if any(q < vec2(0)) || any(q >= vec2<i32>(size)) { continue; }
            let qa = textureLoad(input_aux, q, 0);
            if qa.w == 0.0 || is_glossy(vec2<u32>(q)) != glossy { continue; }
            // Reflections only get the finest blur pass, so their shapes stay crisp.
            if glossy && params.step > 1 && !(x == 0 && y == 0) { continue; }
            let c = textureLoad(input, q, 0).rgb;
            let qp = world_position(vec2<u32>(q), textureLoad(depth_buffer, q, 0));
            // Same surface: facing the same way and on the same plane.
            let wn = pow(max(dot(aux.xyz, qa.xyz), 0.0), 32.0);
            let plane = abs(dot(aux.xyz, qp - position)) / aux.w;
            let wp = exp(-plane * 200.0);
            let wl = exp(-abs(luminance(c) - lc) / sigma);
            let w = KERNEL[abs(x)] * KERNEL[abs(y)] * wn * wp * wl;
            sum += c * w;
            total += w;
        }
    }
    let filtered = select(center.rgb, sum / total, total > 0.0);

    if params.final_pass == 1u {
        let s = load_surface(px, depth);
        let old = textureLoad(view_target, px);
        // Bevy stores an unlit material's base colour in the emissive channel.
        let unlit = (s.flags & DEFERRED_FLAGS_UNLIT_BIT) != 0u;
        var color = vec4(select(filtered * s.albedo + s.emissive, s.emissive, unlit), old.a);
        if mist.mode != mesh_view_types::FOG_MODE_OFF && (s.flags & DEFERRED_FLAGS_FOG_ENABLED_BIT) != 0u {
            color = distance_fog(color, s);
        }
        textureStore(view_target, px, color);
    } else {
        textureStore(output, px, vec4(filtered, center.a));
    }
}
