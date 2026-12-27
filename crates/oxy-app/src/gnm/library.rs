//! Local coefficient presets. No source paths, geometry or model arrays.
use crate::editor::Editor;
use oxy_io::gnm::Recipe;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

fn preset_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty()
        || name.len() > 48
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || " -_".contains(c))
    {
        return Err("Use letters, numbers, spaces, - or _ (up to 48 bytes)".into());
    }
    Ok(dir.join(format!("preset-{name}.json")))
}

fn preset_names(dir: &Path) -> Result<Vec<String>, String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let file = entry.file_name();
        let Some(name) = file
            .to_str()
            .and_then(|s| s.strip_prefix("preset-"))
            .and_then(|s| s.strip_suffix(".json"))
        else {
            continue;
        };
        if preset_path(dir, name).is_ok_and(|path| path == entry.path())
            && entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

impl Editor {
    fn preset_folder(&self) -> PathBuf {
        self.session().user_dir.join("gnm-presets")
    }

    pub(crate) fn save_gnm_preset(&self, name: &str) -> Result<(), String> {
        let frame = self.gnm.snapshot.as_ref().ok_or("No GNM character")?;
        if self.gnm.shape.is_none() {
            return Err("Relink a GNM model first".into());
        }
        let dir = self.preset_folder();
        let path = preset_path(&dir, name)?;
        let bytes = serde_json::to_vec_pretty(&frame.recipe).map_err(|e| e.to_string())?;
        oxy_io::oxb::write_new_atomic(&path, &bytes).map_err(|e| e.to_string())
    }

    pub(crate) fn load_gnm_preset(&mut self, name: &str) -> Result<(), String> {
        let shape = self.gnm.shape.as_ref().ok_or("Relink a GNM model first")?;
        let path = preset_path(&self.preset_folder(), name)?;
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        const LIMIT: u64 = 256 * 1024;
        if !meta.is_file() || meta.len() > LIMIT {
            return Err("Expected a small GNM preset file".into());
        }
        let mut data = Vec::new();
        fs::File::open(path)
            .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut data))
            .map_err(|e| e.to_string())?;
        if data.len() as u64 > LIMIT {
            return Err("GNM preset is too large".into());
        }
        let recipe: Recipe = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        shape.weights(&recipe).map_err(|e| e.to_string())?;
        self.edit_gnm(recipe);
        Ok(())
    }
}

pub(super) fn menu(ui: &mut egui::Ui, ed: &mut Editor) {
    egui::containers::menu::MenuButton::new("Presets").ui(ui, |ui| {
        ui.add(egui::TextEdit::singleline(&mut ed.gnm.preset).hint_text("New preset name"));
        if ui.button("Save as new preset").clicked() {
            match ed.save_gnm_preset(&ed.gnm.preset) {
                Ok(()) => {
                    ed.status = format!("Saved preset {}", ed.gnm.preset.trim());
                    ed.gnm.preset.clear();
                    ui.close();
                }
                Err(e) => ed.status = e,
            }
        }
        ui.separator();
        match preset_names(&ed.preset_folder()) {
            Err(e) => {
                ui.label(e);
            }
            Ok(names) if names.is_empty() => {
                ui.weak("No saved presets");
            }
            Ok(names) => {
                egui::ScrollArea::vertical()
                    .max_height(210.)
                    .show(ui, |ui| {
                        for name in names {
                            if ui.button(&name).clicked() {
                                ed.status = match ed.load_gnm_preset(&name) {
                                    Ok(()) => format!("Applied preset {name}"),
                                    Err(e) => e,
                                };
                                ui.close();
                            }
                        }
                    });
            }
        }
    });
}
