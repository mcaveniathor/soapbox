//! A denoiser for Solari's ray-traced lighting.
//!
//! Solari traces only a few rays per pixel each frame, and the one denoiser
//! it supports, DLSS Ray Reconstruction, is NVIDIA-only. Without it the
//! image is grainy, and TAA can't fix that: it clamps its history to each
//! pixel's neighbours, which keeps the noise. So this runs right after
//! Solari: temporal accumulation, then an edge-aware a-trous blur, on the
//! lighting with the surface colour divided out (see
//! `denoise.wesl`).
//!
//! It runs for any camera with `SolariLighting`, between the opaque and
//! transparent passes.

use bevy::asset::{embedded_asset, load_embedded_asset};
use bevy::core_pipeline::core_3d::{main_opaque_pass_3d, main_transparent_pass_3d};
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::diagnostic::FrameCount;
use bevy::pbr::{FogMeta, GpuFog, GpuLights, LightMeta, ViewFogUniformOffset, ViewLightsUniformOffset};
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::render_resource::binding_types::{
    texture_2d, texture_depth_2d, texture_storage_2d, uniform_buffer, uniform_buffer_sized,
};
use bevy::render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, BufferInitDescriptor, BufferUsages,
    CachedComputePipelineId, ComputePassDescriptor, ComputePipelineDescriptor, Extent3d, PipelineCache, ShaderStages,
    ShaderType, StorageTextureAccess, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType,
    TextureUsages, TextureView, TextureViewDescriptor,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::view::{ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy::solari::prelude::SolariLighting;

/// Gaps between taps of each blur pass, in pixels. Three passes of a 5x5
/// kernel reach 8 pixels out, plenty with 32 frames of history behind them.
const STEPS: [i32; 3] = [1, 2, 4];

/// Lighting (rgb + history length) and surface (normal + distance) formats.
const LIGHTING_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const SURFACE_FORMAT: TextureFormat = TextureFormat::Rgba32Float;

pub(super) struct DenoisePlugin;

impl Plugin for DenoisePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "denoise.wesl");
    }

    /// Called after `finish` of the plugin that adds this, which checks the graphics card.
    fn finish(&self, app: &mut App) {
        if !super::supported() {
            return;
        }
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .add_systems(RenderStartup, init_pipelines)
            .add_systems(Render, prepare_textures.in_set(RenderSystems::PrepareResources))
            .add_systems(
                Core3d,
                denoise.after(main_opaque_pass_3d).before(main_transparent_pass_3d).in_set(Core3dSystems::MainPass),
            );
    }
}

#[derive(Resource)]
struct DenoisePipelines {
    layout: BindGroupLayoutDescriptor,
    temporal: CachedComputePipelineId,
    atrous: CachedComputePipelineId,
    /// One `Params` uniform per blur pass.
    params: Vec<Buffer>,
    no_fog: Buffer,
}

fn init_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    asset_server: Res<AssetServer>,
    render_device: Res<RenderDevice>,
) {
    let unfiltered = || texture_2d(TextureSampleType::Float { filterable: false });
    let layout = BindGroupLayoutDescriptor::new(
        "denoise_bind_group_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<ViewUniform>(true),
                texture_2d(TextureSampleType::Uint),
                texture_depth_2d(),
                unfiltered(),
                texture_storage_2d(TextureFormat::Rgba16Float, StorageTextureAccess::ReadWrite),
                unfiltered(),
                unfiltered(),
                texture_storage_2d(LIGHTING_FORMAT, StorageTextureAccess::WriteOnly),
                texture_storage_2d(SURFACE_FORMAT, StorageTextureAccess::WriteOnly),
                uniform_buffer_sized(false, None),
                uniform_buffer::<GpuFog>(true),
                uniform_buffer::<GpuLights>(true),
            ),
        ),
    );
    let shader = load_embedded_asset!(asset_server.as_ref(), "denoise.wesl");
    let pipeline = |entry: &'static str| {
        pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(format!("denoise_{entry}").into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some(entry.into()),
            ..default()
        })
    };
    let params = STEPS
        .iter()
        .enumerate()
        .map(|(i, &step)| {
            let last = (i == STEPS.len() - 1) as u32;
            let bytes: Vec<u8> = [step.to_le_bytes(), last.to_le_bytes(), [0; 4], [0; 4]].concat();
            render_device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("denoise_params"),
                contents: &bytes,
                usage: BufferUsages::UNIFORM,
            })
        })
        .collect();
    commands.insert_resource(DenoisePipelines {
        // Bevy only allocates fog uniforms for cameras with DistanceFog. Mode zero is off.
        no_fog: render_device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("denoise_no_fog"),
            contents: &vec![0; GpuFog::min_size().get() as usize],
            usage: BufferUsages::UNIFORM,
        }),
        temporal: pipeline("temporal"),
        atrous: pipeline("atrous"),
        layout,
        params,
    });
}

/// The denoiser's own textures for one camera. History and surface come in
/// pairs, swapped each frame: one is last frame's (read), one this frame's (written).
#[derive(Component)]
struct DenoiseTextures {
    size: UVec2,
    history: [TextureView; 2],
    surface: [TextureView; 2],
    scratch: [TextureView; 2],
}

fn prepare_textures(
    views: Query<(Entity, &ExtractedCamera, Option<&DenoiseTextures>), With<SolariLighting>>,
    render_device: Res<RenderDevice>,
    mut commands: Commands,
) {
    for (entity, camera, existing) in &views {
        let Some(size) = camera.physical_viewport_size else { continue };
        if existing.is_some_and(|t| t.size == size) {
            continue;
        }
        let texture = |label: &'static str, format: TextureFormat| {
            render_device
                .create_texture(&TextureDescriptor {
                    label: Some(label),
                    size: Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format,
                    usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&TextureViewDescriptor::default())
        };
        // New textures start zeroed, which the shader reads as "no history".
        commands.entity(entity).insert(DenoiseTextures {
            size,
            history: [texture("denoise_history", LIGHTING_FORMAT), texture("denoise_history", LIGHTING_FORMAT)],
            surface: [texture("denoise_surface", SURFACE_FORMAT), texture("denoise_surface", SURFACE_FORMAT)],
            scratch: [texture("denoise_scratch", LIGHTING_FORMAT), texture("denoise_scratch", LIGHTING_FORMAT)],
        });
    }
}

fn denoise(
    view: ViewQuery<(
        &ViewTarget,
        &ViewPrepassTextures,
        &ViewUniformOffset,
        &DenoiseTextures,
        Option<&ViewFogUniformOffset>,
        &ViewLightsUniformOffset,
    )>,
    pipelines: Option<Res<DenoisePipelines>>,
    pipeline_cache: Res<PipelineCache>,
    view_uniforms: Res<ViewUniforms>,
    fog: Res<FogMeta>,
    lights: Res<LightMeta>,
    render_device: Res<RenderDevice>,
    frame: Res<FrameCount>,
    mut ctx: RenderContext,
) {
    let (target, prepass, view_offset, t, fog_offset, light_offset) = view.into_inner();
    let Some(pipelines) = pipelines else { return };
    let (Some(temporal), Some(atrous), Some(gbuffer), Some(depth), Some(motion), Some(view_binding)) = (
        pipeline_cache.get_compute_pipeline(pipelines.temporal),
        pipeline_cache.get_compute_pipeline(pipelines.atrous),
        prepass.deferred_view(),
        prepass.depth_only_view(),
        prepass.motion_vectors_view(),
        view_uniforms.uniforms.binding(),
    ) else {
        return;
    };
    let Some(light_binding) = lights.view_gpu_lights.binding() else { return };
    let (fog_binding, fog_offset) = match fog_offset {
        Some(offset) => {
            let Some(binding) = fog.gpu_fogs.binding() else { return };
            (binding, offset.offset)
        }
        None => (pipelines.no_fog.as_entire_binding(), 0),
    };
    let layout = pipeline_cache.get_bind_group_layout(&pipelines.layout);
    let main = target.get_unsampled_color_attachment().view;

    // This frame's slot and last frame's.
    let cur = (frame.0 % 2) as usize;
    let prev = 1 - cur;
    let [scratch_a, scratch_b] = &t.scratch;
    let bind = |input: &TextureView,
                input_surface: &TextureView,
                out: &TextureView,
                out_surface: &TextureView,
                params: &Buffer| {
        render_device.create_bind_group(
            "denoise_bind_group",
            &layout,
            &BindGroupEntries::sequential((
                view_binding.clone(),
                gbuffer,
                depth,
                motion,
                main,
                input,
                input_surface,
                out,
                out_surface,
                params.as_entire_binding(),
                fog_binding.clone(),
                light_binding.clone(),
            )),
        )
    };
    // Each pass's output is the next one's input. In the blur passes the
    // surface written is last frame's slot, which is no longer needed; the
    // shader doesn't write it there.
    let passes = [
        (temporal, bind(&t.history[prev], &t.surface[prev], scratch_a, &t.surface[cur], &pipelines.params[0])),
        (atrous, bind(scratch_a, &t.surface[cur], &t.history[cur], &t.surface[prev], &pipelines.params[0])),
        (atrous, bind(&t.history[cur], &t.surface[cur], scratch_b, &t.surface[prev], &pipelines.params[1])),
        (atrous, bind(scratch_b, &t.surface[cur], scratch_a, &t.surface[prev], &pipelines.params[2])),
    ];

    let mut pass = ctx
        .command_encoder()
        .begin_compute_pass(&ComputePassDescriptor { label: Some("solari_denoise"), timestamp_writes: None });
    let (dx, dy) = (t.size.x.div_ceil(8), t.size.y.div_ceil(8));
    for (pipeline, bind_group) in &passes {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[view_offset.offset, fog_offset, light_offset.offset]);
        pass.dispatch_workgroups(dx, dy, 1);
    }
}
