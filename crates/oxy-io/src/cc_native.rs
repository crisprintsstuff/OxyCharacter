//! Header inspection and read-only extraction of an observed embedded sculpt layout.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use glam::Vec3;
use oxy_mesh::{Mesh, MorphableMesh};
use serde::Serialize;

use crate::{bundle, oxb, AssetMeta, CharacterAsset, IoError, Result};

const SIGNATURE: &[u8] = b"_RLZeus";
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

/// Extract one static embedded sculpt from a version-3 avatar.
pub fn read_embedded_sculpt(path: &Path) -> Result<CharacterAsset> {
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

    let surface = find_sculpt(&data)?;
    let base = surface.to_mesh()?;
    Ok(CharacterAsset {
        meta: AssetMeta {
            name: "Embedded sculpt".into(),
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
    })
}

/// Publish a complete mesh-only bundle at an unused path.
pub fn extract_sculpt_bundle(src: &Path, out: &Path) -> Result<(usize, usize)> {
    let asset = read_embedded_sculpt(src)?;
    let mesh = &asset.mesh.base;
    let mut bytes = Vec::new();
    bundle::write(&asset, &mut bytes)?;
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
    fn at(data: &'a [u8], normal_tag: usize) -> Option<Self> {
        let count = (word(data, normal_tag + 4)? as usize).checked_sub(1)?;
        if !(3..=MAX_VERTICES).contains(&count) {
            return None;
        }
        let xyz_bytes = count * 12;
        let point_start = normal_tag.checked_sub(xyz_bytes)?;
        let normal_start = normal_tag + 12;
        let normal_end = normal_start + xyz_bytes;
        let maps_start = normal_end + 20;
        let render_vertices = word(data, maps_start)? as usize;
        if !(count..=MAX_VERTICES).contains(&render_vertices)
            || word(data, point_start.checked_sub(4)?)? as usize != count
            || data.get(normal_end..maps_start)? != [0; 20]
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

    fn to_mesh(&self) -> Result<Mesh> {
        // This cache uses local Y-up centimetres. The bundle uses metres.
        Mesh::new(
            vectors(self.positions).map(|p| p * 0.01).collect(),
            words(self.triangles).collect(),
        )
        .map_err(|error| IoError::Invalid(error.to_string()))
    }
}

fn find_sculpt(data: &[u8]) -> Result<Surface<'_>> {
    if !data.starts_with(SIGNATURE) || word(data, SIGNATURE.len()) != Some(3) {
        return Err(IoError::Invalid("Unsupported avatar container".into()));
    }
    let material_label: Vec<u8> = (SCULPT_MATERIAL.len() as u32)
        .to_le_bytes()
        .into_iter()
        .chain(SCULPT_MATERIAL.encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    let offset = data
        .windows(material_label.len())
        .position(|window| window == material_label)
        .ok_or_else(|| IoError::Invalid("No supported embedded sculpt label found".into()))?;
    let payload = &data[offset + material_label.len()..];
    let mut candidates = payload
        .windows(12)
        .enumerate()
        .filter(|(_, marker)| marker[..4] == [0; 4] && marker[8..] == 1u32.to_le_bytes())
        .filter_map(|(tag, _)| Surface::at(payload, tag))
        .filter(Surface::is_valid);
    let surface = candidates
        .next()
        .ok_or_else(|| IoError::Invalid("No supported embedded sculpt buffers found".into()))?;
    if candidates.next().is_some() {
        return Err(IoError::Invalid(
            "Multiple matching sculpt buffers found".into(),
        ));
    }
    Ok(surface)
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
        let mesh = find_sculpt(&data).unwrap().to_mesh().unwrap();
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
