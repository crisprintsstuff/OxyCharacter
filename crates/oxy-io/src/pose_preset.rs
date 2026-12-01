//! Named body poses reusable across projects with a compatible rig.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use oxy_rig::{pose::PRESETS, Rig};
use serde::{Deserialize, Serialize};

use crate::{oxb, oxybrush::slug, IoError, Result};

const FORMAT: &str = "oxycharacter-pose";
const VERSION: u32 = 1;
const EXTENSION: &str = "oxypose";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedPose {
    format: String,
    version: u32,
    pub name: String,
    pub base: String,
    rig_layout: u32,
    pub offsets: BTreeMap<String, [f32; 3]>,
}

impl SavedPose {
    pub fn capture(
        name: &str,
        rig: &Rig,
        base: usize,
        offsets: &BTreeMap<String, [f32; 3]>,
    ) -> Result<Self> {
        let base = PRESETS
            .get(base)
            .ok_or_else(|| IoError::Invalid("Unknown starting pose".into()))?;
        let saved = Self {
            format: FORMAT.into(),
            version: VERSION,
            name: name.trim().into(),
            base: base.name.into(),
            rig_layout: rig_layout(rig),
            offsets: offsets
                .iter()
                .filter(|(bone, angles)| **angles != [0.0; 3] && rig.bone_index(bone).is_some())
                .map(|(bone, angles)| (bone.clone(), *angles))
                .collect(),
        };
        saved.validate()?;
        Ok(saved)
    }

    fn validate(&self) -> Result<()> {
        if self.format != FORMAT || self.version != VERSION {
            return Err(IoError::Invalid("Unsupported pose preset format".into()));
        }
        if self.name.trim().is_empty()
            || self.name.chars().count() > 80
            || self.name.chars().any(char::is_control)
        {
            return Err(IoError::Invalid(
                "Enter a pose name of 1–80 characters".into(),
            ));
        }
        self.base_index()?;
        if self.offsets.values().flatten().any(|v| !v.is_finite()) {
            return Err(IoError::Invalid("Pose angles must be finite".into()));
        }
        Ok(())
    }

    fn base_index(&self) -> Result<usize> {
        PRESETS
            .iter()
            .position(|pose| pose.name == self.base)
            .ok_or_else(|| IoError::Invalid(format!("Unknown starting pose: {}", self.base)))
    }

    /// Check compatibility before changing any part of the active pose.
    pub fn resolve(&self, rig: &Rig) -> Result<usize> {
        if self.rig_layout != rig_layout(rig)
            || self
                .offsets
                .keys()
                .any(|bone| rig.bone_index(bone).is_none())
        {
            return Err(IoError::Invalid(
                "This saved pose uses a different skeleton".into(),
            ));
        }
        self.base_index()
    }

    fn load(path: &Path) -> Result<Self> {
        let preset: Self = serde_json::from_slice(&fs::read(path)?)?;
        preset.validate()?;
        Ok(preset)
    }
}

// CRC-32 of the sorted bone and frame names. Include field lengths to keep
// boundaries unambiguous. Rigid shape variations preserve the same layout.
fn rig_layout(rig: &Rig) -> u32 {
    let joint = |i: usize| rig.joints[i].name.as_str();
    let mut bones: Vec<_> = rig.bones.iter().collect();
    bones.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    let mut hash = crc32fast::Hasher::new();
    let mut field = |s: &str| {
        hash.update(&(s.len() as u64).to_le_bytes());
        hash.update(s.as_bytes());
    };
    for b in bones {
        field(&b.name);
        field(b.parent.map_or("", |p| &rig.bones[p].name));
        field(joint(b.head));
        field(joint(b.tail));
        match b.roll_plane {
            Some(plane) => plane.into_iter().for_each(|i| field(joint(i))),
            None => (0..3).for_each(|_| field("")),
        }
    }
    hash.finalize()
}

#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub preset: SavedPose,
}

impl Entry {
    pub fn save_new(dir: &Path, preset: SavedPose) -> Result<Self> {
        preset.validate()?;
        // The digest distinguishes names with the same ASCII slug and keeps
        // Unicode names usable. Case-only variants share the same filename.
        let normalized = preset.name.to_lowercase();
        let digest = crc32fast::hash(normalized.as_bytes());
        let slug = slug(&normalized);
        let prefix = &slug[..slug.len().min(60)];
        let path = dir.join(format!("pose-{prefix}-{digest:08x}.{EXTENSION}"));
        let bytes = serde_json::to_vec_pretty(&preset)?;
        if let Err(error) = oxb::write_new_atomic(&path, &bytes) {
            if matches!(&error, IoError::Io(io) if io.kind() == ErrorKind::AlreadyExists) {
                return Err(IoError::Invalid(
                    "A pose with this name already exists".into(),
                ));
            }
            return Err(error);
        }
        Ok(Self { path, preset })
    }
}

/// Load presets independently so a damaged file does not hide the others.
pub fn read_library(dir: &Path) -> (Vec<Entry>, Vec<String>) {
    let mut library = Vec::new();
    let mut warnings = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return (library, warnings),
        Err(e) => return (library, vec![format!("{}: {e}", dir.display())]),
    };
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(e) => {
                warnings.push(e.to_string());
                continue;
            }
        };
        if path
            .extension()
            .is_some_and(|extension| extension == EXTENSION)
        {
            match SavedPose::load(&path) {
                Ok(preset) => library.push(Entry { path, preset }),
                Err(e) => warnings.push(format!("{}: {e}", path.display())),
            }
        }
    }
    sort_library(&mut library);
    (library, warnings)
}

pub fn sort_library(library: &mut [Entry]) {
    library.sort_by_cached_key(|entry| entry.preset.name.to_lowercase());
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxy_rig::{Bone, Joint};

    fn rig() -> Rig {
        Rig {
            joints: ["head", "tail"]
                .map(|name| Joint {
                    name: name.into(),
                    anchor: vec![(0, 1.0)],
                })
                .to_vec(),
            bones: vec![Bone {
                name: "arm".into(),
                parent: None,
                head: 0,
                tail: 1,
                roll_plane: None,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn reads_valid_entries_when_a_file_is_damaged_and_rejects_changed_rigs() {
        let mut rig = rig();
        let directory = std::env::temp_dir().join(format!("oxy-poses-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        let offsets = BTreeMap::from([("arm".into(), [0.0, 30.0, 0.0])]);
        let pose = SavedPose::capture(" Élévation ", &rig, 3, &offsets).unwrap();
        let entry = Entry::save_new(&directory, pose.clone()).unwrap();
        fs::write(directory.join("damaged.oxypose"), "not json").unwrap();
        let (library, warnings) = read_library(&directory);
        assert_eq!(library.len(), 1);
        assert_eq!(library[0].preset, pose);
        assert_eq!(warnings.len(), 1);
        assert_eq!(library[0].preset.resolve(&rig).unwrap(), 3);

        rig.bones[0].tail = 0;
        assert!(library[0].preset.resolve(&rig).is_err());
        assert!(SavedPose::capture("", &rig, 0, &BTreeMap::new()).is_err());
        assert!(SavedPose::capture("Invalid", &rig, usize::MAX, &BTreeMap::new()).is_err());
        let mut newer = pose;
        newer.version += 1;
        fs::write(entry.path, serde_json::to_vec(&newer).unwrap()).unwrap();
        let (library, warnings) = read_library(&directory);
        assert!(library.is_empty());
        assert_eq!(warnings.len(), 2);
        fs::remove_dir_all(directory).unwrap();
    }
}
