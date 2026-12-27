//! GNM v4.0 Body control skeleton, equivalent to Google's
//! GNM.without_helper_joints(). The archive contains the already collapsed
//! control weights and absolute bind frames. See docs/adr/0023-gnm-body.md.
use super::{invalid, unicode, Model};
use crate::Result;
use glam::{Mat3, Mat4, Quat, Vec3};
use oxy_rig::{Bone, Influence, Joint, Rig};
use std::collections::BTreeMap;

const N: usize = 64;

/// Bone-local XYZ Euler angles in degrees, keyed by source joint name.
pub type BodyPose = BTreeMap<String, [f32; 3]>;

/// Parse one CLI joint assignment, rejecting duplicate entries.
pub fn add_rotation(pose: &mut BodyPose, assignment: &str) -> Result<()> {
    let err = || invalid("expected joint=x,y,z in degrees (-180..180)");
    let (name, value) = assignment.split_once('=').ok_or_else(err)?;
    let mut fields = value.split(',');
    let mut angles = [0.; 3];
    for v in &mut angles {
        *v = fields
            .next()
            .and_then(|x| x.parse::<f32>().ok())
            .filter(|x| (-180.0..=180.0).contains(x))
            .ok_or_else(err)?;
    }
    if fields.next().is_some() || pose.contains_key(name) || name.is_empty() {
        return Err(err());
    }
    pose.insert(name.to_owned(), angles);
    Ok(())
}

pub fn valid_pose(pose: &BodyPose) -> bool {
    pose.len() <= N
        && pose.iter().all(|(name, degrees)| {
            !name.is_empty()
                && name.len() <= 19
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && degrees.iter().all(|v| (-180.0..=180.0).contains(v))
        })
}

/// Evaluated once for the editor, static export and reference tests.
pub struct Posed {
    pub positions: Vec<Vec3>,
    pub joints: Vec<Vec3>,
    /// Largest positional difference (metres) if limited to four weights.
    pub four_weight_error: f32,
}

type ExtraWeights = (usize, Vec<(u16, f32)>);

pub(super) struct BodyRig {
    pub rig: Rig,
    neutral: Vec<Vec3>,
    basis: Vec<Vec3>,
    frames: Vec<Quat>,
    // Keep the complete source weights for vertices where top-four loses data.
    extra: Vec<ExtraWeights>,
}

fn vectors(model: &mut Model, key: &str, tail: &[usize], rows: usize) -> Result<Vec<Vec3>> {
    let data = model.floats(key, tail, rows)?;
    if data.len() != rows * tail.iter().product::<usize>() || data.iter().any(|v| v.abs() > 10.) {
        return Err(invalid(&format!("invalid {key}")));
    }
    Ok(data
        .as_chunks::<3>()
        .0
        .iter()
        .copied()
        .map(Vec3::from)
        .collect())
}

impl BodyRig {
    pub(super) fn read(model: &mut Model, vertices: usize, ids: usize) -> Result<Option<Self>> {
        // Shape-only archives are still usable. A partially present rig must
        // never silently become a different skeleton.
        const KEYS: [&str; 7] = [
            "joint_names",
            "joint_parent_indices",
            "template_joint_positions",
            "joint_identity_basis",
            "bone_aligned_template_joint_orientations",
            "skinning_weights",
            "rotation_frame",
        ];
        if !KEYS
            .iter()
            .any(|key| model.0.index_for_name(&format!("{key}.npy")).is_some())
        {
            return Ok(None);
        }
        if unicode(&model.array("rotation_frame", "scalar", &[], 16)?)? != "bone_aligned" {
            return Err(invalid("expected bone-aligned Body rotations"));
        }
        let names = model.array("joint_names", "<U19", &[], N)?;
        let parents = model.array("joint_parent_indices", "<i4", &[], N)?;
        if names.len() != N * 76 || parents.len() != N * 4 {
            return Err(invalid("expected 64 Body controls"));
        }
        let mut rig = Rig {
            name: "GNM Body".into(),
            ..Default::default()
        };
        for (i, (raw, p)) in names
            .as_chunks::<76>()
            .0
            .iter()
            .zip(parents.as_chunks::<4>().0)
            .enumerate()
        {
            let name = unicode(raw)?;
            if name.is_empty()
                || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || rig.bone_index(&name).is_some()
            {
                return Err(invalid("invalid or duplicate joint name"));
            }
            let parent = match i32::from_le_bytes(*p) {
                -1 if i == 0 && name == "hips" => None,
                p if p >= 0 && (p as usize) < i => Some(p as usize),
                _ => return Err(invalid("invalid Body joint hierarchy")),
            };
            rig.joints.push(Joint {
                name: name.clone(),
                anchor: vec![((vertices + i) as u32, 1.)],
            });
            // Each control acts at its own pivot. No inferred tail/roll is
            // used for binding, including leaves and both eyes.
            rig.bones.push(Bone {
                name,
                parent,
                head: i,
                tail: i,
                roll_plane: None,
            });
        }
        let neutral = vectors(model, "template_joint_positions", &[3], N)?;
        let basis = vectors(model, "joint_identity_basis", &[N, 3], ids)?;
        let rows = vectors(
            model,
            "bone_aligned_template_joint_orientations",
            &[3, 3],
            N,
        )?;
        let mut frames = Vec::with_capacity(N);
        for &[x, y, z] in rows.as_chunks::<3>().0 {
            let b = Mat3::from_cols(x, y, z).transpose();
            if (b.determinant() - 1.).abs() > 1e-4
                || !(b.transpose() * b).abs_diff_eq(Mat3::IDENTITY, 1e-4)
            {
                return Err(invalid("expected orthonormal Body bind frames"));
            }
            frames.push(Quat::from_mat3(&b).normalize());
        }
        let weights = model.floats("skinning_weights", &[vertices], N)?;
        if weights.len() != vertices * N {
            return Err(invalid("incomplete Body weights"));
        }
        let mut extra = Vec::new();
        for v in 0..vertices {
            let mut pairs = Vec::new();
            for (j, &weight) in weights[v..].iter().step_by(vertices).enumerate() {
                if weight < 0. {
                    return Err(invalid("negative Body skin weight"));
                }
                if weight > 0. {
                    pairs.push((j as u16, weight));
                }
            }
            if (pairs.iter().map(|p| p.1).sum::<f32>() - 1.).abs() > 1e-4 {
                return Err(invalid("expected normalized Body skin weights"));
            }
            if pairs.len() > 4 {
                extra.push((v, pairs.clone()));
            }
            rig.skin.push(Influence::from_pairs(pairs));
        }
        rig.validate(vertices, N)
            .map_err(|e| invalid(&e.to_string()))?;
        Ok(Some(Self {
            rig,
            neutral,
            basis,
            frames,
            extra,
        }))
    }

    fn transforms(
        &self,
        positions: &[Vec3],
        weights: &[f32],
        pose: &BodyPose,
        floor: f32,
    ) -> Result<(Vec<Mat4>, Vec<Mat4>)> {
        if !valid_pose(pose) || pose.keys().any(|name| self.rig.bone_index(name).is_none()) {
            return Err(invalid(
                "unknown Body joint or rotation outside -180..180 degrees",
            ));
        }
        let mut aux = self.neutral.clone();
        for (row, &weight) in self.basis.as_chunks::<N>().0.iter().zip(weights) {
            if weight != 0. {
                for (p, &delta) in aux.iter_mut().zip(row) {
                    *p += weight * delta;
                }
            }
        }
        for p in &mut aux {
            p.y -= floor;
        }
        let rest = self.rig.joint_positions(positions, &aux);
        let bind: Vec<_> = self
            .frames
            .iter()
            .zip(rest)
            .map(|(&q, p)| Mat4::from_rotation_translation(q, p))
            .collect();
        if pose.values().all(|angles| *angles == [0.; 3]) {
            return Ok((bind.clone(), bind));
        }
        let mut local = vec![Quat::IDENTITY; N];
        oxy_rig::pose::apply_offsets(&self.rig, &mut local, pose);
        let world = self.rig.pose_matrices(&bind, &local);
        Ok((bind, world))
    }

    pub(super) fn skeleton(
        &self,
        positions: &[Vec3],
        weights: &[f32],
        pose: &BodyPose,
        floor: f32,
    ) -> Result<crate::gltf::ExportSkeleton<'_>> {
        let (bind, world) = self.transforms(positions, weights, pose, floor)?;
        Ok(crate::gltf::ExportSkeleton {
            name: &self.rig.name,
            joint_names: self.rig.bones.iter().map(|b| b.name.as_str()).collect(),
            parents: self.rig.bones.iter().map(|b| b.parent).collect(),
            local: self.rig.local_bind(&world),
            inverse_bind: bind
                .into_iter()
                .map(|m| Mat4::from(glam::Affine3A::from_mat4(m).inverse()))
                .collect(),
        })
    }

    pub(super) fn pose(
        &self,
        mut positions: Vec<Vec3>,
        weights: &[f32],
        pose: &BodyPose,
        floor: f32,
    ) -> Result<Posed> {
        let (bind, world) = self.transforms(&positions, weights, pose, floor)?;
        let joints = world.iter().map(|m| m.w_axis.truncate()).collect();
        if pose.values().all(|angles| *angles == [0.; 3]) {
            return Ok(Posed {
                positions,
                joints,
                four_weight_error: 0.,
            });
        }
        let skin: Vec<_> = world
            .iter()
            .zip(bind)
            .map(|(&m, b)| m * b.inverse())
            .collect();
        let mut four_weight_error = 0.0_f32;
        let mut exceptions = self.extra.iter().peekable();
        for (i, (p, inf)) in positions.iter_mut().zip(&self.rig.skin).enumerate() {
            let blend = |j: u16, w: f32| skin[j as usize].transform_point3(*p) * w;
            let reduced: Vec3 = inf
                .bones
                .iter()
                .zip(inf.weights)
                .filter(|(_, w)| *w > 0.)
                .map(|(&j, w)| blend(j, w))
                .sum();
            if let Some((_, pairs)) = exceptions.next_if(|(v, _)| *v == i) {
                let full: Vec3 = pairs.iter().map(|&(j, w)| blend(j, w)).sum();
                four_weight_error = four_weight_error.max(full.distance(reduced));
                *p = full;
            } else {
                *p = reduced;
            }
        }
        Ok(Posed {
            positions,
            joints,
            four_weight_error,
        })
    }
}
