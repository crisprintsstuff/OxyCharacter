//! The optional workspace owns the live archive. Projects and history own
//! only the committed surface and recipe, including while editing is off.
use crate::{
    document::PathDialog,
    editor::Editor,
    ui::{self, RightMode, UiState},
};
use egui::Ui;
use oxy_io::gnm::{Recipe, Shape};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::JoinHandle,
};

#[derive(Debug, PartialEq)]
pub struct Snapshot {
    pub recipe: Recipe,
    pub positions: Vec<oxy_io::glam::Vec3>,
}

struct Load {
    stop: Arc<AtomicBool>,
    worker: JoinHandle<oxy_io::Result<Shape>>,
    relink: bool,
}

#[derive(Default)]
pub struct Workspace {
    pub snapshot: Option<Arc<Snapshot>>,
    pub shape: Option<Shape>,
    load: Option<Load>,
    expression: bool,
    query: String,
    edited: bool,
}

impl Workspace {
    pub fn cancel(&mut self) {
        if let Some(load) = self.load.take() {
            load.stop.store(true, Ordering::Relaxed);
        }
    }
    pub fn loading(&self) -> bool {
        self.load.is_some()
    }
    pub fn active(&self) -> bool {
        self.snapshot.is_some()
    }
}

const PREF: &str = "gnm-workspace.json";

pub fn enabled(dir: &Path) -> bool {
    std::fs::read(dir.join(PREF))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or(false)
}

impl Editor {
    pub fn toggle_gnm(&mut self, state: &mut UiState) {
        let on = !self.session().gnm_enabled;
        if let Err(e) = oxy_io::oxb::write_atomic(
            &self.session().user_dir.join(PREF),
            on.to_string().as_bytes(),
        ) {
            self.status = format!("Could not save workspace setting: {e}");
            return;
        }
        let session = self.session.as_mut().expect("session");
        session.gnm_enabled = on;
        if on {
            state.right_mode = RightMode::Gnm;
            state.inspector_collapsed = false;
        } else {
            self.gnm.shape = None;
            self.gnm.cancel();
            if state.right_mode == RightMode::Gnm {
                state.right_mode = if self.gnm.active() {
                    RightMode::Export
                } else if session.has_embedded_base() {
                    RightMode::Pose
                } else {
                    RightMode::Morph
                };
            }
        }
    }

    pub fn load_gnm(&mut self, path: PathBuf, relink: bool) {
        if !self.session().gnm_enabled || self.gnm.loading() || (relink && !self.gnm.active()) {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        match std::thread::Builder::new()
            .name("gnm-load".into())
            .spawn(move || Shape::read_until_cancelled(&path, || cancel.load(Ordering::Relaxed)))
        {
            Ok(worker) => {
                self.gnm.load = Some(Load {
                    worker,
                    relink,
                    stop,
                })
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    pub fn poll_gnm(&mut self) {
        if !self
            .gnm
            .load
            .as_ref()
            .is_some_and(|l| l.worker.is_finished())
        {
            return;
        }
        let Some(load) = self.gnm.load.take() else {
            return;
        };
        let result = load
            .worker
            .join()
            .map_err(|_| "Model loader stopped".to_owned())
            .and_then(|r| r.map_err(|e| e.to_string()))
            .and_then(|model| {
                if load.relink {
                    self.relink_gnm(model)
                } else {
                    self.activate_gnm(model)
                }
            });
        if let Err(e) = result {
            self.status = format!("Could not open GNM: {e}");
        }
    }

    fn relink_gnm(&mut self, model: Shape) -> Result<(), String> {
        let snapshot = self.gnm.snapshot.as_ref().ok_or("No GNM project")?;
        let positions = model.placed(&snapshot.recipe).map_err(|e| e.to_string())?;
        let reference = model.template();
        if reference.mesh.base.indices != self.asset.mesh.base.indices
            || reference.render != self.asset.render
            || positions.len() != snapshot.positions.len()
            || positions
                .iter()
                .zip(&snapshot.positions)
                .any(|(p, q)| p.distance(*q) > 1e-5)
        {
            return Err("The saved surface differs from this model".into());
        }
        self.gnm.shape = Some(model);
        self.status = "GNM controls restored".into();
        Ok(())
    }

    pub(crate) fn edit_gnm(&mut self, recipe: Recipe) {
        let Some(shape) = &self.gnm.shape else { return };
        match shape.placed(&recipe) {
            Ok(positions) => {
                self.asset.mesh.base.positions.clone_from(&positions);
                self.gnm.snapshot = Some(Arc::new(Snapshot { recipe, positions }));
                self.dirty = true;
            }
            Err(e) => self.status = e.to_string(),
        }
    }
}

pub fn tools(ui: &mut Ui, ed: &mut Editor) {
    if ui.button("Choose model…").clicked() {
        ui::request_dialog(ed, PathDialog::Gnm);
    }
    if ed.gnm.active() && ui.button("Export static GLB…").clicked() {
        ui::request_dialog(ed, PathDialog::Export);
    }
}

pub fn summary(ui: &mut Ui, ed: &mut Editor) {
    let Some(frame) = &ed.gnm.snapshot else {
        ui.label("Start a new character from a local GNM Shape 4.0 archive.");
        ui.weak("Head, OpenXR Head or Body (preview) • .npz");
        ui.add_space(8.);
        tools(ui, ed);
        return;
    };
    ui.strong(&ed.asset.meta.name);
    ui.label(format!(
        "{} vertices  ·  {} triangles",
        frame.positions.len(),
        ed.asset.mesh.base.indices.len() / 3
    ));
    ui.weak("Static mesh • No skeleton or textures");
    if ed.gnm.shape.is_none() {
        if ed.session().gnm_enabled {
            ui.label("Choose the original model to restore the saved controls.");
            if ui.button("Relink model…").clicked() {
                ui::request_dialog(ed, PathDialog::Relink);
            }
        } else {
            ui.label("To edit, enable GNM workspace in the Window menu.");
        }
        return;
    }
    ui.add_space(8.);
    ui.horizontal(|ui| {
        ui.selectable_value(&mut ed.gnm.expression, false, "Identity");
        ui.selectable_value(&mut ed.gnm.expression, true, "Expression");
    });
    ui.add(egui::TextEdit::singleline(&mut ed.gnm.query).hint_text("Search controls"));
    ui.checkbox(&mut ed.gnm.edited, "Edited only");
    if ui.button("Reset all").clicked() {
        if let Some(shape) = &ed.gnm.shape {
            ed.edit_gnm(shape.neutral());
        }
    }
}

pub fn controls(ui: &mut Ui, ed: &mut Editor) {
    let g = &ed.gnm;
    let (Some(shape), Some(frame)) = (&g.shape, &g.snapshot) else {
        ui.weak("No linked model");
        return;
    };
    let (id, expr) = shape.channels().split_at(shape.identity_count());
    let mut recipe = frame.recipe.clone();
    let (channels, values) = if g.expression {
        (expr, &mut recipe.expression)
    } else {
        (id, &mut recipe.identity)
    };
    let search = g.query.to_lowercase().replace(' ', "_");
    for c in channels {
        if !c.name.to_lowercase().contains(&search) || (g.edited && !values.contains_key(&c.name)) {
            continue;
        }
        let mut value = values.get(&c.name).copied().unwrap_or_default();
        ui.push_id(&c.name, |ui| {
            ui.label(c.name.replace('_', " "));
            ui.horizontal(|ui| {
                let changed = ui
                    .add(egui::Slider::new(&mut value, c.range.clone()).smart_aim(false))
                    .changed();
                if ui.small_button("Reset").clicked() || (changed && value == 0.) {
                    values.remove(&c.name);
                } else if changed {
                    values.insert(c.name.clone(), value);
                }
            });
        });
    }
    if recipe != frame.recipe {
        ed.edit_gnm(recipe);
    }
}
pub fn export_summary(ui: &mut Ui, ed: &Editor) {
    ui.strong(&ed.asset.meta.name);
    ui.label("Static mesh with separate UV regions. No rig, textures or blendshapes.");
    if !ed.session().gnm_enabled {
        ui.label("To edit, enable GNM workspace in the Window menu.");
    }
}
pub fn export_button(ui: &mut Ui, ed: &mut Editor) {
    if ui.button("Export static GLB…").clicked() {
        ui::request_dialog(ed, PathDialog::Export);
    }
}
