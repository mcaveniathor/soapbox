use bevy::prelude::*;

use super::{Detail, GraphicsSettings, MainCamera};

/// The field of view that the distances in [`reach`] are for.
const NORMAL_FOV: f32 = 50.0;
/// Going back to the detailed mesh takes this much more than leaving it, so
/// nothing flickers at the boundary.
const STICKY: f32 = 0.9;

/// Level of detail: a model with a detailed and a simple mesh. The library
/// puts the right one in the entity's `Mesh3d`, going by how large the model
/// looks and the player's MODEL DETAIL setting.
///
/// Bevy's own `VisibilityRange` goes by distance alone, so it shows simple
/// models through a zoomed-in scope.
#[derive(Component, Clone, Debug)]
pub struct Lod {
    /// The detailed mesh.
    pub fine: Handle<Mesh>,
    /// The simple mesh.
    pub simple: Handle<Mesh>,
    /// How large it is next to a person. Larger things keep their detail for longer.
    pub size: f32,
}

/// How far away, in metres, something the size of a person keeps its detail.
fn reach(detail: Detail) -> f32 {
    match detail {
        Detail::Low => 0.0,
        Detail::Medium => 7.0,
        Detail::High => 14.0,
        Detail::Ultra => f32::INFINITY,
    }
}

/// Whether to use the simple mesh. Zooming in counts as getting closer.
fn use_simple(detail: Detail, distance: f32, fov: f32, size: f32, simple_now: bool) -> bool {
    let seems = distance * (fov / 2.0).tan() / (NORMAL_FOV / 2.0).to_radians().tan() / size;
    seems > reach(detail) * if simple_now { STICKY } else { 1.0 }
}

pub(super) fn choose_meshes(
    settings: Res<GraphicsSettings>,
    cameras: Query<(&GlobalTransform, &Projection, &Camera), With<MainCamera>>,
    mut models: Query<(&mut Mesh3d, &Lod, &GlobalTransform)>,
) {
    // With a split screen, a model is as detailed as its nearest viewer needs.
    let eyes: Vec<(Vec3, f32)> = cameras
        .iter()
        .filter(|(_, _, camera)| camera.is_active)
        .filter_map(|(place, lens, _)| match lens {
            Projection::Perspective(lens) => Some((place.translation(), lens.fov)),
            _ => None,
        })
        .collect();
    if eyes.is_empty() {
        return;
    }
    for (mut mesh, lod, place) in &mut models {
        let simple_now = mesh.0 == lod.simple;
        let simple = eyes.iter().all(|&(eye, fov)| {
            use_simple(settings.model_detail, eye.distance(place.translation()), fov, lod.size, simple_now)
        });
        let want = if simple { &lod.simple } else { &lod.fine };
        if mesh.0 != *want {
            mesh.0 = want.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_depends_on_how_large_things_look() {
        let normal = NORMAL_FOV.to_radians();
        let simple = |detail, distance, fov, size| use_simple(detail, distance, fov, size, false);
        assert!(!simple(Detail::High, 10.0, normal, 1.0));
        assert!(simple(Detail::High, 20.0, normal, 1.0));
        // Through a scope, or if it's a tree, the same distance is close.
        assert!(!simple(Detail::High, 20.0, 10f32.to_radians(), 1.0));
        assert!(!simple(Detail::High, 20.0, normal, 3.0));
        assert!(simple(Detail::Low, 1.0, normal, 1.0));
        assert!(!simple(Detail::Ultra, 1e4, normal, 1.0));
    }

    #[test]
    fn meshes_do_not_flicker_at_the_boundary() {
        let normal = NORMAL_FOV.to_radians();
        let just_inside = reach(Detail::High) * 0.95;
        assert!(!use_simple(Detail::High, just_inside, normal, 1.0, false));
        assert!(use_simple(Detail::High, just_inside, normal, 1.0, true));
    }
}
