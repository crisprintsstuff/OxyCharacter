//! Header inspection and read-only extraction of observed version-3 avatar mesh layouts.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use glam::Vec3;
use oxy_mesh::{Mesh, MorphableMesh};
use serde::Serialize;

use crate::{bundle, oxb, AssetMeta, CharacterAsset, IoError, Result};

mod rig;

const SIGNATURE: &[u8] = b"_RLZeus";
const BODY_NODE: &str = "CC_Base_Body";
/// Bytes between the end of the node name and its render index count.
const BODY_RENDER_PREFIX: usize = 179;
const SCULPT_MATERIAL: &str = "GoZMesh_Import_Material";
const MAX_INPUT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_VERTICES: usize = 2_000_000;
const MAX_TRIANGLES: usize = 4_000_000;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct HeaderProbe {
    pub extension: &'static str,
    pub size_bytes: u64,
    pub header_hex: String,
    /// Identifies only a standard container signature at the start of the file.
    pub outer_signature: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_version: Option<u32>,
}

pub fn inspect(path: &Path) -> Result<HeaderProbe> {
    let extension = path.extension().and_then(|ext| ext.to_str());
    let extension = match extension.map(str::to_ascii_lowercase).as_deref() {
        Some("ccavatar") => "ccAvatar",
        Some("ccproject") => "ccProject",
        _ => {
            return Err(IoError::Invalid(
                "Expected a .ccAvatar or .ccProject file".into(),
            ))
        }
    };
    let metadata = path.metadata()?;
    if !metadata.is_file() {
        return Err(IoError::Invalid("Expected a regular file".into()));
    }
    let mut header = Vec::new();
    File::open(path)?.take(64).read_to_end(&mut header)?;
    let container_version = header
        .starts_with(SIGNATURE)
        .then(|| word(&header, SIGNATURE.len()))
        .flatten();
    let outer_signature = match header.as_slice() {
        [] => "empty",
        [b'P', b'K', 3, 4, ..] | [b'P', b'K', 5, 6, ..] => "zip",
        [0x1f, 0x8b, 8, ..] => "gzip",
        [0x28, 0xb5, 0x2f, 0xfd, ..] => "zstd",
        bytes if bytes.starts_with(SIGNATURE) => "rlzeus",
        _ => "unknown",
    };
    let mut header_hex = String::with_capacity(header.len() * 2);
    for byte in header {
        write!(&mut header_hex, "{byte:02x}").expect("writing to String cannot fail");
    }
    Ok(HeaderProbe {
        extension,
        size_bytes: metadata.len(),
        header_hex,
        outer_signature,
        container_version,
    })
}

fn read_avatar(path: &Path) -> Result<Vec<u8>> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ccavatar"))
    {
        return Err(IoError::Invalid("Expected a .ccAvatar file".into()));
    }
    let metadata = path.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_INPUT_BYTES {
        return Err(IoError::Invalid(
            "Expected a regular avatar file up to 512 MiB".into(),
        ));
    }
    let mut data = Vec::with_capacity(metadata.len() as usize);
    File::open(path)?
        .take(MAX_INPUT_BYTES + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > MAX_INPUT_BYTES {
        return Err(IoError::Invalid("Avatar exceeds 512 MiB".into()));
    }

    Ok(data)
}

fn mesh_asset(name: &str, base: Mesh) -> CharacterAsset {
    CharacterAsset {
        meta: AssetMeta {
            name: name.into(),
            source: "Character Creator avatar".into(),
            license: "Source file terms apply".into(),
        },
        mesh: MorphableMesh {
            base,
            targets: Vec::new(),
            aux: Vec::new(),
        },
        catalog: Default::default(),
        rig: None,
        render: None,
    }
}

/// Extract one static embedded sculpt from a version-3 avatar.
pub fn read_embedded_sculpt(path: &Path) -> Result<CharacterAsset> {
    let data = read_avatar(path)?;
    let base = find_sculpt(&data)?.to_mesh(Layout::Sculpt)?;
    Ok(mesh_asset("Embedded sculpt", base))
}

/// Publish a complete mesh-only bundle at an unused path.
pub fn extract_sculpt_bundle(src: &Path, out: &Path) -> Result<(usize, usize)> {
    save_mesh_bundle(&read_embedded_sculpt(src)?, out)
}

/// Extract the verified base body and publish it as a mesh-only bundle.
pub fn extract_body_bundle(src: &Path, out: &Path) -> Result<(usize, usize)> {
    let mesh = {
        let data = read_avatar(src)?;
        find_body(&data)?.to_mesh(Layout::Body)?
    };
    save_mesh_bundle(&mesh_asset("Character Creator body", mesh), out)
}

/// Extract a body together with its native bone hierarchy and skin weights.
pub fn read_rigged_body(path: &Path) -> Result<CharacterAsset> {
    let data = read_avatar(path)?;
    let (surface, object) = find_body_record(&data)?;
    let object = object.ok_or_else(|| IoError::Invalid("Ambiguous body object ID".into()))?;
    let mesh = surface.to_mesh(Layout::Body)?;
    let mut asset = mesh_asset("Character Creator body", mesh);
    let (rig, aux) = rig::read(&data, object, asset.mesh.base.vertex_count())?;
    asset.rig = Some(rig);
    asset.mesh.aux = aux;
    Ok(asset)
}

/// Publish a complete rigged body bundle at an unused path.
pub fn extract_rigged_body_bundle(src: &Path, out: &Path) -> Result<(usize, usize, usize)> {
    let asset = read_rigged_body(src)?;
    let bones = asset.rig.as_ref().map_or(0, |rig| rig.bones.len());
    let (vertices, triangles) = save_mesh_bundle(&asset, out)?;
    Ok((vertices, triangles, bones))
}

fn z_up(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.z, -p.y)
}

fn save_mesh_bundle(asset: &CharacterAsset, out: &Path) -> Result<(usize, usize)> {
    let mesh = &asset.mesh.base;
    let mut bytes = Vec::new();
    bundle::write(asset, &mut bytes)?;
    oxb::write_new_atomic(out, &bytes)?;
    Ok((mesh.vertex_count(), mesh.indices.len() / 3))
}

fn word(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn words(data: &[u8]) -> impl Iterator<Item = u32> + '_ {
    data.as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes)
}

fn vectors(data: &[u8]) -> impl Iterator<Item = Vec3> + '_ {
    data.as_chunks::<12>().0.iter().map(|point| {
        let [x, y, z]: &[[u8; 4]; 3] = point.as_chunks::<4>().0.try_into().unwrap();
        Vec3::new(
            f32::from_le_bytes(*x),
            f32::from_le_bytes(*y),
            f32::from_le_bytes(*z),
        )
    })
}

#[derive(Clone, Copy)]
enum Layout {
    Body,
    Sculpt,
}

impl Layout {
    fn normal_count_extra(self) -> usize {
        match self {
            Self::Body => 0,
            Self::Sculpt => 1,
        }
    }

    fn map_padding(self) -> &'static [u8] {
        match self {
            Self::Body => &[0; 8],
            Self::Sculpt => &[0; 20],
        }
    }
}

struct Surface<'a> {
    positions: &'a [u8],
    normals: &'a [u8],
    remap: [&'a [u8]; 2],
    triangles: &'a [u8],
}

impl<'a> Surface<'a> {
    /// Check the adjacent position, normal, render-index-map and triangle
    /// buffers before accepting a candidate. Layout from a user-supplied file,
    /// documented in docs/specs/cc-interop.md.
    fn at(data: &'a [u8], normal_tag: usize, layout: Layout) -> Option<Self> {
        let count =
            (word(data, normal_tag + 4)? as usize).checked_sub(layout.normal_count_extra())?;
        if !(3..=MAX_VERTICES).contains(&count) {
            return None;
        }
        let xyz_bytes = count * 12;
        let point_start = normal_tag.checked_sub(xyz_bytes)?;
        let normal_start = normal_tag + 12;
        let normal_end = normal_start + xyz_bytes;
        let padding = layout.map_padding();
        let maps_start = normal_end + padding.len();
        let render_vertices = word(data, maps_start)? as usize;
        if !(count..=MAX_VERTICES).contains(&render_vertices)
            || word(data, point_start.checked_sub(4)?)? as usize != count
            || data.get(normal_end..maps_start)? != padding
        {
            return None;
        }
        let first_map = maps_start + 8;
        let second_map = first_map + render_vertices * 4 + 4;
        let maps_end = second_map + render_vertices * 4;
        let triangle_tag = maps_end + 12;
        let triangle_count = word(data, triangle_tag)? as usize;
        if !(1..=MAX_TRIANGLES).contains(&triangle_count)
            || word(data, first_map - 4)? != 1
            || word(data, second_map - 4)? != 1
            || data.get(maps_end..triangle_tag)? != [0; 12]
            || word(data, triangle_tag + 4)? != 1
        {
            return None;
        }
        let index_start = triangle_tag + 8;
        Some(Self {
            positions: data.get(point_start..normal_tag)?,
            normals: data.get(normal_start..normal_end)?,
            remap: [
                data.get(first_map..second_map - 4)?,
                data.get(second_map..maps_end)?,
            ],
            triangles: data.get(index_start..index_start + triangle_count * 12)?,
        })
    }

    fn is_valid(&self) -> bool {
        let n = self.positions.len() / 12;
        vectors(self.positions).all(|p| p.is_finite() && p.abs().max_element() < 1e6)
            && vectors(self.normals).all(|n| (n.length_squared() - 1.0).abs() < 0.05)
            && self
                .remap
                .iter()
                .all(|buf| words(buf).all(|i| (i as usize) < n))
            && self.triangles.as_chunks::<12>().0.iter().all(|face| {
                let mut index = words(face);
                let [a, b, c] = std::array::from_fn(|_| index.next().unwrap());
                [a, b, c].iter().all(|&i| (i as usize) < n) && a != b && b != c && a != c
            })
    }

    fn has_render_indices(&self, render_indices: &[u8]) -> bool {
        let map = self.remap[0];
        render_indices.len() == self.triangles.len()
            && words(render_indices)
                .zip(words(self.triangles))
                .all(|(render, cached)| {
                    let index = render as usize;
                    index < map.len() / 4 && word(map, index * 4) == Some(cached)
                })
    }

    fn to_mesh(&self, layout: Layout) -> Result<Mesh> {
        // Both layouts use centimetres. The cached body positions are Z-up.
        let positions = vectors(self.positions)
            .map(|p| match layout {
                Layout::Body => z_up(p) * 0.01,
                Layout::Sculpt => p * 0.01,
            })
            .collect();
        Mesh::new(positions, words(self.triangles).collect())
            .map_err(|error| IoError::Invalid(error.to_string()))
    }
}

fn validate_header(data: &[u8]) -> Result<()> {
    if data.starts_with(SIGNATURE) && word(data, SIGNATURE.len()) == Some(3) {
        Ok(())
    } else {
        Err(IoError::Invalid("Unsupported avatar container".into()))
    }
}

fn label_bytes(label: &str) -> Vec<u8> {
    (label.encode_utf16().count() as u32)
        .to_le_bytes()
        .into_iter()
        .chain(label.encode_utf16().flat_map(u16::to_le_bytes))
        .collect()
}

fn surfaces(data: &[u8], layout: Layout) -> impl Iterator<Item = Surface<'_>> {
    data.windows(12)
        .enumerate()
        .filter(|(_, marker)| marker[..4] == [0; 4] && marker[8..] == 1u32.to_le_bytes())
        .filter_map(move |(tag, _)| Surface::at(data, tag, layout))
}

fn unique_surface<'a>(
    mut candidates: impl Iterator<Item = Surface<'a>>,
    name: &str,
) -> Result<Surface<'a>> {
    let surface = candidates
        .next()
        .ok_or_else(|| IoError::Invalid(format!("No supported {name} buffers found")))?;
    if candidates.next().is_some() {
        return Err(IoError::Invalid(format!(
            "Multiple matching {name} buffers found"
        )));
    }
    Ok(surface)
}

fn find_sculpt(data: &[u8]) -> Result<Surface<'_>> {
    validate_header(data)?;
    let label = label_bytes(SCULPT_MATERIAL);
    let offset = data
        .windows(label.len())
        .position(|window| window == label)
        .ok_or_else(|| IoError::Invalid("No supported embedded sculpt label found".into()))?;
    let payload = &data[offset + label.len()..];
    unique_surface(
        surfaces(payload, Layout::Sculpt).filter(Surface::is_valid),
        "embedded sculpt",
    )
}

fn find_body(data: &[u8]) -> Result<Surface<'_>> {
    Ok(find_body_record(data)?.0)
}

fn find_body_record(data: &[u8]) -> Result<(Surface<'_>, Option<u64>)> {
    validate_header(data)?;
    let label = label_bytes(BODY_NODE);
    let render_tables: Vec<_> = data
        .windows(label.len())
        .enumerate()
        .filter(|(_, bytes)| *bytes == label)
        .filter_map(|(offset, _)| {
            let tag = offset + label.len() + BODY_RENDER_PREFIX;
            let index_count = word(data, tag)? as usize;
            if data.get(tag - 1) != Some(&1)
                || !(3..=MAX_TRIANGLES * 3).contains(&index_count)
                || !index_count.is_multiple_of(3)
            {
                return None;
            }
            let indices = data.get(tag + 4..tag + 4 + 4 * index_count)?;
            let object = offset
                .checked_sub(8)
                .and_then(|start| Some(u64::from_le_bytes(data[start..offset].try_into().ok()?)));
            Some((indices, object))
        })
        .collect();
    if render_tables.is_empty() {
        return Err(IoError::Invalid(
            "No supported named body mesh found".into(),
        ));
    }
    let candidates = surfaces(data, Layout::Body)
        .filter(|surface| {
            render_tables
                .iter()
                .any(|(table, _)| surface.has_render_indices(table))
        })
        .filter(Surface::is_valid);
    let surface = unique_surface(candidates, "body mesh")?;
    let mut matches = render_tables
        .into_iter()
        .filter(|(table, _)| surface.has_render_indices(table));
    let object = matches.next().and_then(|(_, id)| id).filter(|&id| id != 0);
    let object = object.filter(|_| matches.next().is_none());
    Ok((surface, object))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_sculpt() -> Vec<u8> {
        let mut bytes = SIGNATURE.to_vec();
        bytes.extend(3u32.to_le_bytes());
        bytes.extend((SCULPT_MATERIAL.len() as u32).to_le_bytes());
        bytes.extend(SCULPT_MATERIAL.encode_utf16().flat_map(u16::to_le_bytes));
        bytes.extend(3u32.to_le_bytes());
        let points = [0.0f32, 0.0, 0.0, 100.0, 0.0, 0.0, 0.0, 100.0, 0.0];
        bytes.extend(points.into_iter().flat_map(f32::to_le_bytes));
        bytes.extend([0, 4, 1].into_iter().flat_map(u32::to_le_bytes));
        bytes.extend(
            [0.0f32, 0.0, 1.0]
                .repeat(3)
                .into_iter()
                .flat_map(f32::to_le_bytes),
        );
        bytes.extend([0u32; 5].into_iter().flat_map(u32::to_le_bytes));
        bytes.extend(
            [4, 1, 0, 0, 1, 2, 1, 0, 0, 1, 2]
                .into_iter()
                .flat_map(u32::to_le_bytes),
        );
        bytes.extend(
            [0, 0, 0, 1, 1, 0, 1, 2]
                .into_iter()
                .flat_map(u32::to_le_bytes),
        );
        bytes
    }

    #[test]
    fn extracts_a_static_mesh_and_rejects_truncated_or_invalid_records() {
        let mut data = synthetic_sculpt();
        let mesh = find_sculpt(&data).unwrap().to_mesh(Layout::Sculpt).unwrap();
        assert_eq!(mesh.positions, [Vec3::ZERO, Vec3::X, Vec3::Y]);
        assert_eq!(mesh.indices, [0, 1, 2]);
        for truncated in 0..data.len() {
            assert!(find_sculpt(&data[..truncated]).is_err());
        }
        let end = data.len();
        data[end - 4..].copy_from_slice(&3u32.to_le_bytes());
        assert!(find_sculpt(&data).is_err());
        data[SIGNATURE.len()] = 4;
        assert!(find_sculpt(&data).is_err());
    }

    fn synthetic_body() -> Vec<u8> {
        let mut bytes = SIGNATURE.to_vec();
        bytes.extend(3u32.to_le_bytes());
        bytes.extend(label_bytes(BODY_NODE));
        bytes.extend([0; BODY_RENDER_PREFIX - 1]);
        bytes.push(1);
        bytes.extend([3, 3, 1, 2].into_iter().flat_map(u32::to_le_bytes));
        bytes.extend(3u32.to_le_bytes());
        let positions = [0.0f32, -50.0, 0.0, 100.0, 0.0, 0.0, 0.0, 0.0, 100.0];
        bytes.extend(positions.into_iter().flat_map(f32::to_le_bytes));
        bytes.extend([0, 3, 1].into_iter().flat_map(u32::to_le_bytes));
        bytes.extend(
            [0.0f32, 0.0, 1.0]
                .repeat(3)
                .into_iter()
                .flat_map(f32::to_le_bytes),
        );
        bytes.extend(
            [0, 0, 4, 1, 0, 1, 2, 0, 1, 0, 1, 2, 0]
                .into_iter()
                .flat_map(u32::to_le_bytes),
        );
        bytes.extend(
            [0, 0, 0, 1, 1, 0, 1, 2]
                .into_iter()
                .flat_map(u32::to_le_bytes),
        );
        bytes
    }

    #[test]
    fn body_requires_the_named_render_table_and_converts_z_up_centimetres() {
        let mut bytes = synthetic_body();
        let mesh = find_body(&bytes).unwrap().to_mesh(Layout::Body).unwrap();
        assert_eq!(mesh.positions, [Vec3::Z * 0.5, Vec3::X, Vec3::Y]);
        assert_eq!(mesh.indices, [0, 1, 2]);
        assert!(find_sculpt(&bytes).is_err());
        assert!(find_body(&synthetic_sculpt()).is_err());
        for truncated in 0..bytes.len() {
            assert!(find_body(&bytes[..truncated]).is_err());
        }
        let render_start =
            SIGNATURE.len() + 4 + label_bytes(BODY_NODE).len() + BODY_RENDER_PREFIX + 4;
        bytes[render_start..render_start + 4].copy_from_slice(&1u32.to_le_bytes());
        assert!(
            find_body(&bytes).is_err(),
            "a different named mesh must not match"
        );
    }

    #[test]
    fn reports_only_a_bounded_header_and_recognizes_public_signatures() {
        let path =
            std::env::temp_dir().join(format!("oxy-cc-probe-{}.CCAvatar", std::process::id()));
        let bytes = [b"PK\x03\x04".as_slice(), &[0xff; 150]].concat();
        std::fs::write(&path, &bytes).unwrap();
        let info = inspect(&path).unwrap();
        assert_eq!(info.extension, "ccAvatar");
        assert_eq!(info.outer_signature, "zip");
        assert_eq!(info.size_bytes, 154);
        assert_eq!(info.header_hex.len(), 128);
        assert!(info.header_hex.starts_with("504b0304"));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);

        std::fs::write(&path, [1, 2, 3]).unwrap();
        let info = inspect(&path).unwrap();
        assert_eq!(info.outer_signature, "unknown");
        assert_eq!(info.header_hex, "010203");
        std::fs::remove_file(path).unwrap();
    }
}
