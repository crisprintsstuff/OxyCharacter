//! Screen-space picking and rotation handles for the skeleton overlay.

use bevy::{prelude::*, window::PrimaryWindow};

use crate::{
    editor::Editor,
    scene::ViewportCamera,
    ui::{RightMode, UiState},
};

const RING_PIXELS: f32 = 48.0;
const RING_STEPS: usize = 48;
const HIT_PIXELS: f32 = 7.0;

#[derive(Resource, Default)]
pub struct PoseGesture(Option<Gesture>);

enum Gesture {
    Select,
    Rotate {
        bone: String,
        axis: usize,
        tangent: Vec2,
        cursor: Option<Vec2>,
        degrees: [f32; 3],
    },
}

impl PoseGesture {
    pub fn active(&self) -> bool {
        self.0.is_some()
    }
}

fn enabled(ed: &Editor, ui: &UiState) -> bool {
    ed.show_skeleton && ui.right_mode == RightMode::Pose
}

/// Distance to a projected segment, including its endpoints.
fn distance_squared(cursor: Vec2, start: Vec2, end: Vec2) -> f32 {
    let edge = end - start;
    let t = (cursor - start).dot(edge) / edge.length_squared().max(f32::EPSILON);
    cursor.distance_squared(start + edge * t.clamp(0.0, 1.0))
}

struct Rings {
    center: Vec3,
    radius: f32,
    axes: [Vec3; 3],
}

impl Rings {
    fn new(ed: &Editor, camera: &Camera, view: &GlobalTransform) -> Option<Self> {
        let index = ed.selected_bone?;
        let bone = ed.asset.rig.as_ref()?.bones.get(index)?;
        let center = Vec3::from_array(ed.skeleton_lines.get(index)?.0);
        let rotation = Quat::from_array(*ed.bone_rotations.get(index)?);
        let [_, y, z] = ed.pose_offsets.get(&bone.name).copied().unwrap_or_default();
        // Undo the later Euler factors to find the axes that actually change
        // each offset. The Z axis already matches the posed bone frame.
        let xy = rotation * Quat::from_rotation_z(-z.to_radians());
        let x = xy * Quat::from_rotation_y(-y.to_radians());
        let origin = camera.world_to_viewport(view, center).ok()?;
        let above = camera
            .world_to_viewport(view, center + view.rotation() * Vec3::Y)
            .ok()?;
        let pixels_per_unit = above.distance(origin);
        (pixels_per_unit > f32::EPSILON).then(|| Self {
            center,
            radius: RING_PIXELS / pixels_per_unit,
            axes: [x * Vec3::X, xy * Vec3::Y, rotation * Vec3::Z],
        })
    }

    fn segments(&self, axis: usize) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        let normal = self.axes[axis].normalize();
        let radial = normal.any_orthonormal_vector() * self.radius;
        let tangent = normal.cross(radial);
        let point = move |i| {
            let angle = std::f32::consts::TAU * i as f32 / RING_STEPS as f32;
            let (sin, cos) = angle.sin_cos();
            self.center + radial * cos + tangent * sin
        };
        (0..RING_STEPS).map(move |i| (point(i), point(i + 1)))
    }

    fn hit(&self, cursor: Vec2, camera: &Camera, view: &GlobalTransform) -> Option<(usize, Vec2)> {
        (0..3)
            .flat_map(|axis| self.segments(axis).map(move |(a, b)| (axis, a, b)))
            .filter_map(|(axis, a, b)| {
                let depth = view.translation().distance_squared(a.midpoint(b));
                let a = camera.world_to_viewport(view, a).ok()?;
                let b = camera.world_to_viewport(view, b).ok()?;
                let tangent = (b - a).try_normalize()?;
                let distance = distance_squared(cursor, a, b);
                Some((distance, depth, axis, tangent))
            })
            .filter(|(distance, _, _, _)| *distance <= HIT_PIXELS.powi(2))
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)))
            .map(|(_, _, axis, tangent)| (axis, tangent))
    }
}

pub fn interact(
    mut ed: ResMut<Editor>,
    mut gesture: ResMut<PoseGesture>,
    ui: Res<UiState>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<ViewportCamera>>,
) {
    if !buttons.pressed(MouseButton::Left) || !enabled(&ed, &ui) || !window.focused {
        gesture.0 = None;
        return;
    }
    if let Some(Gesture::Rotate {
        bone,
        axis,
        tangent,
        cursor,
        degrees,
    }) = &mut gesture.0
    {
        // Use logical cursor coordinates, the same space in which the ring
        // was picked. Raw device motion can differ with DPI or acceleration.
        let next = window.cursor_position();
        let delta = cursor.zip(next).map_or(0.0, |(last, next)| {
            ((next - last).dot(*tangent) / RING_PIXELS).to_degrees()
        });
        *cursor = next;
        if delta != 0.0 {
            degrees[*axis] = (degrees[*axis] + delta + 180.0).rem_euclid(360.0) - 180.0;
            ed.set_bone_rotation(bone.clone(), *degrees);
        }
        return;
    }
    if !buttons.just_pressed(MouseButton::Left) || ui.pointer_busy {
        return;
    }
    let (camera, view) = *camera;
    let Some(cursor) = window.cursor_position().filter(|cursor| {
        camera
            .logical_viewport_rect()
            .is_some_and(|bounds| bounds.contains(*cursor))
    }) else {
        return;
    };
    if let Some((axis, tangent)) =
        Rings::new(&ed, camera, view).and_then(|rings| rings.hit(cursor, camera, view))
    {
        let index = ed.selected_bone.expect("rings require a selected bone");
        let bone = ed.asset.rig.as_ref().expect("rings require a rig").bones[index]
            .name
            .clone();
        let degrees = ed.pose_offsets.get(&bone).copied().unwrap_or_default();
        gesture.0 = Some(Gesture::Rotate {
            bone,
            axis,
            tangent,
            cursor: Some(cursor),
            degrees,
        });
        return;
    }
    let hit = ed
        .skeleton_lines
        .iter()
        .enumerate()
        .filter_map(|(index, (a, b))| {
            let a = Vec3::from_array(*a);
            let b = Vec3::from_array(*b);
            let screen_a = camera.world_to_viewport(view, a).ok()?;
            let screen_b = camera.world_to_viewport(view, b).ok()?;
            let distance = distance_squared(cursor, screen_a, screen_b);
            let depth = view.translation().distance_squared(a.midpoint(b));
            (distance <= HIT_PIXELS.powi(2)).then_some((distance, depth, index))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    if let Some((_, _, index)) = hit {
        ed.selected_bone = Some(index);
        gesture.0 = Some(Gesture::Select);
    }
}

pub fn draw(
    ed: Res<Editor>,
    ui: Res<UiState>,
    camera: Single<(&Camera, &GlobalTransform), With<ViewportCamera>>,
    mut gizmos: Gizmos,
) {
    let (camera, view) = *camera;
    if !enabled(&ed, &ui) {
        return;
    }
    let Some(rings) = Rings::new(&ed, camera, view) else {
        return;
    };
    let colors = [
        Color::srgb(1.0, 0.35, 0.36),
        Color::srgb(0.45, 0.95, 0.46),
        Color::srgb(0.35, 0.65, 1.0),
    ];
    for (axis, color) in colors.into_iter().enumerate() {
        for (a, b) in rings.segments(axis) {
            gizmos.line(a, b, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picking_uses_the_segment_instead_of_its_infinite_line() {
        assert_eq!(
            distance_squared(Vec2::new(4.0, 2.0), Vec2::ZERO, Vec2::X * 8.0),
            4.0
        );
        assert_eq!(
            distance_squared(Vec2::new(11.0, 0.0), Vec2::ZERO, Vec2::X * 8.0),
            9.0
        );
        assert_eq!(distance_squared(Vec2::X, Vec2::ZERO, Vec2::ZERO), 1.0);
    }

    #[test]
    fn ring_segments_follow_positive_rotation_about_the_axis() {
        let rings = Rings {
            center: Vec3::ONE,
            radius: 2.0,
            axes: [Vec3::X, Vec3::Y, Vec3::Z],
        };
        for (index, axis) in rings.axes.into_iter().enumerate() {
            for (a, b) in rings.segments(index) {
                let a = a - rings.center;
                let b = b - rings.center;
                assert!(a.dot(axis).abs() < 1e-5);
                assert!((a.length() - rings.radius).abs() < 1e-5);
                assert!(a.cross(b).dot(axis) > 0.0);
            }
        }
    }
}
