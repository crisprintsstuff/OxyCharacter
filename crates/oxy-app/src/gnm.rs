//! The optional workspace owns the live archive. Projects and history own
//! only the committed surface and recipe, including while editing is off.
mod library;

use crate::{
    document::PathDialog,
    editor::Editor,
    ui::{self, RightMode, UiState},
};
use egui::Ui;
use oxy_io::gnm::{BodyPose, ExportOptions, Recipe, Shape, MAX_BLENDSHAPES};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::JoinHandle,
};

#[derive(Debug)]
pub struct Snapshot {
    pub recipe: Recipe,
    pub pose: BodyPose,
    pub positions: Vec<oxy_io::glam::Vec3>,
}

impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        // The saved state, history and live document usually share the same
        // immutable snapshot. Avoid scanning the entire body on idle frames.
        std::ptr::eq(self, other)
            || (self.recipe == other.recipe
                && self.pose == other.pose
                && self.positions == other.positions)
    }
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
    pub export: ExportOptions,
    export_query: String,
    expression: bool,
    query: String,
    edited: bool,
    group: Option<&'static str>,
    page: usize,
    preset: String,
    pub clay: bool,
    pub posing: bool,
    pub joint: usize,
    pub joints: Vec<oxy_io::glam::Vec3>,
}

impl Workspace {
    /// The overlay is reconstructed on undo, never serialized.
    pub fn restore_joints(&mut self) {
        self.joints.clear();
        if let (Some(shape), Some(snap)) = (&self.shape, &self.snapshot) {
            if !shape.bones().is_empty() {
                if let Ok(frame) = shape.posed(&snap.recipe, &snap.pose) {
                    self.joints = frame.joints;
                }
            }
        }
    }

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
            self.gnm.export = ExportOptions::default();
            self.gnm.export_query.clear();
            self.gnm.joints.clear();
            self.gnm.posing = false;
            if self.gnm.active() {
                self.show_skeleton = false;
            }
            if self.gnm.clay {
                self.gnm.clay = false;
                self.highlight_dirty = true;
            }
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
        let frame = model
            .posed(&snapshot.recipe, &snapshot.pose)
            .map_err(|e| e.to_string())?;
        let positions = frame.positions;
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
        self.gnm.joints = frame.joints;
        self.gnm.shape = Some(model);
        self.status = "GNM controls restored".into();
        Ok(())
    }

    pub(crate) fn edit_gnm(&mut self, recipe: Recipe) {
        let Some(snap) = self.gnm.snapshot.as_ref() else {
            return;
        };
        if let Err(e) = self.apply_gnm(recipe, snap.pose.clone()) {
            self.status = e;
        }
    }

    pub(crate) fn pose_gnm(&mut self, pose: BodyPose) -> Result<(), String> {
        let snap = self.gnm.snapshot.as_ref().ok_or("No GNM character")?;
        self.apply_gnm(snap.recipe.clone(), pose)
    }

    fn apply_gnm(&mut self, recipe: Recipe, mut pose: BodyPose) -> Result<(), String> {
        let shape = self
            .gnm
            .shape
            .as_ref()
            .ok_or("Relink a GNM Body model first")?;
        if self
            .gnm
            .snapshot
            .as_ref()
            .is_some_and(|s| s.recipe == recipe && s.pose == pose)
        {
            return Ok(());
        }
        let frame = shape.posed(&recipe, &pose).map_err(|e| e.to_string())?;
        // Validate even zero-valued assignments before omitting rest joints.
        pose.retain(|_, angles| *angles != [0.; 3]);
        self.asset.mesh.base.positions.clone_from(&frame.positions);
        self.gnm.joints = frame.joints;
        self.gnm.snapshot = Some(Arc::new(Snapshot {
            recipe,
            pose,
            positions: frame.positions,
        }));
        self.dirty = true;
        Ok(())
    }
}

// Group only explicit labels. Numbered components have no anatomical meaning.
fn group(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    if name.starts_with("skel_") {
        "Skeleton"
    } else if name.starts_with("upper_face") {
        "Upper face"
    } else if name.starts_with("lower_face") {
        "Lower face"
    } else if name.starts_with("face") {
        "Face"
    } else if name.starts_with("body") {
        "Body"
    } else if name.starts_with("eye") || name.starts_with("brow") {
        "Eyes and brows"
    } else if name.starts_with("jaw") || name.starts_with("mouth") || name.starts_with("lip") {
        "Mouth and jaw"
    } else if name.starts_with("tongue") {
        "Tongue"
    } else {
        "Other"
    }
}

impl Editor {
    /// Vary a small random subset of identity controls. The expression and
    /// controls outside the selected group stay exactly as they were.
    pub(crate) fn vary_gnm_identity(&mut self) {
        let (Some(shape), Some(frame)) = (&self.gnm.shape, &self.gnm.snapshot) else {
            return;
        };
        if self.gnm.expression {
            return;
        }
        let mut recipe = frame.recipe.clone();
        let mut candidates: Vec<_> = shape.channels()[..shape.identity_count()]
            .iter()
            .filter(|c| self.gnm.group.is_none_or(|g| g == group(&c.name)))
            .map(|c| (c.name.clone(), *c.range.end()))
            .collect();
        for _ in 0..candidates.len().min(8) {
            let i = (self.next_f32() * candidates.len() as f32) as usize;
            let (name, limit) = candidates.swap_remove(i);
            let value = (self.next_f32() - 0.5) * limit * 0.4;
            if value == 0. {
                recipe.identity.remove(&name);
            } else {
                recipe.identity.insert(name, value);
            }
        }
        self.edit_gnm(recipe);
    }
}

pub fn tools(ui: &mut Ui, ed: &mut Editor) {
    if ui.button("Choose model…").clicked() {
        ui::request_dialog(ed, PathDialog::Gnm);
    }
    if ed.gnm.active() {
        export_button(ui, ed);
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
    let rotated = frame.pose.len();
    ui.strong(&ed.asset.meta.name);
    ui.label(format!(
        "{} vertices  ·  {} triangles",
        frame.positions.len(),
        ed.asset.mesh.base.indices.len() / 3
    ));
    if ui.checkbox(&mut ed.gnm.clay, "Clay preview").changed() {
        ed.highlight_dirty = true;
    }
    let g = &mut ed.gnm;
    let Some(shape) = g.shape.as_ref() else {
        if ed.session().gnm_enabled {
            ui.label("Choose the original model to restore the saved controls.");
            if ui.button("Relink model…").clicked() {
                ui::request_dialog(ed, PathDialog::Relink);
            }
        } else {
            ui.label("To edit, enable GNM workspace in the Window menu.");
        }
        return;
    };
    let (id, expr) = shape.channels().split_at(shape.identity_count());
    let was_expression = g.expression;
    ui.horizontal_wrapped(|ui| {
        if ui
            .selectable_label(!g.posing && !g.expression, "Identity")
            .clicked()
        {
            g.posing = false;
            g.expression = false;
        }
        if ui
            .selectable_label(!g.posing && g.expression, "Expression")
            .clicked()
        {
            g.posing = false;
            g.expression = true;
        }
        if !shape.bones().is_empty() && ui.selectable_label(g.posing, "Pose").clicked() {
            g.posing = true;
        }
    });
    if g.posing {
        ui.checkbox(&mut ed.show_skeleton, "Show skeleton");
        ui.weak("64 control joints · No twist helpers");
        ui.label(format!("{rotated} rotated joints"));
        if ui.button("Reset pose").clicked() {
            if let Err(e) = ed.pose_gnm(BodyPose::new()) {
                ed.status = e;
            }
        }
        return;
    }
    if g.expression != was_expression {
        g.group = None;
        g.query.clear();
        g.page = 0;
    }
    let mut groups = std::collections::BTreeSet::new();
    for c in if g.expression { expr } else { id } {
        groups.insert(group(&c.name));
    }
    let old = (g.group, g.edited);
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("gnm-group")
            .selected_text(g.group.unwrap_or("All groups"))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut g.group, None, "All groups");
                for label in groups {
                    ui.selectable_value(&mut g.group, Some(label), label);
                }
            });
        ui.checkbox(&mut g.edited, "Edited only");
    });
    let search = egui::TextEdit::singleline(&mut g.query).hint_text("Search controls");
    if ui.add(search).changed() || old != (g.group, g.edited) {
        g.page = 0;
    }
    ui.horizontal_wrapped(|ui| {
        library::menu(ui, ed);
        if !ed.gnm.expression
            && ui
                .button("Vary identity")
                .on_hover_text("Vary up to eight controls in the selected group")
                .clicked()
        {
            ed.vary_gnm_identity();
        }
        if ui.button("Reset shape").clicked() {
            if let Some(shape) = &ed.gnm.shape {
                ed.edit_gnm(shape.neutral());
            }
        }
    });
}

fn pose_controls(ui: &mut Ui, ed: &mut Editor) {
    let g = &mut ed.gnm;
    let (Some(shape), Some(frame)) = (&g.shape, &g.snapshot) else {
        return;
    };
    let bones = shape.bones();
    let Some(selected) = bones.get(g.joint) else {
        return;
    };
    egui::ComboBox::from_id_salt("gnm-joint")
        .width(ui.available_width() - 10.)
        .selected_text(selected.name.replace('_', " "))
        .show_ui(ui, |ui| {
            for (i, bone) in bones.iter().enumerate() {
                let mark = if frame.pose.contains_key(&bone.name) {
                    " *"
                } else {
                    ""
                };
                ui.selectable_value(
                    &mut g.joint,
                    i,
                    format!("{}{mark}", bone.name.replace('_', " ")),
                );
            }
        });
    let name = &bones[g.joint].name;
    ui.weak("Local rotation in degrees");
    let old = frame.pose.get(name).copied().unwrap_or_default();
    let mut angles = old;
    ui.push_id(name, |ui| {
        for (axis, value) in ["X", "Y", "Z"].into_iter().zip(&mut angles) {
            ui.add(
                egui::Slider::new(value, -180.0..=180.0)
                    .text(axis)
                    .suffix("°"),
            );
        }
    });
    if ui.button("Reset joint").clicked() {
        angles = [0.; 3];
    }
    if old != angles {
        let mut pose = frame.pose.clone();
        if angles == [0.; 3] {
            pose.remove(name);
        } else {
            pose.insert(name.clone(), angles);
        }
        if let Err(e) = ed.pose_gnm(pose) {
            ed.status = e;
        }
    }
}

pub fn controls(ui: &mut Ui, ed: &mut Editor) {
    if ed.gnm.posing {
        pose_controls(ui, ed);
        return;
    }
    const PAGE: usize = 24;
    let g = &mut ed.gnm;
    let (Some(shape), Some(frame)) = (&g.shape, &g.snapshot) else {
        ui.weak("No linked model");
        return;
    };
    let (id, expr) = shape.channels().split_at(shape.identity_count());
    let (channels, values) = if g.expression {
        (expr, &frame.recipe.expression)
    } else {
        (id, &frame.recipe.identity)
    };
    let search = g.query.to_lowercase().replace(' ', "_");
    let matches: Vec<_> = channels
        .iter()
        .filter(|c| g.group.is_none_or(|label| group(&c.name) == label))
        .filter(|c| search.is_empty() || c.name.to_lowercase().contains(&search))
        .filter(|c| !g.edited || values.contains_key(&c.name))
        .collect();
    if matches.is_empty() {
        g.page = 0;
        ui.weak("No matching controls");
        return;
    }
    let last = (matches.len() - 1) / PAGE;
    g.page = g.page.min(last);
    if last > 0 {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(g.page > 0, egui::Button::new("Back"))
                .clicked()
            {
                g.page -= 1;
            }
            ui.label(format!("{} / {}", g.page + 1, last + 1));
            if ui
                .add_enabled(g.page < last, egui::Button::new("Next"))
                .clicked()
            {
                g.page += 1;
            }
        });
    }
    let mut change = None;
    for c in matches.into_iter().skip(g.page * PAGE).take(PAGE) {
        let mut value = values.get(&c.name).copied().unwrap_or_default();
        ui.push_id((g.expression, &c.name), |ui| {
            ui.label(c.name.replace('_', " "));
            ui.horizontal(|ui| {
                let changed = ui
                    .add(egui::Slider::new(&mut value, c.range.clone()).smart_aim(false))
                    .changed();
                if ui.small_button("Reset").clicked() {
                    change = Some((c.name.clone(), 0.));
                } else if changed {
                    change = Some((c.name.clone(), value));
                }
            });
        });
    }
    if let Some((name, value)) = change {
        let mut recipe = frame.recipe.clone();
        let values = if g.expression {
            &mut recipe.expression
        } else {
            &mut recipe.identity
        };
        if value == 0. {
            values.remove(&name);
        } else {
            values.insert(name, value);
        }
        ed.edit_gnm(recipe);
    }
}

impl Editor {
    pub fn export_gnm(&self, path: &Path) -> oxy_io::Result<()> {
        let g = &self.gnm;
        if !g.export.editable() {
            return oxy_io::gnm::export(&self.asset, path);
        }
        let (Some(shape), Some(frame)) = (&g.shape, &g.snapshot) else {
            return Err(oxy_io::IoError::Invalid(
                "Relink the GNM model first".into(),
            ));
        };
        shape.export_editable(&frame.recipe, &frame.pose, &g.export, path)
    }
}

pub fn export_summary(ui: &mut Ui, ed: &mut Editor) {
    ui.strong(&ed.asset.meta.name);
    let enabled = ed.session().gnm_enabled;
    let g = &mut ed.gnm;
    if let Some(shape) = &g.shape {
        if !shape.bones().is_empty() {
            ui.checkbox(&mut g.export.rigged, "Include Body rig (64 joints)");
        }
        if g.export.rigged {
            ui.label("Opens in the current pose. Skin uses up to four weights per vertex.");
        } else if !g.export.blendshapes.is_empty() {
            ui.label("Editable expressions without a skeleton.");
        }
        if g.export.editable() {
            ui.weak("Identity and unselected expressions stay baked in.");
        }
    } else if enabled {
        ui.label("Relink the model in GNM for editable export.");
    } else {
        ui.label("For editable export, enable GNM workspace in Window and relink the model.");
    }
    if !g.export.editable() {
        ui.label("Static mesh with the current shape and pose baked in.");
    }
    ui.add_space(6.);
    export_button(ui, ed);
}

pub fn export_button(ui: &mut Ui, ed: &mut Editor) {
    let g = &ed.gnm;
    let label = if g.export.editable() {
        "Export editable GLB…"
    } else {
        "Export static GLB…"
    };
    let needs_rig = !g.export.rigged
        && !g.export.blendshapes.is_empty()
        && g.snapshot.as_ref().is_some_and(|s| !s.pose.is_empty());
    if ui
        .add_enabled(!needs_rig, egui::Button::new(label))
        .clicked()
    {
        ui::request_dialog(ed, PathDialog::Export);
    }
    if needs_rig {
        ui.label("Include the Body rig in Export or reset the pose first.");
    }
}

pub fn export_filter(ui: &mut Ui, ed: &mut Editor) {
    let g = &mut ed.gnm;
    let (Some(shape), Some(frame)) = (&g.shape, &g.snapshot) else {
        ui.label("The saved surface and UVs are available offline.");
        return;
    };
    let selected = &mut g.export.blendshapes;
    ui.strong(format!(
        "Blendshapes · {} / {MAX_BLENDSHAPES}",
        selected.len()
    ));
    ui.horizontal_wrapped(|ui| {
        let edited = &frame.recipe.expression;
        if ui
            .add_enabled(
                !edited.is_empty() && edited.len() <= MAX_BLENDSHAPES,
                egui::Button::new("Select edited"),
            )
            .on_hover_text("Replace the selection with up to 68 edited expressions")
            .clicked()
        {
            *selected = edited.keys().cloned().collect();
        }
        if frame.recipe.variant == "openxr_head"
            && shape.expressions().len() <= MAX_BLENDSHAPES
            && ui.button("All OpenXR").clicked()
        {
            *selected = shape.expressions().iter().map(|c| c.name.clone()).collect();
        }
        if ui.button("Clear").clicked() {
            selected.clear();
        }
    });
    ui.add(egui::TextEdit::singleline(&mut g.export_query).hint_text("Find an expression"));
}

pub fn export_controls(ui: &mut Ui, ed: &mut Editor) {
    let g = &mut ed.gnm;
    let Some(shape) = &g.shape else {
        return;
    };
    let selected = &mut g.export.blendshapes;
    let query = g.export_query.trim().to_lowercase();
    let mut matches = shape
        .expressions()
        .iter()
        .filter(|c| query.is_empty() || c.name.to_lowercase().contains(&query))
        .peekable();
    if matches.peek().is_none() {
        ui.weak("No matching expressions");
    }
    for c in matches {
        let mut on = selected.contains(&c.name);
        if ui
            .add_enabled(
                on || selected.len() < MAX_BLENDSHAPES,
                egui::Checkbox::new(&mut on, &c.name),
            )
            .changed()
        {
            if on {
                selected.insert(c.name.clone());
            } else {
                selected.remove(&c.name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::group;

    #[test]
    fn gnm_groups_only_recognized_source_labels() {
        assert_eq!(group("skel_bone0"), "Skeleton");
        assert_eq!(group("lower_face_region_000"), "Lower face");
        assert_eq!(group("jaw_drop"), "Mouth and jaw");
        assert_eq!(group("EyeClosedLeft"), "Eyes and brows");
        assert_eq!(group("component_14"), "Other");
    }
}
