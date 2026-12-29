//! Ray-traced lighting with Bevy's Solari, as an option in the settings.
//!
//! It lights the scene by tracing rays against its meshes: shadows, light
//! that bounces, and things that glow. That replaces shadow maps and ambient
//! occlusion. Without the right graphics card the setting does nothing, and
//! the menu says so.
//!
//! What it changes on cameras and lights is with the other settings, in
//! `apply.rs`. This is the rest: materials, a copy of every mesh in the form
//! that Solari takes, and a sky, because it ignores Bevy's ambient light.

mod denoise;

use std::sync::atomic::{AtomicBool, Ordering};

use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::pbr::DefaultOpaqueRendererMethod;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::renderer::RenderDevice;
use bevy::solari::SolariPlugins;
use bevy::solari::prelude::RaytracingMesh3d;

use super::{GraphicsSettings, MainCamera};
use crate::scene::{NotRayTraced, SceneLook};

/// Found out once, when the renderer starts. There is one graphics card for the whole program.
static SUPPORTED: AtomicBool = AtomicBool::new(false);

/// Whether this graphics card can do ray-traced lighting.
pub(super) fn supported() -> bool {
    SUPPORTED.load(Ordering::Relaxed)
}

pub(super) struct RayTracingPlugin;

impl Plugin for RayTracingPlugin {
    fn build(&self, app: &mut App) {
        // Solari makes every material deferred, also when it can't run. Everything else here
        // is forward, which MSAA needs, so `switch_materials` does that only while it's on.
        app.add_plugins((SolariPlugins, denoise::DenoisePlugin))
            .insert_resource(DefaultOpaqueRendererMethod::forward())
            .init_resource::<Copies>()
            .add_systems(
                PostUpdate,
                (switch_materials, forget_changed, trace_meshes, add_sky)
                    .chain()
                    .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
    }

    fn finish(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app(RenderApp) else { return };
        let Some(device) = render_app.world().get_resource::<RenderDevice>() else { return };
        let can = device.features().contains(SolariPlugins::required_wgpu_features());
        SUPPORTED.store(can, Ordering::Relaxed);
        if can {
            info!("This graphics card can trace rays");
        }
    }
}

/// How a material is drawn is decided when it goes to the graphics card, so
/// when that changes, all of them have to go again.
fn switch_materials(
    settings: Res<GraphicsSettings>,
    mut default_method: ResMut<DefaultOpaqueRendererMethod>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut was_on: Local<bool>,
) {
    let on = settings.ray_tracing_active();
    if std::mem::replace(&mut *was_on, on) == on {
        return;
    }
    *default_method = if on { DefaultOpaqueRendererMethod::deferred() } else { DefaultOpaqueRendererMethod::forward() };
    // Going through them marks each as changed.
    materials.iter_mut().for_each(drop);
}

/// The meshes that rays hit, by the mesh that is drawn. Nothing for those
/// that can't be traced.
#[derive(Resource, Default)]
struct Copies(HashMap<AssetId<Mesh>, Option<Handle<Mesh>>>);

fn forget_changed(mut events: MessageReader<AssetEvent<Mesh>>, mut copies: ResMut<Copies>) {
    for event in events.read() {
        if let AssetEvent::Modified { id } | AssetEvent::Unused { id } | AssetEvent::Removed { id } = event {
            copies.0.remove(id);
        }
    }
}

/// Everything that can be seen is what rays can hit. Solari doesn't look at
/// visibility itself, so what is hidden would still block the light.
fn trace_meshes(
    settings: Res<GraphicsSettings>,
    drawn: Query<
        (Entity, &Mesh3d, &InheritedVisibility, Option<&RaytracingMesh3d>, Has<NotRayTraced>),
        With<MeshMaterial3d<StandardMaterial>>,
    >,
    mut meshes: ResMut<Assets<Mesh>>,
    mut copies: ResMut<Copies>,
    mut commands: Commands,
) {
    let on = settings.ray_tracing_active();
    if !on && !copies.0.is_empty() {
        copies.0.clear();
    }
    for (entity, mesh, visible, traced, left_out) in &drawn {
        let wanted = if on && visible.get() && !left_out {
            // Not loaded yet: next time.
            if !copies.0.contains_key(&mesh.id()) {
                let Some(original) = meshes.get(mesh) else { continue };
                let copy = traceable(original);
                copies.0.insert(mesh.id(), copy.map(|copy| meshes.add(copy)));
            }
            copies.0[&mesh.id()].as_ref()
        } else {
            None
        };
        match (wanted, traced) {
            (Some(wanted), traced) if traced.is_none_or(|t| t.0 != *wanted) => {
                commands.entity(entity).insert(RaytracingMesh3d(wanted.clone()));
            }
            (None, Some(_)) => _ = commands.entity(entity).remove::<RaytracingMesh3d>(),
            _ => {}
        }
    }
}

/// A copy with exactly what Solari takes: triangles with 32-bit indices, and
/// positions, normals, texture coordinates and tangents.
fn traceable(mesh: &Mesh) -> Option<Mesh> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList
        // It would be traced in the pose it was made in.
        || mesh.contains_attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    {
        return None;
    }
    // Its vertices are only on the graphics card if whoever loaded it said so.
    let Ok(Some(VertexAttributeValues::Float32x3(positions))) = mesh.try_attribute_option(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let count = positions.len();
    let mut copy = Mesh::new(PrimitiveTopology::TriangleList, mesh.asset_usage);
    for attribute in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0, Mesh::ATTRIBUTE_TANGENT] {
        if let Some(values) = mesh.attribute(attribute) {
            copy.insert_attribute(attribute, values.clone());
        }
    }
    copy.insert_indices(Indices::U32(match mesh.indices() {
        Some(indices) => indices.iter().map(|i| i as u32).collect(),
        None => (0..count as u32).collect(),
    }));
    if !copy.contains_attribute(Mesh::ATTRIBUTE_NORMAL) {
        copy.compute_smooth_normals();
    }
    if !copy.contains_attribute(Mesh::ATTRIBUTE_UV_0) {
        copy.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; count]);
    }
    if !copy.contains_attribute(Mesh::ATTRIBUTE_TANGENT) && copy.generate_tangents().is_err() {
        // Only normal maps need real ones.
        copy.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0f32, 0.0, 0.0, 1.0]; count]);
    }
    Some(copy)
}

/// On cameras that got their sky from here.
#[derive(Component)]
struct OurSky;

/// Light from the sky, which stands in for ambient light. A camera that has
/// an environment map of its own keeps it.
fn add_sky(
    settings: Res<GraphicsSettings>,
    look: Res<SceneLook>,
    cameras: Query<(Entity, Has<EnvironmentMapLight>, Has<OurSky>), (With<MainCamera>, With<Camera3d>)>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let on = settings.ray_tracing_active();
    for (camera, has_sky, ours) in &cameras {
        if on && (!has_sky || (ours && look.is_changed())) {
            let sky = &look.sky;
            let light = EnvironmentMapLight::hemispherical_gradient(&mut images, sky.above, sky.horizon, sky.below)
                .with_intensity(sky.brightness);
            commands.entity(camera).insert((light, OurSky));
        } else if !on && ours {
            commands.entity(camera).remove::<(EnvironmentMapLight, OurSky)>();
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::asset::RenderAssetUsages;

    use super::*;

    /// The check Solari makes before it takes a mesh.
    fn solari_takes(mesh: &Mesh) -> bool {
        let has: Vec<_> = mesh.attributes().map(|(a, _)| a.id).collect();
        let takes = [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0, Mesh::ATTRIBUTE_TANGENT];
        mesh.enable_raytracing
            && mesh.primitive_topology() == PrimitiveTopology::TriangleList
            && has == takes.map(|a| a.id)
            && matches!(mesh.indices(), Some(Indices::U32(_)))
    }

    #[test]
    fn any_solid_mesh_can_be_traced() {
        let flat = Sphere::new(1.0).mesh().ico(0).unwrap().with_duplicated_vertices().with_computed_flat_normals();
        let colored =
            Mesh::from(Cuboid::from_length(1.0)).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; 24]);
        let bare = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()).with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        for mesh in [flat, colored, bare, Plane3d::default().mesh().size(9.0, 9.0).build()] {
            let copy = traceable(&mesh).unwrap();
            assert!(solari_takes(&copy), "{:?}", copy.attributes().map(|(a, _)| a.name).collect::<Vec<_>>());
            assert_eq!(copy.count_vertices(), mesh.count_vertices());
        }
        let line = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default());
        assert!(traceable(&line).is_none());
    }
}
