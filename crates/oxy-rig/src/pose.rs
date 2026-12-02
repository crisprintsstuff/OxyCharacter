//! Named pose presets and left/right reflection of local rotations.
//!
//! A rule aims a bone (by name) along a world direction. Rules are applied
//! parents-first, so chains straighten naturally. Bones a rig doesn't have are
//! skipped, which keeps presets usable across skeletons with similar naming.

use std::collections::BTreeMap;

use glam::{EulerRot, Mat4, Quat, Vec3};

use crate::Rig;

pub struct Preset {
    pub name: &'static str,
    /// `(bone name, world direction)`; the character faces +Z, its left is +X.
    pub rules: &'static [(&'static str, [f32; 3])],
}

const LEFT_ARM: [&str; 5] = [
    "upperarm01.L",
    "upperarm02.L",
    "lowerarm01.L",
    "lowerarm02.L",
    "wrist.L",
];
const RIGHT_ARM: [&str; 5] = [
    "upperarm01.R",
    "upperarm02.R",
    "lowerarm01.R",
    "lowerarm02.R",
    "wrist.R",
];

macro_rules! arm {
    ($side:expr, $upper:expr, $lower:expr) => {
        [
            ($side[0], $upper),
            ($side[1], $upper),
            ($side[2], $lower),
            ($side[3], $lower),
            ($side[4], $lower),
        ]
    };
}

const T_POSE: [(&str, [f32; 3]); 10] = {
    let l = arm!(LEFT_ARM, [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let r = arm!(RIGHT_ARM, [-1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
    [l[0], l[1], l[2], l[3], l[4], r[0], r[1], r[2], r[3], r[4]]
};
const RELAXED: [(&str, [f32; 3]); 10] = {
    let l = arm!(LEFT_ARM, [0.2, -1.0, 0.02], [0.12, -1.0, 0.12]);
    let r = arm!(RIGHT_ARM, [-0.2, -1.0, 0.02], [-0.12, -1.0, 0.12]);
    [l[0], l[1], l[2], l[3], l[4], r[0], r[1], r[2], r[3], r[4]]
};
const WAVE: [(&str, [f32; 3]); 10] = {
    let l = arm!(LEFT_ARM, [0.2, -1.0, 0.02], [0.12, -1.0, 0.12]);
    let r = arm!(RIGHT_ARM, [-1.0, 0.35, 0.1], [-0.15, 1.0, 0.1]);
    [l[0], l[1], l[2], l[3], l[4], r[0], r[1], r[2], r[3], r[4]]
};
const STRIDE: [(&str, [f32; 3]); 18] = {
    let l = arm!(LEFT_ARM, [0.15, -1.0, -0.35], [0.1, -1.0, 0.05]);
    let r = arm!(RIGHT_ARM, [-0.15, -1.0, 0.35], [-0.1, -0.8, 0.6]);
    [
        l[0],
        l[1],
        l[2],
        l[3],
        l[4],
        r[0],
        r[1],
        r[2],
        r[3],
        r[4],
        ("upperleg01.L", [0.03, -1.0, 0.42]),
        ("upperleg02.L", [0.03, -1.0, 0.42]),
        ("lowerleg01.L", [0.0, -1.0, 0.05]),
        ("lowerleg02.L", [0.0, -1.0, 0.05]),
        ("upperleg01.R", [-0.03, -1.0, -0.3]),
        ("upperleg02.R", [-0.03, -1.0, -0.3]),
        ("lowerleg01.R", [0.0, -1.0, -0.6]),
        ("lowerleg02.R", [0.0, -1.0, -0.6]),
    ]
};

/// The rest pose (as modelled, an A-pose for the MakeHuman base) is the empty preset.
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Rest (A-pose)",
        rules: &[],
    },
    Preset {
        name: "T-pose",
        rules: &T_POSE,
    },
    Preset {
        name: "Relaxed",
        rules: &RELAXED,
    },
    Preset {
        name: "Wave",
        rules: &WAVE,
    },
    Preset {
        name: "Stride",
        rules: &STRIDE,
    },
];

pub fn preset(name: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.name == name)
}

/// Local bone rotations for `preset` on a rig in bind pose `bind`.
pub fn solve(rig: &Rig, bind: &[Mat4], preset: &Preset) -> Vec<Quat> {
    let mut local = vec![Quat::IDENTITY; rig.bones.len()];
    let mut rules: Vec<(usize, Vec3)> = preset
        .rules
        .iter()
        .filter_map(|(name, d)| rig.bone_index(name).map(|i| (i, Vec3::from_array(*d))))
        .collect();
    rules.sort_by_key(|r| r.0); // bones are stored parents-first
    for (bone, dir) in rules {
        rig.aim(bind, &mut local, bone, dir);
    }
    local
}

/// Layer the editor's bone-local XYZ angles in degrees over a preset.
pub fn apply_offsets(rig: &Rig, local: &mut [Quat], offsets: &BTreeMap<String, [f32; 3]>) {
    for (bone, rotation) in rig.bones.iter().zip(local) {
        if let Some(degrees) = offsets.get(&bone.name) {
            let [x, y, z] = degrees.map(f32::to_radians);
            *rotation *= Quat::from_euler(EulerRot::XYZ, x, y, z);
        }
    }
}

/// Evaluate a preview pose, respecting any clavicles the user rotated by hand.
pub fn solve_with_offsets(
    rig: &Rig,
    bind: &[Mat4],
    preset: &Preset,
    offsets: &BTreeMap<String, [f32; 3]>,
) -> Vec<Quat> {
    let mut local = solve(rig, bind, preset);
    apply_offsets(rig, &mut local, offsets);
    follow_arm_elevation(rig, bind, &mut local, |bone| offsets.contains_key(bone));
    local
}

/// Let the clavicles share positive arm elevation on the starter rig. Call
/// after applying pose offsets so manual arm poses use the same correction.
/// Keep an explicitly posed clavicle under the artist's control.
pub fn follow_arm_elevation(
    rig: &Rig,
    bind: &[Mat4],
    local: &mut [Quat],
    clavicle_edited: impl Fn(&str) -> bool,
) {
    let posed = rig.pose_matrices(bind, local);
    for (clavicle, upper_arm, side) in [
        ("clavicle.L", "upperarm01.L", 1.0),
        ("clavicle.R", "upperarm01.R", -1.0),
    ] {
        if clavicle_edited(clavicle) {
            continue;
        }
        let (Some(clavicle), Some(upper_arm)) =
            (rig.bone_index(clavicle), rig.bone_index(upper_arm))
        else {
            continue;
        };
        // The clavicle must support this arm for the counter-rotation
        // to cancel the change in orientation of its parent.
        let has_clavicle =
            std::iter::successors(rig.bones[upper_arm].parent, |&bone| rig.bones[bone].parent)
                .any(|bone| bone == clavicle);
        if !has_clavicle {
            continue;
        }
        // Compare directions in the clavicle's bind frame so torso rotation
        // does not contribute to the elevation.
        let rest = bind[upper_arm].y_axis.y;
        let raised = (bind[clavicle] * posed[clavicle].inverse() * posed[upper_arm])
            .y_axis
            .y;
        let elevation = raised.clamp(-1.0, 1.0).asin() - rest.clamp(-1.0, 1.0).asin();
        if elevation <= 1e-4 {
            continue;
        }
        let axis = (posed[clavicle] * bind[clavicle].inverse())
            .transform_vector3(Vec3::Z)
            .normalize();
        let lift = Quat::from_axis_angle(axis, side * elevation * 0.18);
        rig.turn_world(bind, local, clavicle, lift);
        rig.turn_world(bind, local, upper_arm, lift.conjugate());
    }
}

fn mirror_partner(rig: &Rig, index: usize) -> Option<usize> {
    let name = &rig.bones[index].name;
    if let Some(stem) = name.strip_prefix("CC_Base_L_") {
        rig.bone_index(&format!("CC_Base_R_{stem}"))
    } else if let Some(stem) = name.strip_prefix("CC_Base_R_") {
        rig.bone_index(&format!("CC_Base_L_{stem}"))
    } else if let Some(stem) = name.strip_suffix(".L") {
        rig.bone_index(&format!("{stem}.R"))
    } else if let Some(stem) = name.strip_suffix(".R") {
        rig.bone_index(&format!("{stem}.L"))
    } else {
        Some(index)
    }
}

/// Reflect a pose across the character's X=0 plane, swapping paired bones.
/// Each rotation is expressed in the opposite bone's bind frame.
/// Center bones reflect in place, and unpaired side bones keep their rotation.
pub fn mirror(rig: &Rig, bind: &[Mat4], local: &[Quat]) -> Vec<Quat> {
    let frames: Vec<_> = bind.iter().map(Quat::from_mat4).collect();
    (0..rig.bones.len())
        .map(|index| {
            let Some(source) = mirror_partner(rig, index) else {
                return local[index];
            };
            let frame = frames[source];
            let rotation = frame * local[source] * frame.conjugate();
            // For a reflection in X, an axial vector keeps X and flips Y/Z.
            let reflected = Quat::from_xyzw(rotation.x, -rotation.y, -rotation.z, rotation.w);
            let target = frames[index];
            (target.conjugate() * reflected * target).normalize()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bone, Influence, Joint};

    #[test]
    fn shoulder_follows_without_changing_arm_orientation() {
        let rig = Rig {
            bones: vec![
                Bone {
                    name: "clavicle.L".into(),
                    parent: None,
                    head: 0,
                    tail: 1,
                    roll_plane: None,
                },
                Bone {
                    name: "upperarm01.L".into(),
                    parent: Some(0),
                    head: 1,
                    tail: 2,
                    roll_plane: None,
                },
            ],
            ..Rig::default()
        };
        let bind = rig.bind_matrices(&[Vec3::ZERO, Vec3::X, Vec3::new(1.5, -1.0, 0.0)]);
        let mut rest = solve(&rig, &bind, preset("Rest (A-pose)").unwrap());
        follow_arm_elevation(&rig, &bind, &mut rest, |_| false);
        assert_eq!(rest, [Quat::IDENTITY; 2]);

        let local = solve(&rig, &bind, preset("T-pose").unwrap());
        let raw = rig.pose_matrices(&bind, &local);
        let mut corrected = local.clone();
        follow_arm_elevation(&rig, &bind, &mut corrected, |_| false);
        let posed = rig.pose_matrices(&bind, &corrected);
        assert!(posed[1].w_axis.y > raw[1].w_axis.y + 0.1);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            assert!(
                posed[1]
                    .transform_vector3(axis)
                    .distance(raw[1].transform_vector3(axis))
                    < 1e-5
            );
        }

        let mut manual = local.clone();
        follow_arm_elevation(&rig, &bind, &mut manual, |name| name == "clavicle.L");
        assert_eq!(manual, local);
    }

    #[test]
    fn mirror_swaps_side_rotations_in_their_bind_frames() {
        for names in [
            ["arm.L", "arm.R", "spine", "unpaired.L"],
            [
                "CC_Base_L_Upperarm",
                "CC_Base_R_Upperarm",
                "CC_Base_Spine01",
                "CC_Base_L_Unpaired",
            ],
        ] {
            let rig = Rig {
                bones: names
                    .into_iter()
                    .map(|name| Bone {
                        name: name.into(),
                        parent: None,
                        head: 0,
                        tail: 0,
                        roll_plane: None,
                    })
                    .collect(),
                ..Default::default()
            };
            let bind = [
                Mat4::from_rotation_x(0.3),
                Mat4::from_rotation_y(0.6),
                Mat4::IDENTITY,
                Mat4::IDENTITY,
            ];
            let local = [
                Quat::from_rotation_z(0.8),
                Quat::IDENTITY,
                Quat::from_rotation_y(0.4),
                Quat::from_rotation_z(0.1),
            ];
            let reflected = mirror(&rig, &bind, &local);
            let reflect = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
            let world_left = bind[0] * Mat4::from_quat(local[0]) * bind[0].inverse();
            let world_right = bind[1] * Mat4::from_quat(reflected[1]) * bind[1].inverse();
            for v in [Vec3::X, Vec3::Y, Vec3::Z] {
                assert!(world_right
                    .transform_vector3(v)
                    .abs_diff_eq(reflect(world_left.transform_vector3(reflect(v))), 1e-5));
            }
            assert!(reflected[0].abs_diff_eq(Quat::IDENTITY, 1e-6));
            assert!(reflected[2].abs_diff_eq(local[2].conjugate(), 1e-6));
            assert_eq!(reflected[3], local[3]);
            for (original, restored) in local.into_iter().zip(mirror(&rig, &bind, &reflected)) {
                assert!(original.abs_diff_eq(restored, 1e-6));
            }
        }
    }

    #[test]
    fn t_pose_points_arm_sideways_and_skips_missing_bones() {
        // A left upper arm hanging down and slightly out.
        let rig = Rig {
            name: "t".into(),
            joints: vec![
                Joint {
                    name: "s".into(),
                    anchor: vec![(0, 1.0)],
                },
                Joint {
                    name: "e".into(),
                    anchor: vec![(1, 1.0)],
                },
            ],
            bones: vec![Bone {
                name: "upperarm01.L".into(),
                parent: None,
                head: 0,
                tail: 1,
                roll_plane: None,
            }],
            skin: vec![Influence::default(); 2],
            aux_from_body: vec![],
        };
        let bind = rig.bind_matrices(&[Vec3::new(0.2, 1.5, 0.0), Vec3::new(0.3, 1.2, 0.0)]);
        let local = solve(&rig, &bind, preset("T-pose").unwrap());
        let posed = rig.pose_matrices(&bind, &local);
        assert!((posed[0].transform_vector3(Vec3::Y) - Vec3::X).length() < 1e-5);
        assert_eq!(
            solve(&rig, &bind, preset("Rest (A-pose)").unwrap()),
            vec![Quat::IDENTITY]
        );
    }
}
