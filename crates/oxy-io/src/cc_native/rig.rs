use std::collections::{HashMap, HashSet};

use glam::{Mat4, Vec3};
use oxy_rig::{Bone, Influence, Joint, Rig};

use super::{label_bytes, words, z_up};
use crate::{IoError, Result};

const ROOT: &str = "RL_BoneRoot";
const FIRST_REFERENCE: &str = "CC_Base_FacialBone";
const NODE_MARKER: [u8; 8] = [0x50, 0x50, 0xc0, 0x11, 0, 0, 0, 0];
const MAX_BONES: usize = 256;
const MAX_INFLUENCES: usize = 16;
const MAX_NAME: usize = 80;
const REFERENCE_GAP: usize = 77;

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, size: usize) -> Option<&'a [u8]> {
        let (value, rest) = self.0.split_at_checked(size)?;
        self.0 = rest;
        Some(value)
    }

    fn word(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }

    fn id(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn label(&mut self) -> Option<String> {
        let len = self.word()?;
        if !(1..=MAX_NAME).contains(&len) {
            return None;
        }
        let chars: Vec<_> = self
            .take(len * 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect();
        let label = String::from_utf16(&chars).ok()?;
        (label == ROOT
            || label.starts_with("CC_Base_")
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .then_some(label)
    }

    fn matrix(&mut self) -> Option<Mat4> {
        let mut values = [0.0; 16];
        for (value, word) in values.iter_mut().zip(words(self.take(64)?)) {
            *value = f32::from_bits(word);
        }
        let transform = Mat4::from_cols_array(&values);
        let determinant = transform.determinant();
        (values.iter().all(|v| v.abs() < 10_000.0)
            && [values[3], values[7], values[11], values[15]] == [0.0, 0.0, 0.0, 1.0]
            && (0.0001..1000.0).contains(&determinant))
        .then_some(transform)
    }
}

struct Skin {
    transforms: Vec<Mat4>,
    weights: Vec<Vec<(u16, f32)>>,
    palette: Vec<u64>,
}

impl Skin {
    fn parse(data: &[u8], vertices: usize) -> Option<Self> {
        let mut data = Cursor(data);
        let count = data.word()?;
        if !(1..=MAX_BONES).contains(&count) {
            return None;
        }
        let transforms = (0..count)
            .map(|_| data.matrix())
            .collect::<Option<Vec<_>>>()?;

        // The supported record uses an identity correction table.
        if data.word()? != count
            || !(0..count).all(|_| data.matrix() == Some(Mat4::IDENTITY))
            || data.word()? != 1
            || data.word()? != vertices
        {
            return None;
        }

        let mut weights = Vec::with_capacity(vertices);
        for _ in 0..vertices {
            let len = data.word()?;
            if !(1..=MAX_INFLUENCES).contains(&len) {
                return None;
            }
            let values = words(data.take(len * 4)?).map(f32::from_bits);
            let indices = words(data.take(len * 4)?);
            let mut row: Vec<_> = indices
                .zip(values)
                .map(|(i, value)| (i as usize, value))
                .collect();
            if row
                .iter()
                .any(|&(i, w)| i >= count || !(0.0..=1.0001).contains(&w))
                || (row.iter().map(|&(_, w)| w).sum::<f32>() - 1.0).abs() > 0.002
            {
                return None;
            }
            row.sort_unstable_by_key(|&(i, _)| i);
            if row.windows(2).any(|pair| pair[0].0 == pair[1].0) {
                return None;
            }
            weights.push(row.into_iter().map(|(i, w)| (i as u16, w)).collect());
        }

        if data.word()? != count {
            return None;
        }
        let palette = (0..count).map(|_| data.id()).collect::<Option<Vec<_>>>()?;
        if palette.contains(&0) || palette.iter().collect::<HashSet<_>>().len() != count {
            return None;
        }
        Some(Self {
            transforms,
            weights,
            palette,
        })
    }
}

struct Node {
    name: String,
    children: Vec<u64>,
}

fn read_node(data: &[u8]) -> Option<(u64, Node)> {
    let mut data = Cursor(data);
    data.word()?; // Node subtype
    let id = data.id()?;
    let name = data.label()?;
    // The observed bone node stores children after its transform and flags.
    data.take(132)?;
    let count = data.word()?;
    if count > MAX_BONES {
        return None;
    }
    let children = (0..count).map(|_| data.id()).collect::<Option<Vec<_>>>()?;
    let end = data.take(11)?;
    let tail_tag = words(&end[1..5]).next().map(f32::from_bits)?;
    if end[0] != 1 || !matches!(tail_tag, 5.0 | 10.0) || end[5..] != [0; 6] {
        return None;
    }
    (id != 0).then_some((id, Node { name, children }))
}

fn read_nodes(data: &[u8]) -> Option<HashMap<u64, Node>> {
    let mut nodes = HashMap::new();
    for (offset, _) in data
        .windows(NODE_MARKER.len())
        .enumerate()
        .filter(|(_, bytes)| *bytes == NODE_MARKER)
    {
        let Some((id, node)) = read_node(&data[offset + NODE_MARKER.len()..]) else {
            continue;
        };
        if nodes.len() >= MAX_BONES * 16 || nodes.insert(id, node).is_some() {
            return None;
        }
    }
    Some(nodes)
}

fn read_reference(data: &[u8]) -> Option<HashMap<String, Mat4>> {
    let marker = label_bytes(FIRST_REFERENCE);
    let offset = data
        .windows(marker.len())
        .rposition(|bytes| bytes == marker)?;
    let mut data = Cursor(data.get(offset.checked_sub(4)?..)?);
    let count = data.word()?;
    if !(1..=MAX_BONES).contains(&count) {
        return None;
    }
    let mut matrices = HashMap::new();
    for _ in 0..count {
        if matrices.insert(data.label()?, data.matrix()?).is_some() {
            return None;
        }
    }
    (data.0.is_empty() && matrices.contains_key(ROOT)).then_some(matrices)
}

struct Hierarchy<'a> {
    nodes: &'a HashMap<u64, Node>,
    parents: HashMap<u64, Vec<u64>>,
    order: Vec<u64>,
}

impl<'a> Hierarchy<'a> {
    fn from_palette(nodes: &'a HashMap<u64, Node>, palette: &[u64]) -> Option<Self> {
        let mut hierarchy = Self {
            nodes,
            parents: HashMap::new(),
            order: Vec::new(),
        };
        for (&id, node) in nodes {
            for &child in &node.children {
                hierarchy.parents.entry(child).or_default().push(id);
            }
        }
        for &id in palette {
            hierarchy.visit(id, &mut HashSet::new())?;
        }
        let mut names = HashSet::new();
        hierarchy
            .order
            .iter()
            .all(|id| names.insert(&nodes[id].name))
            .then_some(hierarchy)
    }

    fn parent(&self, id: u64) -> Option<Option<u64>> {
        if self.nodes.get(&id)?.name == ROOT {
            return Some(None);
        }
        match self.parents.get(&id)?.as_slice() {
            &[parent] => Some(Some(parent)),
            _ => None,
        }
    }

    fn visit(&mut self, id: u64, visiting: &mut HashSet<u64>) -> Option<()> {
        if self.order.contains(&id) {
            return Some(());
        }
        if self.order.len() + visiting.len() >= MAX_BONES || !visiting.insert(id) {
            return None;
        }
        if let Some(parent) = self.parent(id)? {
            self.visit(parent, visiting)?;
        }
        visiting.remove(&id);
        self.order.push(id);
        Some(())
    }
}

fn read_skin(data: &[u8], object: u64, vertices: usize) -> Option<(Skin, HashMap<String, Mat4>)> {
    let marker = [object.to_le_bytes().as_slice(), &[0; 16]].concat();
    let mut records = data
        .windows(marker.len())
        .enumerate()
        .filter(|(_, bytes)| *bytes == marker)
        .filter_map(|(offset, _)| {
            let end = offset.checked_sub(REFERENCE_GAP)?;
            if data[offset - 1] != 1 {
                return None;
            }
            let skin = Skin::parse(&data[offset + marker.len()..], vertices)?;
            let reference = read_reference(&data[end.saturating_sub(64 * 1024)..end])?;
            Some((skin, reference))
        });
    let matched = records.next()?;
    records.next().is_none().then_some(matched)
}

impl Hierarchy<'_> {
    fn frames(&self, skin: &Skin, reference: &HashMap<String, Mat4>) -> Option<HashMap<u64, Mat4>> {
        let saved: HashMap<_, _> = skin
            .palette
            .iter()
            .copied()
            .zip(skin.transforms.iter().copied())
            .collect();
        let get_reference = |id| reference.get(&self.nodes.get(&id)?.name).copied();
        let mut frames = HashMap::new();
        for &id in &self.order {
            let original = get_reference(id)?;
            let frame = if let Some(&frame) = saved.get(&id) {
                frame
            } else if self.nodes[&id].name == ROOT {
                original
            } else {
                // A control such as the upper arm may have no weights of its own.
                // Use the nearest weighted parent or child in the reference pose
                // to carry its frame into the body cache's pose.
                let (_, proxy_frame, proxy_reference) = self.nodes[&id]
                    .children
                    .iter()
                    .copied()
                    .chain(self.parent(id)?)
                    .filter_map(|proxy| {
                        let neutral = get_reference(proxy)?;
                        let distance = neutral.w_axis.distance_squared(original.w_axis);
                        (distance <= 16.0).then_some((distance, *saved.get(&proxy)?, neutral))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))?;
                proxy_frame * proxy_reference.inverse() * original
            };
            if !frame.is_finite() {
                return None;
            }
            frames.insert(id, frame);
        }
        Some(frames)
    }
}

pub(super) fn read(data: &[u8], object: u64, vertices: usize) -> Result<(Rig, Vec<Vec3>)> {
    let unsupported =
        |part| IoError::Invalid(format!("Unsupported or ambiguous native body {part}"));
    let (skin, reference) =
        read_skin(data, object, vertices).ok_or_else(|| unsupported("skin record"))?;
    let nodes = read_nodes(data).ok_or_else(|| unsupported("bone records"))?;
    let hierarchy =
        Hierarchy::from_palette(&nodes, &skin.palette).ok_or_else(|| unsupported("hierarchy"))?;
    let frames = hierarchy
        .frames(&skin, &reference)
        .ok_or_else(|| unsupported("bone frames"))?;

    let indices: HashMap<_, _> = hierarchy
        .order
        .iter()
        .copied()
        .enumerate()
        .map(|(index, id)| (id, index))
        .collect();
    let mut rig = Rig {
        name: "Native avatar body".into(),
        ..Default::default()
    };
    let mut aux = Vec::new();
    for id in hierarchy.order.iter().copied() {
        let frame = frames[&id];
        let name = &nodes[&id].name;
        let head = z_up(frame.w_axis.truncate()) * 0.01;
        let x = z_up(frame.x_axis.truncate()).normalize();
        let y = z_up(frame.y_axis.truncate()).normalize();
        let z = x
            .cross(y)
            .try_normalize()
            .ok_or_else(|| unsupported("bone axes"))?;
        let length = nodes[&id]
            .children
            .iter()
            .filter_map(|child| {
                let delta = z_up(frames.get(child)?.w_axis.truncate()) * 0.01 - head;
                let along = delta.dot(y);
                (along > 0.005 && along > delta.length() * 0.6).then_some(along)
            })
            .min_by(f32::total_cmp)
            .unwrap_or(0.02);
        let start = aux.len();
        for (suffix, point) in [
            ("head", head),
            ("tail", head + y * length),
            ("roll", head + z * length),
        ] {
            rig.joints.push(Joint {
                name: format!("{name}_{suffix}"),
                anchor: vec![((vertices + aux.len()) as u32, 1.0)],
            });
            aux.push(point);
        }
        rig.bones.push(Bone {
            name: name.clone(),
            parent: hierarchy.parent(id).flatten().map(|p| indices[&p]),
            head: start,
            tail: start + 1,
            roll_plane: Some([start, start + 1, start + 2]),
        });
    }
    rig.skin = skin
        .weights
        .into_iter()
        .map(|row| {
            Influence::from_pairs(
                row.into_iter()
                    .map(|(index, weight)| (indices[&skin.palette[index as usize]] as u16, weight))
                    .collect(),
            )
        })
        .collect();
    rig.validate(vertices, aux.len())
        .map_err(|error| IoError::Invalid(error.to_string()))?;
    Ok((rig, aux))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    fn word_bytes(values: &[u32]) -> impl Iterator<Item = u8> + '_ {
        values.iter().flat_map(|value| value.to_le_bytes())
    }

    fn matrix_bytes(matrix: Mat4) -> impl Iterator<Item = u8> {
        matrix
            .to_cols_array()
            .into_iter()
            .flat_map(f32::to_le_bytes)
    }

    #[test]
    fn matches_a_body_skin_by_id_and_keeps_unweighted_parents() {
        let root = 10u64;
        let control = 11u64;
        let skin_bone = 12u64;
        let object = 43u64;
        let control_name = "CC_Base_TestControl";
        let mut data = Vec::new();
        for (id, name, children) in [
            (root, ROOT, &[control][..]),
            (control, control_name, &[skin_bone][..]),
            (skin_bone, FIRST_REFERENCE, &[][..]),
        ] {
            data.extend(NODE_MARKER);
            data.extend(0u32.to_le_bytes());
            data.extend(id.to_le_bytes());
            data.extend(label_bytes(name));
            data.extend([0; 132]);
            data.extend((children.len() as u32).to_le_bytes());
            data.extend(children.iter().flat_map(|id| id.to_le_bytes()));
            data.push(1);
            data.extend(5.0f32.to_le_bytes());
            data.extend([0; 6]);
        }

        data.extend(3u32.to_le_bytes());
        for (name, frame) in [
            (FIRST_REFERENCE, Mat4::from_translation(Vec3::Z)),
            (control_name, Mat4::IDENTITY),
            (ROOT, Mat4::IDENTITY),
        ] {
            data.extend(label_bytes(name));
            data.extend(matrix_bytes(frame));
        }
        data.extend([0; REFERENCE_GAP - 1]);
        data.push(1);
        data.extend(object.to_le_bytes());
        data.extend([0; 16]);
        data.extend(1u32.to_le_bytes());
        data.extend(matrix_bytes(Mat4::from_translation(Vec3::new(
            0.0, 0.0, 101.0,
        ))));
        data.extend(1u32.to_le_bytes());
        data.extend(matrix_bytes(Mat4::IDENTITY));
        data.extend(word_bytes(&[1, 1, 1, 1.0f32.to_bits(), 0, 1]));
        data.extend(skin_bone.to_le_bytes());

        let (rig, aux) = read(&data, object, 1).unwrap();
        assert_eq!(rig.bones[1].name, control_name);
        assert_eq!(rig.bones[2].parent, Some(1));
        assert_eq!(rig.skin[0].bones[0], 2);
        let points = [Vec3::new(0.0, 2.0, 0.0)];
        let bind = rig.bind_matrices(&rig.joint_positions(&points, &aux));
        assert!(bind[1].w_axis.truncate().abs_diff_eq(Vec3::Y, 1e-6));
        let posed = rig.pose_matrices(&bind, &[Quat::IDENTITY, Quat::from_rotation_y(0.5)]);
        let (moved, _) = rig.skin_points(&points, &[Vec3::Y], &bind, &posed);
        assert!(moved[0].distance(points[0]) > 0.4);

        assert!(read(&data, object + 1, 1).is_err());
        assert!(read(&data, object, 2).is_err());
        for end in 0..data.len() {
            assert!(read(&data[..end], object, 1).is_err());
        }

        let end = data.len();
        // The original weighted bone must resolve uniquely to an actual node.
        data[end - 8..].copy_from_slice(&99u64.to_le_bytes());
        assert!(read(&data, object, 1).is_err());
    }
}
