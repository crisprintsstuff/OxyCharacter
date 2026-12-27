// Adapted for OxyCharacter from OxyBrush Beta #462/#463 (70cb1153).
// Copyright (c) 2026 The OxyBrush Contributors. Apache-2.0 (LICENSE-APACHE).
//! Local GNM v4 Shape templates. Ordinary imports skip the deformation
//! bases. Load a [Shape] explicitly to evaluate identity and expression.
//! Schema and tile conventions: https://github.com/google/GNM/tree/main/gnm/shape
use crate::{AssetMeta, CharacterAsset, IoError, Result};
use glam::Vec3;
use oxy_mesh::{Mesh, MorphableMesh, RenderMesh};
use std::io::Cursor;
use std::{fs::File, io::Read, path::Path};
use zip::ZipArchive;

mod body;
pub use body::{add_rotation, valid_pose, BodyPose, Posed};
mod shape;
pub use shape::{Channel, Recipe, Shape};

fn invalid(detail: &str) -> IoError {
    IoError::Invalid(format!("Google GNM template: {detail}"))
}

/// The published v4 files use NumPy's canonical NPY 1.0 headers. Accept only
/// their little-endian, C-order subset. Validate declared sizes against
/// bounded dimensions, then require exact reads and EOF (including CRC).
struct Model(ZipArchive<Cursor<Vec<u8>>>);

impl Model {
    fn reader<'a>(
        &'a mut self,
        name: &str,
        dtype: &str,
        tail: &[usize],
        max_rows: usize,
    ) -> Result<(impl Read + use<'a>, usize)> {
        let err = || invalid(&format!("missing or invalid {name} array"));
        let mut entry = self.0.by_name(&format!("{name}.npy")).map_err(|_| err())?;
        let width = dtype
            .strip_prefix("<U")
            .map_or(4, |n| 4 * n.parse::<usize>().expect("fixed Unicode width"));
        let row_size = width * tail.iter().product::<usize>();
        let limit = max_rows * row_size;
        let mut prefix = [0; 10];
        entry.read_exact(&mut prefix).map_err(|_| err())?;
        let len = u16::from_le_bytes([prefix[8], prefix[9]]) as usize;
        if &prefix[..8] != b"\x93NUMPY\x01\x00" || len > 1024 {
            return Err(err());
        }
        let mut header = vec![0; len];
        entry.read_exact(&mut header).map_err(|_| err())?;
        let header = std::str::from_utf8(&header).map_err(|_| err())?.trim_end();
        let size = entry
            .size()
            .checked_sub((10 + len) as u64)
            .ok_or_else(err)?;
        if size == 0 || size > limit as u64 || !(size as usize).is_multiple_of(row_size) {
            return Err(err());
        }
        let rows = size as usize / row_size;
        let (dtype, shape) = if dtype == "scalar" {
            (format!("<U{rows}"), String::new())
        } else {
            let mut shape = format!("{rows},");
            for (i, n) in tail.iter().enumerate() {
                if i != 0 {
                    shape.push(',');
                }
                shape.push_str(&format!(" {n}"));
            }
            (dtype.to_owned(), shape)
        };
        if header != format!("{{'descr': '{dtype}', 'fortran_order': False, 'shape': ({shape}), }}")
        {
            return Err(err());
        }
        Ok((entry, size as usize))
    }

    fn array(
        &mut self,
        name: &str,
        dtype: &str,
        tail: &[usize],
        max_rows: usize,
    ) -> Result<Vec<u8>> {
        let (mut reader, size) = self.reader(name, dtype, tail, max_rows)?;
        let mut bytes = Vec::new();
        reader
            .by_ref()
            .take(size as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() != size {
            return Err(invalid(&format!("wrong length for {name}")));
        }
        Ok(bytes)
    }

    fn floats(&mut self, name: &str, tail: &[usize], max_rows: usize) -> Result<Vec<f32>> {
        self.array(name, "<f4", tail, max_rows)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| {
                let x = f32::from_le_bytes(b);
                x.is_finite()
                    .then_some(x)
                    .ok_or_else(|| invalid(&format!("non-finite {name}")))
            })
            .collect()
    }
}

fn unicode(bytes: &[u8]) -> Result<String> {
    let mut text = String::new();
    for &b in bytes.as_chunks::<4>().0 {
        text.push(char::from_u32(u32::from_le_bytes(b)).ok_or_else(|| invalid("invalid Unicode"))?);
    }
    Ok(text.trim_end_matches('\0').to_owned())
}

// Group names are stable across Head and Body, but their indices differ.
// A face belongs to a region only when all four corners belong to it.
// See GNM's gnm_udim.py. Two regions share the teeth and gums tile.
fn regions(model: &mut Model, vertices: usize) -> Result<Vec<u8>> {
    let labels = model.array("vertex_group_names", "<U32", &[], 128)?;
    let labels = labels
        .as_chunks::<128>()
        .0
        .iter()
        .map(|s| unicode(s))
        .collect::<Result<Vec<_>>>()?;
    if labels
        .iter()
        .collect::<std::collections::HashSet<_>>()
        .len()
        != labels.len()
    {
        return Err(invalid("duplicate vertex group"));
    }
    let weights = model.floats("vertex_groups", &[vertices], labels.len())?;
    if weights.len() != labels.len() * vertices {
        return Err(invalid("vertex group count mismatch"));
    }
    let group = |name: &str| -> Result<&[f32]> {
        let i = labels
            .iter()
            .position(|s| s == name)
            .ok_or_else(|| invalid(&format!("missing {name}")))?;
        Ok(&weights[i * vertices..(i + 1) * vertices])
    };
    let skin = group("skin")?;
    let left = group("left_eye")?;
    let right = group("right_eye")?;
    let inside = group("eye_interiors")?;
    let outside = group("eye_exteriors")?;
    let upper = group("upper_teeth_and_gums")?;
    let lower = group("lower_teeth_and_gums")?;
    let tongue = group("tongue")?;
    Ok((0..vertices)
        .map(|v| {
            let membership = [
                skin[v] > 0.,
                left[v] > 0. && inside[v] > 0.,
                left[v] > 0. && outside[v] > 0.,
                right[v] > 0. && inside[v] > 0.,
                right[v] > 0. && outside[v] > 0.,
                upper[v] > 0. || lower[v] > 0.,
                tongue[v] > 0.,
            ];
            membership
                .iter()
                .enumerate()
                .fold(0, |bits, (i, &yes)| bits | (u8::from(yes) << i))
        })
        .collect())
}

/// A validated neutral template, without loading any deformation arrays.
pub fn template(path: &Path) -> Result<CharacterAsset> {
    open(path).map(|(_, asset, _)| asset)
}

fn open(path: &Path) -> Result<(Model, CharacterAsset, String)> {
    const LIMIT: u64 = 128 * 1024 * 1024;
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(invalid("expected a regular file"));
    }
    let mut data = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Err(invalid("archive exceeds 128 MiB"));
    }
    let zip =
        ZipArchive::new(Cursor::new(data)).map_err(|_| invalid("expected a GNM v4 .npz file"))?;
    if zip.len() > 256 || zip.has_duplicate_names() {
        return Err(invalid("too many or duplicate entries"));
    }
    let mut model = Model(zip);
    let variant = unicode(&model.array("variant", "scalar", &[], 16)?)?;
    if unicode(&model.array("version", "scalar", &[], 16)?)? != "4.0"
        || !matches!(variant.as_str(), "head" | "openxr_head" | "body")
    {
        return Err(invalid("expected v4.0 Head, OpenXR Head or Body"));
    }
    let positions: Vec<_> = model
        .floats("template_vertex_positions", &[3], 65_536)?
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&p| Vec3::from(p))
        .collect();
    let masks = regions(&mut model, positions.len())?;
    let quads = model.array("quads", "<i4", &[4], 65_536)?;
    let n = quads.len() / 16;
    let uv = model.floats("quad_uvs", &[4, 2], n)?;
    if uv.len() != n * 8 || uv.iter().any(|x| !(0.0..=1.0).contains(x)) {
        return Err(invalid("expected four unit-square UVs per quad"));
    }
    if positions.iter().any(|v| v.abs().max_element() > 10.) {
        return Err(invalid("invalid template coordinates"));
    }
    let mut indices = Vec::with_capacity(n * 6);
    let mut corners = Vec::with_capacity(n * 6);
    for (i, bytes) in quads.as_chunks::<16>().0.iter().enumerate() {
        let q: [u32; 4] = std::array::from_fn(|j| u32::from_le_bytes(bytes.as_chunks::<4>().0[j]));
        if q.iter()
            .enumerate()
            .any(|(j, &v)| v as usize >= positions.len() || q[..j].contains(&v))
        {
            return Err(invalid("quad has invalid or repeated vertex indices"));
        }
        let common = q.iter().fold(u8::MAX, |mask, &v| mask & masks[v as usize]);
        if common.count_ones() != 1 {
            return Err(invalid("quad has no unique UV region"));
        }
        let tile = common.trailing_zeros();
        // Preserve the 0–2 diagonal. UV seams split only the render vertices.
        for j in [0, 1, 2, 2, 3, 0] {
            let k = 8 * i + 2 * j;
            indices.push(q[j]);
            // Roundoff near a tile boundary must not change the region.
            let u = (uv[k] + tile as f32).min(((tile + 1) as f32).next_down());
            corners.push((q[j], [u, 1. - uv[k + 1]]));
        }
    }
    let base = Mesh::new(positions, indices).map_err(|_| invalid("invalid triangles"))?;
    let render = RenderMesh::from_corners(corners);
    let asset = CharacterAsset {
        meta: AssetMeta {
            name: match variant.as_str() {
                "body" => "GNM Body (preview)",
                "openxr_head" => "GNM OpenXR Head",
                _ => "GNM Head",
            }
            .into(),
            source: "Google GNM Shape 4.0".into(),
            license: "Apache-2.0".into(),
        },
        mesh: MorphableMesh {
            base,
            targets: vec![],
            aux: vec![],
        },
        catalog: Default::default(),
        rig: None,
        render: Some(render),
    };
    Ok((model, asset, variant))
}

/// Fallback material colors by zero-based UDIM tile. Preserve both cornea
/// surfaces but mask them out until a transparent material is available.
pub fn tile_color(tile: usize) -> [f32; 4] {
    match tile {
        1 | 3 => [0.78, 0.80, 0.76, 1.],
        2 | 4 => [1., 1., 1., 0.],
        5 => [0.85, 0.78, 0.65, 1.],
        6 => [0.44, 0.09, 0.10, 1.],
        _ => [0.62, 0.40, 0.29, 1.],
    }
}

/// Enough for the entire v4.0 OpenXR Head expression set.
pub const MAX_BLENDSHAPES: usize = 68;

#[derive(Default)]
pub struct ExportOptions {
    pub rigged: bool,
    pub blendshapes: std::collections::BTreeSet<String>,
}

impl ExportOptions {
    pub fn editable(&self) -> bool {
        self.rigged || !self.blendshapes.is_empty()
    }
}

/// Export each populated tile with local UVs so single-tile readers can
/// distinguish the eye layers, mouth and skin. No starter materials or rig.
pub fn export(asset: &CharacterAsset, path: &Path) -> Result<()> {
    write_scene(asset, &asset.mesh.base.positions, None, &[], path)
}

fn write_scene(
    asset: &CharacterAsset,
    positions: &[Vec3],
    skin: Option<(crate::gltf::ExportSkeleton<'_>, &[oxy_rig::Influence])>,
    targets: &[(&Channel, f32)],
    path: &Path,
) -> Result<()> {
    use crate::gltf::{write_glb_scene, ExportMesh, ExportMorph};
    let base = &asset.mesh.base;
    let render = asset
        .render
        .as_ref()
        .ok_or_else(|| invalid("missing UVs"))?;
    if !render.matches(base) {
        return Err(invalid("inconsistent UV mesh"));
    }
    let normals = base.compute_normals(positions);
    let names = [
        "Skin",
        "Left eye",
        "Left cornea",
        "Right eye",
        "Right cornea",
        "Teeth and gums",
        "Tongue",
    ];
    let mut tiles: [Vec<_>; 7] = Default::default();
    for tri in render.indices.as_chunks::<3>().0 {
        let tile = render.uvs[tri[0] as usize][0].floor();
        if !(0.0..7.0).contains(&tile) {
            return Err(invalid("invalid UV tile"));
        }
        for &i in tri {
            let [u, v] = render.uvs[i as usize];
            if !(0.0..1.0).contains(&(u - tile)) || !(0.0..=1.0).contains(&v) {
                return Err(invalid("invalid UV corner"));
            }
            tiles[tile as usize].push((render.map[i as usize], [u - tile, v]));
        }
    }
    let parts: Vec<_> = tiles
        .into_iter()
        .enumerate()
        .filter(|(_, t)| !t.is_empty())
        .map(|(i, t)| {
            let r = RenderMesh::from_corners(t);
            let influences = skin.as_ref().map(|(_, weights)| r.gather(weights));
            (i, r.gather(positions), r.gather(&normals), influences, r)
        })
        .collect();
    // Bound the dense arrays before allocating them, including seam splits.
    let vertices: usize = parts.iter().map(|(_, p, ..)| p.len()).sum();
    if targets.len() * vertices * size_of::<Vec3>() > 64 * 1024 * 1024 {
        return Err(invalid("blendshapes exceed 64 MiB, select fewer channels"));
    }
    let mut meshes: Vec<_> = parts
        .iter()
        .map(|(i, p, n, influences, r)| ExportMesh {
            skin: influences.as_deref(),
            name: names[*i],
            positions: p,
            normals: n,
            indices: &r.indices,
            uvs: Some(&r.uvs),
            base_color: tile_color(*i),
            alpha_cutoff: (tile_color(*i)[3] == 0.).then_some(0.5),
            ..Default::default()
        })
        .collect();
    for &(channel, weight) in targets {
        let mut deltas = vec![Vec3::ZERO; positions.len()];
        for &(i, delta) in &channel.offsets {
            deltas[i as usize] = delta;
        }
        for (mesh, (.., r)) in meshes.iter_mut().zip(&parts) {
            mesh.morphs.push(ExportMorph {
                name: &channel.name,
                weight,
                deltas: r.gather(&deltas),
            });
        }
    }
    let mut bytes = Vec::new();
    write_glb_scene(&meshes, skin.as_ref().map(|(s, _)| s), &[], &mut bytes)?;
    if bytes.len() > 96 * 1024 * 1024 {
        return Err(invalid("GLB exceeds 96 MiB, select fewer channels"));
    }
    crate::oxb::write_new_atomic(path, &bytes)
}
