// Adapted for OxyCharacter from OxyBrush Beta #462/#463 (70cb1153).
// Copyright (c) 2026 The OxyBrush Contributors. Apache-2.0 (LICENSE-APACHE).
//! GNM bind-pose deformation, following gnm_common.vertex_positions_bind_pose.
use super::{body::BodyRig, invalid, open, unicode, BodyPose, Model, Posed};
use crate::CharacterAsset;
use crate::Result;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Read, ops::RangeInclusive, path::Path};

/// Only non-neutral weights are persisted, keyed by family and exact source name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub variant: String,
    pub sha256: [u8; 32],
    pub identity: BTreeMap<String, f32>,
    pub expression: BTreeMap<String, f32>,
}

/// One coefficient in the archive's original order and native units.
pub struct Channel {
    pub name: String,
    pub range: RangeInclusive<f32>,
    pub(super) offsets: Vec<(u32, Vec3)>,
}

/// Immutable local basis data. Identity channels precede expression channels.
pub struct Shape {
    template: CharacterAsset,
    recipe: Recipe,
    channels: Vec<Channel>,
    identity_count: usize,
    body: Option<BodyRig>,
}

impl Shape {
    /// Validate the archive and decode its two displacement bases.
    pub fn read(path: &Path) -> Result<Self> {
        Self::read_until_cancelled(path, || false)
    }

    pub fn read_until_cancelled(path: &Path, cancelled: impl Fn() -> bool) -> Result<Self> {
        let (mut model, template, variant) = open(path)?;
        let (identity_width, expression_width) = match variant.as_str() {
            "body" => (24, 21),
            "openxr_head" => (9, 22),
            _ => (9, 21),
        };
        let mut channels: Vec<Channel> = Vec::new();
        let mut identity_count = 0;
        for (name, width, basis) in [
            ("identity_names", identity_width, "vertex_identity_basis"),
            ("expression_names", expression_width, "expression_basis"),
        ] {
            let names = model.array(name, &format!("<U{width}"), &[], 384)?;
            let start = channels.len();
            for raw in names.chunks_exact(width * 4) {
                let label = unicode(raw)?;
                if label.is_empty()
                    || label.chars().any(char::is_control)
                    || channels[start..].iter().any(|c| c.name == label)
                {
                    return Err(invalid("invalid or duplicate coefficient name"));
                }
                let range = if variant == "openxr_head" && basis == "expression_basis" {
                    0.0..=1.0
                } else {
                    -3.0..=3.0
                };
                channels.push(Channel {
                    name: label,
                    range,
                    offsets: Vec::new(),
                });
            }
            let rows = &mut channels[start..];
            if start == 0 {
                identity_count = rows.len();
            }
            if start == 0 && variant == "body" {
                skeletal_ranges(&mut model, rows)?;
            }
            read_basis(
                &mut model,
                basis,
                template.mesh.base.vertex_count(),
                rows,
                &cancelled,
            )?;
        }
        if cancelled() {
            return Err(invalid("cancelled"));
        }
        let body = if variant == "body" {
            BodyRig::read(
                &mut model,
                template.mesh.base.vertex_count(),
                identity_count,
            )?
        } else {
            None
        };
        let sha256 = Sha256::digest(model.0.into_inner().into_inner()).into();
        let recipe = Recipe {
            variant,
            sha256,
            identity: Default::default(),
            expression: Default::default(),
        };
        Ok(Self {
            template,
            channels,
            identity_count,
            body,
            recipe,
        })
    }

    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }
    pub fn identity_count(&self) -> usize {
        self.identity_count
    }
    pub fn template(&self) -> &CharacterAsset {
        &self.template
    }
    pub fn neutral(&self) -> Recipe {
        self.recipe.clone()
    }
    pub fn weights(&self, recipe: &Recipe) -> Result<Vec<f32>> {
        if recipe.sha256 != self.recipe.sha256 || recipe.variant != self.recipe.variant {
            return Err(invalid("choose the original archive for this character"));
        }
        let mut weights = vec![0.; self.channels.len()];
        for (map, range) in [
            (&recipe.identity, 0..self.identity_count),
            (&recipe.expression, self.identity_count..self.channels.len()),
        ] {
            for (name, &value) in map {
                let i = range
                    .clone()
                    .find(|&i| self.channels[i].name == *name)
                    .ok_or_else(|| invalid(&format!("unknown coefficient {name}")))?;
                if !self.channels[i].range.contains(&value) {
                    return Err(invalid(&format!("coefficient {name} outside slider range")));
                }
                weights[i] = value;
            }
        }
        Ok(weights)
    }
    /// Expression channels in source order, independent of identity.
    pub fn expressions(&self) -> &[Channel] {
        &self.channels[self.identity_count..]
    }

    /// Bake identity and unselected expressions. Keep the selected channels
    /// in bind space so readers can change their weights before skinning.
    pub fn export_editable(
        &self,
        recipe: &Recipe,
        pose: &BodyPose,
        options: &super::ExportOptions,
        path: &Path,
    ) -> Result<()> {
        let mut weights = self.weights(recipe)?;
        if !options.editable() || options.blendshapes.len() > super::MAX_BLENDSHAPES {
            return Err(invalid("select a rig or up to 68 expression channels"));
        }
        // Preserve the current ground plane even if a selected delta moves
        // the lowest point. Changing weights in a GLB never recentres it.
        let (_, floor) = self.grounded(&weights);
        let mut targets = Vec::new();
        for (channel, weight) in self
            .expressions()
            .iter()
            .zip(&mut weights[self.identity_count..])
        {
            if options.blendshapes.contains(&channel.name) {
                targets.push((channel, *weight));
                *weight = 0.;
            }
        }
        if targets.len() != options.blendshapes.len() {
            return Err(invalid("unknown expression blendshape"));
        }
        let mut positions = self.blend(&weights);
        for v in &mut positions {
            v.y -= floor;
        }
        let skin = if options.rigged {
            let body = self
                .body
                .as_ref()
                .ok_or_else(|| invalid("rigged export requires a Body rig"))?;
            let skeleton =
                body.skeleton(&positions, &weights[..self.identity_count], pose, floor)?;
            Some((skeleton, body.rig.skin.as_slice()))
        } else if !pose.is_empty() {
            return Err(invalid(
                "include the Body rig or reset the pose to export blendshapes",
            ));
        } else {
            None
        };
        super::write_scene(&self.template, &positions, skin, &targets, path)
    }

    /// Ground bodies on their feet. Keep head placement fixed at neutral
    /// so an expression that lowers the chin cannot move the entire mesh.
    pub fn placed(&self, recipe: &Recipe) -> Result<Vec<Vec3>> {
        Ok(self.grounded(&self.weights(recipe)?).0)
    }

    pub fn bones(&self) -> &[oxy_rig::Bone] {
        self.body
            .as_ref()
            .map_or(&[], |body| body.rig.bones.as_slice())
    }

    /// Pose the shaped mesh around its identity-dependent joint pivots.
    /// Ground the bind pose once, before any rotation.
    pub fn posed(&self, recipe: &Recipe, pose: &BodyPose) -> Result<Posed> {
        let weights = self.weights(recipe)?;
        let (positions, floor) = self.grounded(&weights);
        match &self.body {
            Some(body) => body.pose(positions, &weights[..self.identity_count], pose, floor),
            None if pose.is_empty() => Ok(Posed {
                positions,
                joints: Vec::new(),
                four_weight_error: 0.,
            }),
            None => Err(invalid("posing requires a linked Body rig")),
        }
    }

    fn grounded(&self, weights: &[f32]) -> (Vec<Vec3>, f32) {
        let mut positions = self.blend(weights);
        let reference = if self.recipe.variant == "body" {
            &positions
        } else {
            &self.template.mesh.base.positions
        };
        let floor = reference.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        for p in &mut positions {
            p.y -= floor;
        }
        (positions, floor)
    }

    /// Rebuild from neutral on each evaluation, so resetting any combination
    /// of controls never accumulates floating point drift.
    pub fn evaluate(&self, recipe: &Recipe) -> Result<Vec<Vec3>> {
        Ok(self.blend(&self.weights(recipe)?))
    }

    fn blend(&self, weights: &[f32]) -> Vec<Vec3> {
        let mut positions = self.template.mesh.base.positions.clone();
        for (channel, &weight) in self.channels.iter().zip(weights) {
            if weight == 0.0 {
                continue;
            }
            for &(i, d) in &channel.offsets {
                positions[i as usize] += weight * d;
            }
        }
        positions
    }
}

// Per-bone controls are length ratios, unlike standard deviation PCA weights.
// The columns of the mapping follow skel_* in identity_names order.
fn skeletal_ranges(model: &mut Model, rows: &mut [Channel]) -> Result<()> {
    let bones: Vec<_> = rows
        .iter_mut()
        .filter(|r| r.name.starts_with("skel_"))
        .collect();
    let n = bones.len();
    if n != 61 {
        return Err(invalid("expected 61 skeletal components"));
    }
    let map = model.floats("skeletal_pca_mapping", &[n], n)?;
    if map.len() != n * n {
        return Err(invalid("incomplete skeletal mapping"));
    }
    for (i, bone) in bones.into_iter().enumerate() {
        let limit = 3.0
            * map[i..]
                .iter()
                .step_by(n)
                .map(|x| x * x)
                .sum::<f32>()
                .sqrt();
        if !(limit > 0.0 && limit <= 3.0) {
            return Err(invalid("invalid skeletal scale"));
        }
        bone.range = -limit..=limit;
    }
    Ok(())
}

// Stream one displacement field at a time. Mouth and eye coefficients
// mostly contain exact zeros, especially on Body. Keep only affected points.
fn read_basis(
    model: &mut Model,
    name: &str,
    n: usize,
    rows: &mut [Channel],
    cancelled: &impl Fn() -> bool,
) -> Result<()> {
    if n == 0 || n > 40_000 {
        return Err(invalid("too many vertices for parametric preview"));
    }
    let (mut reader, size) = model.reader(name, "<f4", &[n, 3], rows.len())?;
    if size != rows.len() * n * 12 {
        return Err(invalid("coefficient and basis counts differ"));
    }
    let mut buf = vec![0; n * 12];
    for row in rows {
        if cancelled() {
            return Err(invalid("cancelled"));
        }
        reader.read_exact(&mut buf)?;
        let vectors = buf.as_chunks::<12>().0;
        for (i, vector) in vectors.iter().enumerate() {
            let v = vector.as_chunks::<4>().0;
            let d = Vec3::new(
                f32::from_le_bytes(v[0]),
                f32::from_le_bytes(v[1]),
                f32::from_le_bytes(v[2]),
            );
            if !d.is_finite() || d.abs().max_element() > 1.0 {
                return Err(invalid("invalid displacement vector"));
            }
            if d != Vec3::ZERO {
                row.offsets.push((i as u32, d));
            }
        }
        row.offsets.shrink_to_fit();
    }
    if reader.read(&mut [0])? != 0 {
        return Err(invalid("trailing displacement data"));
    }
    Ok(())
}
