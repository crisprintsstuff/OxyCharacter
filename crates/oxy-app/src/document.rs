//! The document: what gets saved, undone and autosaved.
//!
//! A [`DocState`] snapshot holds slider values, skin, pose, sculpted morphs
//! and accessories. Large parts sit behind an `Arc` and are only rebuilt when
//! a cheap *content key* changes, so taking a snapshot every frame is cheap.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use bevy::prelude::*;
use oxy_io::oxybrush::{CustomMorph, CUSTOM_PREFIX};
use oxy_io::CharacterAsset;
use oxy_morph::Params;
use oxy_project::{AccessoryEntry, BaseRef, EmbeddedBase, History, Project, WardrobeEntry};

use crate::bridge::AccessoryItem;
use crate::editor::Editor;

#[derive(Debug, Default, PartialEq)]
pub struct Content {
    pub custom: Vec<CustomMorph>,
    pub accessories: Vec<AccessoryEntry>,
    pub wardrobe: Vec<WardrobeEntry>,
}

#[derive(Debug, Clone)]
pub struct DocState {
    gnm: Option<Arc<crate::gnm::Snapshot>>,
    pub params: Params,
    pub skin: [f32; 3],
    pub pose: usize,
    pub pose_offsets: BTreeMap<String, [f32; 3]>,
    pub export: oxy_io::export::ExportOptions,
    pub material: oxy_io::material::MaterialParams,
    pub expression: oxy_io::expression::Expression,
    key: Vec<String>,
    pub content: Arc<Content>,
}

impl PartialEq for DocState {
    fn eq(&self, o: &Self) -> bool {
        self.gnm == o.gnm
            && self.params == o.params
            && self.skin == o.skin
            && self.pose == o.pose
            && self.pose_offsets == o.pose_offsets
            && self.export == o.export
            && self.material == o.material
            && self.expression == o.expression
            && self.key == o.key
    }
}

/// What to do once unsaved changes have been dealt with.
#[derive(Debug, Clone, PartialEq)]
pub enum After {
    New,
    Open(PathBuf),
    Gnm(PathBuf),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathDialog {
    Open,
    SaveAs,
    Export,
    ImportOxb,
    Gnm,
    Relink,
}

type Avatar = (CharacterAsset, EmbeddedBase);

struct AvatarImport {
    source: PathBuf,
    worker: JoinHandle<Result<Avatar, String>>,
}

fn is_avatar(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ccavatar"))
}

fn read_avatar(path: &Path) -> Result<Avatar, String> {
    let mut asset = oxy_io::cc_native::read_rigged_body(path).map_err(|e| e.to_string())?;
    asset.meta.name = file_name(path);
    let bundle = EmbeddedBase::encode(&asset).map_err(|e| e.to_string())?;
    Ok((asset, bundle))
}

pub struct Session {
    pub gnm_enabled: bool,
    pub history: History<DocState>,
    /// State at the last save/open (to know if there are unsaved changes).
    pub saved: DocState,
    pub path: Option<PathBuf>,
    home_asset: Option<CharacterAsset>,
    embedded_base: Option<EmbeddedBase>,
    avatar_import: Option<AvatarImport>,
    avatar_name: Option<String>,
    pub recent: Vec<PathBuf>,
    pub user_dir: PathBuf,
    pub saved_poses: Vec<oxy_io::pose_preset::Entry>,
    pub skipped_poses: usize,
    pub dialog: Option<PathDialog>,
    /// Menu, shortcut, or "save before closing" asked for a path. The UI
    /// turns this into a native dialog or the typed fallback.
    pub dialog_request: Option<PathDialog>,
    /// Scripted `--dialog` stays on the typed dialog so a screenshot run
    /// never opens a portal window.
    pub force_typed: bool,
    pub path_input: String,
    /// Unsaved-changes prompt.
    pub confirm: Option<After>,
    /// Action to run after a Save As started from the prompt succeeds.
    pub after_save: Option<After>,
    /// Autosave found at start-up, offered for recovery.
    pub recover: Option<PathBuf>,
    /// Problems found while opening, shown once.
    pub notes: Vec<String>,
    pub autosave_every: f32,
    since_autosave: f32,
    autosaved: Option<DocState>,
    cache: Option<(Vec<String>, Arc<Content>)>,
    pub quit: bool,
}

impl Session {
    pub fn autosave_path(&self) -> PathBuf {
        self.user_dir.join("autosave.oxyc")
    }
    fn recent_path(&self) -> PathBuf {
        self.user_dir.join("recent.json")
    }
    pub fn avatar_import_running(&self) -> bool {
        self.avatar_import.is_some()
    }

    pub fn has_embedded_base(&self) -> bool {
        self.embedded_base.is_some()
    }

    pub fn document_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .or_else(|| self.avatar_name.clone())
            .unwrap_or_else(|| "Untitled".into())
    }

    pub fn title(&self, dirty: bool) -> String {
        let name = self.document_name();
        format!("{name}{} — OxyCharacter", if dirty { " *" } else { "" })
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn content_key(ed: &Editor) -> Vec<String> {
    let mut k: Vec<String> = ed
        .asset
        .catalog
        .params
        .iter()
        .filter(|p| p.id.starts_with(CUSTOM_PREFIX))
        .map(|p| {
            let n = ed
                .asset
                .mesh
                .target_index(&p.id)
                .map_or(0, |i| ed.asset.mesh.targets[i].indices.len());
            format!("m:{}:{}:{n}", p.id, p.label)
        })
        .collect();
    for a in &ed.accessories {
        let first = a
            .acc
            .positions
            .first()
            .map_or([0; 3], |p| p.to_array().map(f32::to_bits));
        k.push(format!(
            "a:{}:{}:{}:{}:{first:?}:{:?}:{}",
            a.acc.name,
            a.visible,
            a.acc.positions.len(),
            a.acc.triangles.len(),
            a.settings.method,
            a.settings.tightness
        ));
    }
    for w in &ed.worn {
        k.push(format!(
            "w:{}:{}:{:?}:{}:{}:{:?}:{}",
            w.id,
            w.settings.visible,
            w.settings.method,
            w.settings.tightness,
            w.settings.hide_body,
            w.color.map(f32::to_bits),
            w.mesh.positions.len()
        ));
    }
    k
}

impl Editor {
    pub fn session(&self) -> &Session {
        self.session.as_ref().expect("session initialised")
    }
    fn session_mut(&mut self) -> &mut Session {
        self.session.as_mut().expect("session initialised")
    }

    /// Create the session (history, recent files, autosave check).
    pub fn init_session(&mut self, user_dir: &Path) {
        self.session = None;
        let (saved_poses, pose_errors) = oxy_io::pose_preset::read_library(&user_dir.join("poses"));
        for error in &pose_errors {
            eprintln!("Skipping pose preset: {error}");
        }
        let mut s = Session {
            gnm_enabled: crate::gnm::enabled(user_dir),
            history: History::new(self.snapshot_uncached(), 200),
            saved: self.snapshot_uncached(),
            path: None,
            home_asset: None,
            embedded_base: None,
            avatar_import: None,
            avatar_name: None,
            recent: Vec::new(),
            user_dir: user_dir.to_owned(),
            saved_poses,
            skipped_poses: pose_errors.len(),
            dialog: None,
            dialog_request: None,
            force_typed: false,
            path_input: String::new(),
            confirm: None,
            after_save: None,
            recover: None,
            notes: Vec::new(),
            autosave_every: 60.0,
            since_autosave: 0.0,
            autosaved: None,
            cache: None,
            quit: false,
        };
        s.recent = std::fs::read(s.recent_path())
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<PathBuf>>(&b).ok())
            .unwrap_or_default();
        if s.autosave_path().exists() {
            s.recover = Some(s.autosave_path());
        }
        self.session = Some(s);
    }

    pub fn save_pose_preset(&mut self, name: &str) -> oxy_io::Result<()> {
        use oxy_io::pose_preset::{sort_library, Entry, SavedPose};
        let rig = self
            .asset
            .rig
            .as_ref()
            .ok_or_else(|| oxy_io::IoError::Invalid("The character has no skeleton".into()))?;
        let preset = SavedPose::capture(name, rig, self.pose, &self.pose_offsets)?;
        let session = self.session_mut();
        let entry = Entry::save_new(&session.user_dir.join("poses"), preset)?;
        let status = format!("Saved pose {}", entry.preset.name);
        session.saved_poses.push(entry);
        sort_library(&mut session.saved_poses);
        self.status = status;
        Ok(())
    }

    pub fn apply_pose_preset(&mut self, index: usize) -> oxy_io::Result<()> {
        let rig = self
            .asset
            .rig
            .as_ref()
            .ok_or_else(|| oxy_io::IoError::Invalid("The character has no skeleton".into()))?;
        let entry = self
            .session()
            .saved_poses
            .get(index)
            .ok_or_else(|| oxy_io::IoError::Invalid("Saved pose is unavailable".into()))?;
        let pose = entry.preset.resolve(rig)?;
        let offsets = entry.preset.offsets.clone();
        let status = format!("Applied pose {}", entry.preset.name);
        self.commit_history();
        self.pose = pose;
        self.pose_offsets = offsets;
        self.dirty = true;
        self.commit_history_labelled(&status);
        self.status = status;
        Ok(())
    }

    pub fn delete_pose_preset(&mut self, index: usize) -> oxy_io::Result<()> {
        let session = self.session_mut();
        let entry = session
            .saved_poses
            .get(index)
            .ok_or_else(|| oxy_io::IoError::Invalid("Saved pose is unavailable".into()))?;
        match std::fs::remove_file(&entry.path) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        let entry = session.saved_poses.remove(index);
        self.status = format!("Deleted saved pose {}", entry.preset.name);
        Ok(())
    }

    fn custom_morphs_now(&self) -> Vec<CustomMorph> {
        self.asset
            .catalog
            .params
            .iter()
            .filter_map(|p| self.asset.custom_morph(p))
            .collect()
    }

    fn snapshot_uncached(&self) -> DocState {
        DocState {
            gnm: self.gnm.snapshot.clone(),
            params: self.params.clone(),
            skin: self.skin,
            pose: self.pose,
            pose_offsets: self.pose_offsets.clone(),
            export: self.export.clone(),
            material: self.material.clone(),
            expression: self.expression.clone(),
            key: content_key(self),
            content: Arc::new(Content {
                custom: self.custom_morphs_now(),
                accessories: self
                    .accessories
                    .iter()
                    .map(|a| AccessoryEntry {
                        mesh: a.acc.clone(),
                        visible: a.visible,
                        settings: a.settings.clone(),
                        binding: a.binding.clone(),
                    })
                    .collect(),
                wardrobe: self.worn.iter().map(|w| w.to_entry()).collect(),
            }),
        }
    }

    /// Current document state (cheap unless sculpts/accessories changed).
    pub fn snapshot(&mut self) -> DocState {
        let key = content_key(self);
        let cached = self
            .session
            .as_ref()
            .and_then(|s| s.cache.as_ref())
            .filter(|(k, _)| *k == key)
            .map(|(_, c)| c.clone());
        let content = match cached {
            Some(c) => c,
            None => {
                let c = self.snapshot_uncached().content;
                if let Some(s) = self.session.as_mut() {
                    s.cache = Some((key.clone(), c.clone()));
                }
                c
            }
        };
        DocState {
            gnm: self.gnm.snapshot.clone(),
            params: self.params.clone(),
            skin: self.skin,
            pose: self.pose,
            pose_offsets: self.pose_offsets.clone(),
            export: self.export.clone(),
            material: self.material.clone(),
            expression: self.expression.clone(),
            key,
            content,
        }
    }

    pub fn has_unsaved_changes(&mut self) -> bool {
        let now = self.snapshot();
        let session = self.session();
        now != session.saved || (session.has_embedded_base() && session.path.is_none())
    }

    /// Put the editor into `state` (undo/redo, open, recover).
    pub fn restore(&mut self, state: &DocState) {
        if let Some(snapshot) = &state.gnm {
            self.asset
                .mesh
                .base
                .positions
                .clone_from(&snapshot.positions);
        }
        self.gnm.snapshot.clone_from(&state.gnm);
        self.gnm.restore_joints();
        self.params = state.params.clone();
        self.skin = state.skin;
        self.pose = state.pose.min(oxy_rig::pose::PRESETS.len() - 1);
        self.pose_offsets.clone_from(&state.pose_offsets);
        self.export = state.export.clone();
        self.material = state.material.clone();
        self.expression = state.expression.clone();
        if content_key(self) != state.key {
            // Sculpted morphs: replace the registered set.
            let ids: Vec<String> = self
                .asset
                .catalog
                .params
                .iter()
                .filter(|p| p.id.starts_with(CUSTOM_PREFIX))
                .map(|p| p.id.clone())
                .collect();
            for id in ids {
                self.asset.remove_param(&id);
            }
            for m in &state.content.custom {
                self.asset.add_custom_morph(m);
            }
            self.rebuild_categories();
            if !self
                .categories
                .iter()
                .any(|c| c.top == self.selected.0 && c.subs.contains(&self.selected.1))
            {
                self.selected = self
                    .categories
                    .first()
                    .map(|category| (category.top.clone(), category.subs[0].clone()))
                    .unwrap_or_default();
            }
            self.accessories = state
                .content
                .accessories
                .iter()
                .map(|e| AccessoryItem {
                    acc: e.mesh.clone(),
                    visible: e.visible,
                    influences: None,
                    settings: e.settings.clone(),
                    binding: e.binding.clone(),
                    fitted: None,
                    hidden_body: Vec::new(),
                })
                .collect();
            self.accessories_dirty = true;
            let wardrobe = state.content.wardrobe.clone();
            let worn = wardrobe
                .iter()
                .filter_map(|e| self.worn_from_entry(e))
                .collect();
            self.worn = worn;
            self.clothing_dirty = true;
            self.body_hidden.clear();
            if let Some(s) = self.session.as_mut() {
                s.cache = Some((state.key.clone(), state.content.clone()));
            }
        }
        // Keep parameters only for sliders that exist.
        let defaults = self.asset.catalog.defaults();
        self.params.retain(|k, _| defaults.contains_key(k));
        for (k, v) in defaults {
            self.params.entry(k).or_insert(v);
        }
        self.dirty = true;
        self.highlight_dirty = true;
    }

    /// Record finished edits as one undo step (call when no drag is in progress).
    pub fn commit_history(&mut self) {
        let snap = self.snapshot();
        let prev = self.session().history.current().clone();
        if snap == prev {
            return;
        }
        let label = self.describe_change(&prev, &snap);
        self.session_mut().history.commit(snap, label);
    }

    fn describe_change(&self, a: &DocState, b: &DocState) -> String {
        if a.gnm != b.gnm {
            return "GNM shape".into();
        }
        if a.key != b.key {
            let (ma, mb) = (a.content.custom.len(), b.content.custom.len());
            let (aa, ab) = (a.content.accessories.len(), b.content.accessories.len());
            let (wa, wb) = (a.content.wardrobe.len(), b.content.wardrobe.len());
            return match (mb.cmp(&ma), ab.cmp(&aa), wb.cmp(&wa)) {
                (std::cmp::Ordering::Greater, _, _) => "Add sculpted morph".into(),
                (std::cmp::Ordering::Less, _, _) => "Delete sculpted morph".into(),
                (_, _, std::cmp::Ordering::Greater) => b
                    .content
                    .wardrobe
                    .last()
                    .map(|w| format!("Wear {}", w.name))
                    .unwrap_or_else(|| "Wear clothing".into()),
                (_, _, std::cmp::Ordering::Less) => "Remove clothing".into(),
                (_, std::cmp::Ordering::Greater, _) => "Add accessory".into(),
                (_, std::cmp::Ordering::Less, _) => "Remove accessory".into(),
                _ if a.content.wardrobe != b.content.wardrobe => "Clothing fit".into(),
                _ => "Change accessories".into(),
            };
        }
        let changed: Vec<&String> = b
            .params
            .iter()
            .filter(|(k, v)| a.params.get(*k) != Some(v))
            .map(|(k, _)| k)
            .collect();
        match changed.as_slice() {
            [] if a.skin != b.skin => "Skin tone".into(),
            [] if a.pose != b.pose => format!("Pose: {}", oxy_rig::pose::PRESETS[b.pose].name),
            [] if a.pose_offsets != b.pose_offsets => "Joint rotations".into(),
            [] if a.material != b.material => "Material".into(),
            [] if a.expression.units != b.expression.units => "Expression".into(),
            [] if a.expression != b.expression => "Gaze".into(),
            [] => "Export options".into(),
            [one] => self
                .asset
                .catalog
                .param(one)
                .map_or_else(|| (*one).clone(), |p| p.label.clone()),
            many => format!("{} sliders", many.len()),
        }
    }

    /// Commit pending edits as one step with an explicit label (plugins).
    pub fn commit_history_labelled(&mut self, label: &str) {
        let snap = self.snapshot();
        if snap != *self.session().history.current() {
            self.session_mut().history.commit(snap, label.to_owned());
        }
    }

    pub fn undo(&mut self) {
        let Some((state, label)) = self.session_mut().history.undo() else {
            return;
        };
        self.restore(&state);
        self.status = format!("Undo: {label}");
    }

    pub fn redo(&mut self) {
        let Some((state, label)) = self.session_mut().history.redo() else {
            return;
        };
        self.restore(&state);
        self.status = format!("Redo: {label}");
    }

    pub fn build_project(&mut self) -> oxy_project::Result<Project> {
        let snap = self.snapshot();
        let mut p = Project::new(BaseRef::of(&self.asset));
        if let Some(frame) = &snap.gnm {
            p.embed_gnm_pose(&self.asset, frame.recipe.clone(), frame.pose.clone())?;
        } else if let Some(bundle) = &self.session().embedded_base {
            p.embed_base(bundle.clone());
        }
        p.set_params(&self.asset, &snap.params);
        p.skin = snap.skin;
        p.pose = oxy_rig::pose::PRESETS[snap.pose].name.into();
        p.pose_offsets = snap.pose_offsets;
        p.export = snap.export.clone();
        p.material = snap.material.clone();
        p.expression = snap.expression.clone();
        // Embed sculpted morphs that are in use.
        p.custom_morphs = snap
            .content
            .custom
            .iter()
            .filter(|m| {
                snap.params
                    .get(&format!("{CUSTOM_PREFIX}{}", m.id))
                    .is_some_and(|v| v.abs() > 1e-6)
            })
            .cloned()
            .collect();
        p.accessories = snap.content.accessories.clone();
        // Masks are derived. Take them from the fitted garments, which the
        // snapshot's cached content may not have refreshed.
        p.wardrobe = self.worn.iter().map(|w| w.to_entry()).collect();
        Ok(p)
    }

    /// Save to `path` (atomically); updates title, recent files and the clean state.
    pub fn save_project(&mut self, path: &Path) -> bool {
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("npz"))
        {
            self.status = "Choose an .oxyc project filename to protect the model".into();
            return false;
        }
        if is_avatar(path) {
            self.status = "Save as an .oxyc project to keep the original avatar file".into();
            return false;
        }
        let path = if path.extension().is_none() {
            path.with_extension(oxy_project::EXTENSION)
        } else {
            path.to_owned()
        };
        match self.build_project().and_then(|p| p.save(&path)) {
            Ok(()) => {
                let snap = self.snapshot();
                let s = self.session_mut();
                s.saved = snap;
                s.path = Some(path.clone());
                let _ = std::fs::remove_file(s.autosave_path());
                s.autosaved = None;
                self.add_recent(&path);
                self.status = format!("Saved {}", file_name(&path));
                true
            }
            Err(e) => {
                self.status = format!("Could not save {}: {e}", path.display());
                false
            }
        }
    }

    fn replace_base(
        &mut self,
        asset: CharacterAsset,
        bundle: Option<EmbeddedBase>,
        gnm: Option<(oxy_io::gnm::Recipe, oxy_io::gnm::BodyPose)>,
    ) {
        let mut session = self.session.take().expect("session initialised");
        let keep_home = session.embedded_base.is_none() && bundle.is_some();
        session.avatar_name = bundle.as_ref().map(|_| asset.meta.name.clone());
        session.embedded_base = bundle;
        session.cache = None;

        let mut next = Editor::new(asset, &session.user_dir);
        next.base_revision = self.base_revision.wrapping_add(1);
        next.bridge.launch = self.bridge.launch;
        if let Some((recipe, pose)) = gnm {
            next.gnm.snapshot = Some(Arc::new(crate::gnm::Snapshot {
                recipe,
                pose,
                positions: next.asset.mesh.base.positions.clone(),
            }));
        } else {
            next.load_custom_morphs();
        }
        // Remove entities from the previous document even if this one is empty.
        next.accessories_dirty = true;
        next.clothing_dirty = true;
        next.show_skeleton = session.has_embedded_base() && next.asset.rig.is_some();
        let previous = std::mem::replace(self, next);
        if keep_home {
            session.home_asset = Some(previous.asset);
        }
        self.session = Some(session);
    }

    fn restore_home_base(&mut self) {
        if let Some(asset) = self.session_mut().home_asset.take() {
            self.replace_base(asset, None, None);
        }
    }

    fn finish_open(&mut self, path: Option<PathBuf>, notes: Vec<String>) {
        self.bridge.watched.clear();
        self.bridge.pending = None;
        let snap = self.snapshot();
        let s = self.session_mut();
        s.history.reset(snap.clone());
        s.saved = snap;
        s.path = path;
        s.notes = notes;
        if s.autosaved.take().is_some() {
            let _ = std::fs::remove_file(s.autosave_path());
        }
        s.since_autosave = 0.0;
    }

    pub fn activate_gnm(&mut self, shape: oxy_io::gnm::Shape) -> Result<(), String> {
        let mut asset = shape.template().clone();
        let recipe = shape.neutral();
        let pose = Default::default();
        let frame = shape.posed(&recipe, &pose).map_err(|e| e.to_string())?;
        asset.mesh.base.positions = frame.positions;
        let bundle = EmbeddedBase::encode(&asset).map_err(|e| e.to_string())?;
        self.replace_base(asset, Some(bundle), Some((recipe, pose)));
        self.gnm.joints = frame.joints;
        self.gnm.shape = Some(shape);
        self.finish_open(None, vec![]);
        self.status = "Opened GNM Shape 4.0".into();
        Ok(())
    }

    fn activate_avatar(&mut self, source: &Path, asset: CharacterAsset, bundle: EmbeddedBase) {
        self.replace_base(asset, Some(bundle), None);
        self.finish_open(None, Vec::new());
        self.add_recent(source);
        self.status = format!("Opened {} as a rigged body", file_name(source));
    }

    /// Open a path synchronously before the editor window starts.
    pub fn open_path(&mut self, path: &Path) -> bool {
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("npz"))
        {
            if !self.session().gnm_enabled {
                self.status = "Enable GNM workspace in the Window menu first".into();
                return false;
            }
            return match oxy_io::gnm::Shape::read(path)
                .map_err(|e| e.to_string())
                .and_then(|s| self.activate_gnm(s))
            {
                Ok(()) => true,
                Err(e) => {
                    self.status = e;
                    false
                }
            };
        }
        if !is_avatar(path) {
            return self.open_project(path);
        }
        match read_avatar(path) {
            Ok((asset, bundle)) => {
                self.activate_avatar(path, asset, bundle);
                true
            }
            Err(err) => {
                self.status = format!("Could not open {}: {err}", path.display());
                false
            }
        }
    }

    fn begin_avatar_import(&mut self, source: PathBuf) {
        let path = source.clone();
        match thread::Builder::new()
            .name("avatar-import".into())
            .spawn(move || read_avatar(&path))
        {
            Ok(worker) => {
                self.status = format!("Opening {}…", file_name(&source));
                self.session_mut().avatar_import = Some(AvatarImport { source, worker });
            }
            Err(err) => self.status = format!("Could not start avatar import: {err}"),
        }
    }

    pub fn poll_avatar_import(&mut self) {
        if !self
            .session()
            .avatar_import
            .as_ref()
            .is_some_and(|import| import.worker.is_finished())
        {
            return;
        }
        let Some(import) = self.session_mut().avatar_import.take() else {
            return;
        };
        match import.worker.join() {
            Ok(Ok((asset, bundle))) => self.activate_avatar(&import.source, asset, bundle),
            Ok(Err(err)) => {
                self.status = format!("Could not open {}: {err}", import.source.display())
            }
            Err(_) => self.status = "The avatar import stopped unexpectedly".into(),
        }
    }

    /// Open a project file, replacing the current document.
    pub fn open_project(&mut self, path: &Path) -> bool {
        let notes = match self.load_project_contents(path) {
            Ok(notes) => notes,
            Err(err) => {
                self.status = format!("Could not open {}: {err}", path.display());
                return false;
            }
        };
        self.finish_open(Some(path.to_owned()), notes);
        self.add_recent(path);
        self.status = format!("Opened {}", file_name(path));
        true
    }

    fn load_project_contents(&mut self, path: &Path) -> oxy_project::Result<Vec<String>> {
        let mut project = Project::load(path)?;
        if let Some((asset, bundle)) = project.embedded_asset()? {
            self.replace_base(
                asset,
                Some(bundle),
                project.gnm.clone().map(|r| (r, project.gnm_pose.clone())),
            );
        } else {
            self.restore_home_base();
        }
        let mut notes = project.reconcile(&self.asset);
        notes.extend(self.apply_project(&project));
        Ok(notes)
    }

    fn apply_project(&mut self, project: &Project) -> Vec<String> {
        let mut params = self.asset.catalog.defaults();
        let custom_ids: Vec<String> = project
            .custom_morphs
            .iter()
            .map(|m| format!("{CUSTOM_PREFIX}{}", m.id))
            .collect();
        // Sculpted morphs from the library stay available; the project's own replace same-named ones.
        let mut custom = self.custom_morphs_now();
        custom.retain(|m| !custom_ids.contains(&format!("{CUSTOM_PREFIX}{}", m.id)));
        custom.extend(project.custom_morphs.iter().cloned());
        for m in &custom {
            params.insert(format!("{CUSTOM_PREFIX}{}", m.id), 0.0);
        }
        params.extend(project.params.iter().map(|(k, v)| (k.clone(), *v)));
        let state = DocState {
            gnm: self.gnm.snapshot.clone(),
            params,
            skin: project.skin,
            pose: oxy_rig::pose::PRESETS
                .iter()
                .position(|p| p.name == project.pose)
                .unwrap_or(0),
            pose_offsets: project.pose_offsets.clone(),
            export: project.export.clone(),
            material: project.material.clone(),
            expression: project.expression.clone(),
            key: vec!["<forced>".into()],
            content: Arc::new(Content {
                custom,
                accessories: project.accessories.clone(),
                wardrobe: project.wardrobe.clone(),
            }),
        };
        self.restore(&state);
        let mut missed = Vec::new();
        if self.worn.len() != project.wardrobe.len() {
            missed.push(format!(
                "{} clothing item(s) could not be rebuilt for this body and were skipped.",
                project.wardrobe.len() - self.worn.len()
            ));
        }
        // `restore` keyed the cache with the placeholder; recompute it.
        if let Some(s) = self.session.as_mut() {
            s.cache = None;
        }
        missed
    }

    /// Start a new, default character.
    pub fn new_document(&mut self) {
        self.restore_home_base();
        let fresh = DocState {
            gnm: None,
            params: self.asset.catalog.defaults(),
            skin: crate::editor::SKIN_TONES[2].1,
            pose: 0,
            pose_offsets: BTreeMap::new(),
            export: oxy_io::export::ExportOptions::default(),
            material: Default::default(),
            expression: Default::default(),
            key: vec!["<forced>".into()],
            content: Arc::new(Content {
                custom: self.custom_morphs_now(),
                accessories: Vec::new(),
                wardrobe: Vec::new(),
            }),
        };
        self.restore(&fresh);
        if let Some(s) = self.session.as_mut() {
            s.cache = None;
        }
        self.finish_open(None, Vec::new());
        self.status = "New character".into();
    }

    fn add_recent(&mut self, path: &Path) {
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let s = self.session_mut();
        s.recent.retain(|p| *p != abs);
        s.recent.insert(0, abs);
        s.recent.truncate(8);
        if let Ok(json) = serde_json::to_vec_pretty(&s.recent) {
            let _ = oxy_io::oxb::write_atomic(&s.recent_path(), &json);
        }
    }

    /// Run `after`, asking about unsaved changes first.
    pub fn request(&mut self, after: After) {
        if self.session().avatar_import_running() || self.gnm.loading() {
            return;
        }
        if self.has_unsaved_changes() {
            self.session_mut().confirm = Some(after);
        } else {
            self.perform(after);
        }
    }

    pub fn perform(&mut self, after: After) {
        match after {
            After::New => self.new_document(),
            After::Gnm(path) => self.load_gnm(path, false),
            After::Open(p) if is_avatar(&p) => self.begin_avatar_import(p),
            After::Open(p) => {
                self.open_project(&p);
            }
            After::Quit => {
                let s = self.session_mut();
                let _ = std::fs::remove_file(s.autosave_path());
                s.quit = true;
            }
        }
    }

    /// Answer the unsaved-changes prompt.
    pub fn resolve_confirm(&mut self, save: Option<bool>) {
        let Some(after) = self.session_mut().confirm.take() else {
            return;
        };
        match save {
            None => {} // cancel
            Some(false) => self.perform(after),
            Some(true) => match self.session().path.clone() {
                Some(p) => {
                    if self.save_project(&p) {
                        self.perform(after);
                    }
                }
                None => {
                    let s = self.session_mut();
                    s.after_save = Some(after);
                    s.dialog_request = Some(PathDialog::SaveAs);
                }
            },
        }
    }

    /// Save to the current path, or ask for one.
    pub fn save_or_ask(&mut self) {
        match self.session().path.clone() {
            Some(p) => {
                self.save_project(&p);
            }
            None => self.session_mut().dialog_request = Some(PathDialog::SaveAs),
        }
    }

    /// Recover (or discard) the autosave offered at start-up.
    pub fn resolve_recover(&mut self, recover: bool) {
        let Some(path) = self.session_mut().recover.take() else {
            return;
        };
        if recover {
            match self.load_project_contents(&path) {
                Ok(notes) => {
                    let snap = self.snapshot();
                    let s = self.session_mut();
                    s.history.reset(snap.clone());
                    s.autosaved = Some(snap);
                    s.path = None;
                    s.notes = notes;
                    // The saved snapshot still represents the previous clean state.
                    self.status = "Recovered unsaved work from the last session".into();
                }
                Err(err) => self.status = format!("Could not recover the autosave: {err}"),
            }
            return;
        }
        let _ = std::fs::remove_file(path);
    }
}

/// Record finished edits, autosave, keep the window title current.
pub fn session_system(
    time: Res<Time>,
    state: Res<crate::ui::UiState>,
    pose: Res<crate::viewport_pose::PoseGesture>,
    mut editor: ResMut<Editor>,
    mut window: Single<&mut Window, With<bevy::window::PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    if editor.session().quit {
        exit.write(AppExit::Success);
        return;
    }
    if !state.pointer_busy && !pose.active() && editor.batch_label.is_none() {
        editor.commit_history();
    }
    let dirty = editor.has_unsaved_changes();
    let title = editor.session().title(dirty);
    if window.title != title {
        window.title = title;
    }
    let dt = time.delta_secs();
    let s = editor.session.as_mut().expect("session");
    s.since_autosave += dt;
    if dirty && s.since_autosave >= s.autosave_every && s.recover.is_none() {
        s.since_autosave = 0.0;
        let snap = editor.snapshot();
        if editor.session().autosaved.as_ref() != Some(&snap) {
            let path = editor.session().autosave_path();
            if editor.build_project().and_then(|p| p.save(&path)).is_ok() {
                editor.session_mut().autosaved = Some(snap);
            }
        }
    }
}

/// Closing the window asks about unsaved changes.
pub fn close_requested(
    mut requests: MessageReader<bevy::window::WindowCloseRequested>,
    mut editor: ResMut<Editor>,
) {
    if requests.read().count() > 0 {
        editor.request(After::Quit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxy_io::glam::Vec3;
    use oxy_io::oxybrush::Accessory;
    use oxy_io::{AssetMeta, CharacterAsset};
    use oxy_mesh::{Mesh, MorphTarget, MorphableMesh};
    use oxy_morph::{Catalog, ParamDef, Slider};

    fn editor(dir: &Path) -> Editor {
        let base = Mesh::new(
            vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z],
            vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        )
        .unwrap();
        let catalog = Catalog {
            params: vec![ParamDef {
                id: "nose".into(),
                label: "Nose".into(),
                group: vec!["Head".into(), "Nose".into()],
                min: 0.0,
                max: 1.0,
                default: 0.0,
                mirror: None,
                ends: None,
            }],
            sliders: vec![Slider::Unipolar {
                id: "nose".into(),
                target: "nose".into(),
            }],
            layers: vec![],
        };
        let asset = CharacterAsset {
            meta: AssetMeta {
                name: "tetra".into(),
                ..Default::default()
            },
            mesh: MorphableMesh {
                base,
                targets: vec![MorphTarget::new("nose", vec![3], vec![Vec3::Z])],
                aux: vec![],
            },
            catalog,
            rig: None,
            render: None,
        };
        let mut ed = Editor::new(asset, dir);
        ed.bridge.launch = false;
        ed.init_session(dir);
        ed
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oxy-doc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn gnm_is_opt_in_and_survives_disable_undo_reopen_and_relink() {
        use crate::ui::{RightMode, UiState};
        let dir = tmp("gnm-project");
        let mut ed = editor(&dir);
        let mut ui = UiState::default();
        let input = dir.join("local.npz");
        crate::gnm_fixture::model(&input, "");
        assert!(!ed.session().gnm_enabled);
        assert!(!ed.open_path(&input));
        assert!(!RightMode::visible(false, false).any(|m| m == RightMode::Gnm));
        assert!(!ed.has_unsaved_changes());
        ed.toggle_gnm(&mut ui);
        assert!(editor(&dir).session().gnm_enabled);
        assert!(ui.right_mode == RightMode::Gnm);
        assert!(!ed.has_unsaved_changes());
        assert!(ed.open_path(&input));
        let original = ed.asset.mesh.base.positions.clone();
        let mut recipe = ed.gnm.shape.as_ref().unwrap().neutral();
        recipe.identity.insert("face_000".into(), -1.);
        recipe.expression.insert("jaw_drop".into(), 0.25);
        ed.edit_gnm(recipe.clone());
        ed.commit_history();
        let edited = ed.asset.mesh.base.positions.clone();
        assert_ne!(original, edited);
        let path = dir.join("model.oxyc");
        assert!(!ed.save_project(&input));
        assert!(ed.save_project(&path));
        ed.gnm.export.blendshapes.insert("jaw_drop".into());
        ed.export_gnm(&dir.join("editable.glb")).unwrap();
        assert!(!ed.has_unsaved_changes());
        ed.toggle_gnm(&mut ui);
        assert!(!ed.gnm.export.editable());
        ed.export_gnm(&dir.join("offline.glb")).unwrap();
        assert!(ui.right_mode == RightMode::Export);
        assert!(!ed.has_unsaved_changes());
        assert!(ed.gnm.shape.is_none());
        ed.undo();
        assert_eq!(ed.asset.mesh.base.positions, original);
        ed.redo();
        assert_eq!(ed.asset.mesh.base.positions, edited);
        let renamed = dir.join("renamed.npz");
        std::fs::rename(&input, &renamed).unwrap();
        let mut restarted = editor(&dir);
        assert!(!restarted.session().gnm_enabled);
        assert!(restarted.open_project(&path));
        assert!(restarted.gnm.shape.is_none());
        assert_eq!(restarted.asset.mesh.base.positions, edited);
        let mut project = restarted.build_project().unwrap();
        assert_eq!(project.version, 3);
        assert_eq!(project.gnm.as_ref(), Some(&recipe));
        project.version = 2;
        assert!(Project::from_json(&project.to_json()).is_err());
        restarted.toggle_gnm(&mut ui);
        restarted.load_gnm(renamed, true);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while restarted.gnm.loading() && std::time::Instant::now() < end {
            restarted.poll_gnm();
            std::thread::yield_now();
        }
        assert!(restarted.gnm.shape.is_some(), "{}", restarted.status);
        assert_eq!(restarted.asset.mesh.base.positions, edited);
        restarted.new_document();
        assert!(!restarted.gnm.active());
        assert_eq!(restarted.asset.meta.name, "tetra");
        assert!(restarted.session().gnm_enabled);
    }

    #[test]
    fn gnm_body_pose_survives_shape_undo_disable_save_and_relink() {
        let dir = tmp("gnm-body");
        let mut ed = editor(&dir);
        let mut ui = crate::ui::UiState::default();
        let input = dir.join("body.npz");
        crate::gnm_fixture::variant_model(&input, "body", "");
        ed.toggle_gnm(&mut ui);
        assert!(ed.open_path(&input));
        let rest = ed.asset.mesh.base.positions.clone();
        let joints = ed.gnm.joints.clone();
        assert_eq!(joints.len(), 64);
        ed.pose_gnm([("left_elbow".into(), [0.; 3])].into())
            .unwrap();
        assert_eq!(ed.build_project().unwrap().version, 3);
        assert!(ed.pose_gnm([("bad".into(), [0.; 3])].into()).is_err());
        let pose: oxy_io::gnm::BodyPose = [("left_elbow".into(), [0., 0., 90.])].into();
        ed.pose_gnm(pose.clone()).unwrap();
        ed.commit_history();
        let bent = ed.asset.mesh.base.positions.clone();
        assert_ne!(rest, bent);
        assert_ne!(ed.gnm.joints, joints);
        ed.undo();
        assert_eq!(ed.asset.mesh.base.positions, rest);
        assert_eq!(ed.gnm.joints, joints);
        assert_eq!(ed.build_project().unwrap().version, 3);
        ed.redo();
        assert_eq!(ed.asset.mesh.base.positions, bent);
        let mut recipe = ed.gnm.shape.as_ref().unwrap().neutral();
        recipe.identity.insert("skel_0".into(), 0.25);
        ed.edit_gnm(recipe.clone());
        ed.commit_history();
        let shaped = ed.asset.mesh.base.positions.clone();
        assert_ne!(shaped, bent);
        assert_eq!(ed.gnm.snapshot.as_ref().unwrap().pose, pose);
        ed.toggle_gnm(&mut ui);
        assert!(ed.gnm.joints.is_empty());
        assert!(ed.pose_gnm(Default::default()).is_err());
        let path = dir.join("posed.oxyc");
        assert!(ed.save_project(&path));
        let mut restarted = editor(&dir);
        assert!(restarted.open_project(&path));
        assert!(!restarted.session().gnm_enabled);
        assert_eq!(restarted.asset.mesh.base.positions, shaped);
        let project = restarted.build_project().unwrap();
        assert_eq!(project.version, 4);
        assert_eq!(project.gnm_pose, pose);
        restarted.toggle_gnm(&mut ui);
        restarted.load_gnm(input, true);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while restarted.gnm.loading() && std::time::Instant::now() < end {
            restarted.poll_gnm();
            std::thread::yield_now();
        }
        assert_eq!(restarted.gnm.joints.len(), 64, "{}", restarted.status);
        assert_eq!(restarted.asset.mesh.base.positions, shaped);
        assert!(!restarted.has_unsaved_changes());
        restarted.pose_gnm(Default::default()).unwrap();
        let after = restarted.build_project().unwrap();
        assert_eq!(after.gnm, Some(recipe));
        assert_eq!(after.version, 3);
        assert_ne!(restarted.asset.mesh.base.positions, shaped);
    }

    #[test]
    fn gnm_presets_validate_before_edit_and_respect_disable() {
        let dir = tmp("gnm-presets");
        let mut ed = editor(&dir);
        let mut ui = crate::ui::UiState::default();
        let input = dir.join("local.npz");
        crate::gnm_fixture::model(&input, "");
        ed.toggle_gnm(&mut ui);
        assert!(ed.open_path(&input));
        let orbit = crate::scene::Orbit::frame(&ed, 1.7, true);
        assert_eq!(orbit.target.to_array(), [0.5, 1.5, 0.]);
        let mut recipe = ed.gnm.shape.as_ref().unwrap().neutral();
        recipe.expression.insert("jaw_drop".into(), 0.25);
        ed.edit_gnm(recipe.clone());
        ed.commit_history();
        assert!(ed.save_gnm_preset("../bad").is_err());
        ed.save_gnm_preset("Calm").unwrap();
        ed.vary_gnm_identity();
        ed.commit_history();
        let varied = ed.gnm.snapshot.clone().unwrap();
        assert_ne!(varied.recipe.identity, recipe.identity);
        assert_eq!(varied.recipe.expression, recipe.expression);
        assert!(ed.save_gnm_preset("Calm").is_err());
        ed.load_gnm_preset("Calm").unwrap();
        ed.commit_history();
        assert_eq!(ed.gnm.snapshot.as_ref().unwrap().recipe, recipe);
        ed.undo();
        assert_eq!(ed.gnm.snapshot.as_ref().unwrap(), &varied);
        let bad = dir.join("gnm-presets/preset-Bad.json");
        recipe.sha256[0] ^= 1;
        std::fs::write(&bad, serde_json::to_vec(&recipe).unwrap()).unwrap();
        assert!(ed.load_gnm_preset("Bad").is_err());
        recipe.sha256[0] ^= 1;
        recipe.expression.insert("jaw_drop".into(), -0.5);
        std::fs::write(&bad, serde_json::to_vec(&recipe).unwrap()).unwrap();
        assert!(ed.load_gnm_preset("Bad").is_err());
        assert_eq!(ed.gnm.snapshot.as_ref().unwrap(), &varied);
        ed.gnm.clay = true;
        ed.toggle_gnm(&mut ui);
        assert!(!ed.gnm.clay);
        assert!(ed.load_gnm_preset("Calm").is_err());
        assert!(ed.save_gnm_preset("Off").is_err());
        ed.vary_gnm_identity();
        assert_eq!(ed.gnm.snapshot.as_ref().unwrap(), &varied);
    }

    #[test]
    fn gnm_failed_or_cancelled_load_preserves_document() {
        let dir = tmp("gnm-cancel");
        let input = dir.join("bad.npz");
        crate::gnm_fixture::model(&input, "basis");
        let mut ed = editor(&dir);
        let mut ui = crate::ui::UiState::default();
        ed.toggle_gnm(&mut ui);
        ed.set("nose", 0.5);
        let before = ed.snapshot();
        ed.request(After::Gnm(input.clone()));
        assert!(ed.session().confirm.is_some());
        ed.resolve_confirm(None);
        assert!(!ed.gnm.loading());
        assert!(!ed.open_path(&input));
        assert_eq!(ed.snapshot(), before);
        ed.load_gnm(input, false);
        ed.toggle_gnm(&mut ui);
        ed.poll_gnm();
        assert!(!ed.gnm.loading());
        assert_eq!(ed.snapshot(), before);
    }

    #[test]
    fn an_invalid_native_file_leaves_the_current_character_and_changes_intact() {
        let dir = tmp("invalid-avatar");
        let path = dir.join("invalid.CCAVATAR");
        std::fs::write(&path, b"bad file").unwrap();
        let mut ed = editor(&dir);
        ed.set("nose", 0.5);
        ed.request(After::Open(path.clone()));
        assert_eq!(
            ed.session().confirm.as_ref(),
            Some(&After::Open(path.clone()))
        );
        assert!(!ed.session().avatar_import_running());
        ed.resolve_confirm(Some(false));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while ed.session().avatar_import_running() && std::time::Instant::now() < deadline {
            ed.poll_avatar_import();
            thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!ed.session().avatar_import_running());
        assert_eq!(ed.asset.meta.name, "tetra");
        assert_eq!(ed.value("nose"), 0.5);
        assert!(ed.status.starts_with("Could not open"));
        assert!(ed.session().recent.is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn embedded_avatar_restores_body_and_pose_without_its_source() {
        let dir = tmp("avatar-project");
        let mut ed = editor(&dir);
        let mut asset = ed.asset.clone();
        asset.meta.name = "hero.ccAvatar".into();
        asset.mesh.base = Mesh::new(vec![Vec3::ZERO, Vec3::X, Vec3::Y], vec![0, 1, 2]).unwrap();
        asset.catalog = Default::default();
        asset.mesh.targets.clear();
        asset.rig = Some(oxy_rig::Rig {
            name: "Imported".into(),
            joints: (0..2)
                .map(|i| oxy_rig::Joint {
                    name: format!("joint{i}"),
                    anchor: vec![(i, 1.0)],
                })
                .collect(),
            bones: vec![oxy_rig::Bone {
                name: "root".into(),
                parent: None,
                head: 0,
                tail: 1,
                roll_plane: None,
            }],
            skin: vec![oxy_rig::Influence::from_pairs(vec![(0, 1.0)]); 3],
            ..Default::default()
        });

        let home_path = dir.join("default.oxyc");
        assert!(ed.save_project(&home_path));
        let source = dir.join("hero.ccAvatar");
        std::fs::write(&source, b"original").unwrap();
        let bundle = EmbeddedBase::encode(&asset).unwrap();
        ed.activate_avatar(&source, asset, bundle);
        assert!(ed.has_unsaved_changes());
        assert!(ed.show_skeleton);
        ed.set_bone_rotation("root".into(), [0.0, 0.0, 30.0]);
        assert!(!ed.save_project(&source));
        assert_eq!(std::fs::read(&source).unwrap(), b"original");

        let saved = dir.join("hero.oxyc");
        assert!(ed.save_project(&saved));
        std::fs::remove_file(&source).unwrap();
        assert!(ed.open_project(&home_path));
        assert_eq!(ed.asset.mesh.base.vertex_count(), 4);
        assert!(ed.asset.rig.is_none());

        let mut restarted = editor(&dir);
        assert!(restarted.open_project(&saved));
        assert_eq!(restarted.asset.mesh.base.vertex_count(), 3);
        assert!(restarted
            .asset
            .rig
            .as_ref()
            .unwrap()
            .bone_index("root")
            .is_some());
        assert_eq!(restarted.pose_offsets["root"], [0.0, 0.0, 30.0]);
        assert!(!restarted.has_unsaved_changes());

        let autosave = restarted.session().autosave_path();
        restarted.build_project().unwrap().save(&autosave).unwrap();
        let mut recovered = editor(&dir);
        recovered.resolve_recover(true);
        assert_eq!(recovered.asset.mesh.base.vertex_count(), 3);
        assert_eq!(recovered.pose_offsets["root"], [0.0, 0.0, 30.0]);
        assert!(recovered.has_unsaved_changes());
        recovered.new_document();
        assert!(
            !autosave.exists(),
            "discard the recovered autosave with its document"
        );
        assert_eq!(recovered.asset.mesh.base.vertex_count(), 4);
        assert!(!recovered.has_unsaved_changes());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn undo_redo_one_step_per_commit() {
        let dir = tmp("undo");
        let mut ed = editor(&dir);
        // A drag sets many values but commits once.
        for v in [0.1, 0.2, 0.5] {
            ed.set("nose", v);
        }
        ed.commit_history();
        ed.set("nose", 0.8);
        ed.commit_history();
        assert_eq!(ed.session().history.undo_label(), Some("Nose"));
        ed.material.skin.freckles = 0.5;
        ed.commit_history();
        assert_eq!(ed.session().history.undo_label(), Some("Material"));
        let smile = oxy_io::expression::Expression::parse("smile").unwrap();
        ed.set_expression(smile.clone());
        ed.commit_history();
        assert_eq!(ed.session().history.undo_label(), Some("Expression"));
        let mut look = smile.clone();
        look.set_gaze(10.0, 0.0);
        ed.set_expression(look);
        ed.commit_history();
        assert_eq!(ed.session().history.undo_label(), Some("Gaze"));
        ed.undo();
        assert_eq!(ed.expression, smile);
        ed.undo();
        assert!(ed.expression.is_neutral());
        ed.undo();
        assert_eq!(ed.material.skin.freckles, 0.0);
        ed.undo();
        assert_eq!(ed.value("nose"), 0.5);
        ed.undo();
        assert_eq!(ed.value("nose"), 0.0);
        ed.redo();
        assert_eq!(ed.value("nose"), 0.5);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn local_pose_edit_skins_the_body_and_survives_project_round_trip() {
        let dir = tmp("joint-rotation");
        let mut ed = editor(&dir);
        ed.asset.rig = Some(oxy_rig::Rig {
            joints: [("head", 0), ("tail", 2)]
                .into_iter()
                .map(|(name, vertex)| oxy_rig::Joint {
                    name: name.into(),
                    anchor: vec![(vertex, 1.0)],
                })
                .collect(),
            bones: vec![oxy_rig::Bone {
                name: "test-bone".into(),
                parent: None,
                head: 0,
                tail: 1,
                roll_plane: None,
            }],
            skin: vec![
                oxy_rig::Influence {
                    bones: [0; 4],
                    weights: [1.0, 0.0, 0.0, 0.0],
                };
                4
            ],
            ..Default::default()
        });
        ed.set_bone_rotation("test-bone".into(), [0.0, 0.0, 90.0]);
        assert!(ed.has_unsaved_changes());
        ed.commit_history();
        assert_eq!(ed.session().history.undo_label(), Some("Joint rotations"));
        ed.undo();
        assert!(ed.pose_offsets.is_empty());
        ed.redo();

        ed.export.use_current_pose = true;
        let path = dir.join("custom-pose.oxyc");
        assert!(ed.save_project(&path));
        ed.new_document();
        assert!(ed.pose_offsets.is_empty());
        assert!(!ed.export.use_current_pose);
        assert!(ed.open_project(&path));
        let export = ed.export_options();
        assert!(export.use_current_pose);
        assert_eq!(export.current_pose.preset, ed.pose);
        assert_eq!(export.current_pose.offsets, ed.pose_offsets);
        assert_eq!(ed.pose_offsets["test-bone"], [0.0, 0.0, 90.0]);
        assert!(!ed.has_unsaved_changes());

        let ev = ed.asset.evaluate_full(&ed.params);
        let (posed, _) = ed.apply_pose(&ev, &[Vec3::Z; 4]);
        assert!(posed[2].abs_diff_eq(-Vec3::X, 1e-6));
        assert!(Vec3::from_array(ed.skeleton_lines[0].1).abs_diff_eq(-Vec3::X, 1e-6));

        ed.set_bone_rotation("test-bone".into(), [0.0; 3]);
        assert!(ed.pose_offsets.is_empty());
        let (restored, _) = ed.apply_pose(&ev, &[Vec3::Z; 4]);
        assert_eq!(restored, ev.body);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn plugin_batch_is_one_labelled_undo_step() {
        let dir = tmp("batch");
        let mut ed = editor(&dir);
        ed.batch_label = Some("Plugin: Test".into());
        // Many edits over several frames; the frame loop skips commits while batching.
        for v in [0.1, 0.4, 0.9] {
            ed.set("nose", v);
            if ed.batch_label.is_none() {
                ed.commit_history();
            }
        }
        ed.material.skin.freckles = 0.3;
        let label = ed.batch_label.take().unwrap();
        ed.commit_history_labelled(&label);
        assert_eq!(ed.session().history.undo_label(), Some("Plugin: Test"));
        ed.undo();
        assert_eq!(ed.value("nose"), 0.0);
        assert_eq!(ed.material.skin.freckles, 0.0, "the whole run is undone");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn saved_pose_survives_restart_and_applies_as_a_single_document_edit() {
        let dir = tmp("saved-pose");
        let rig = oxy_rig::Rig {
            joints: ["neck", "head"]
                .map(|name| oxy_rig::Joint {
                    name: name.into(),
                    anchor: vec![(0, 1.0)],
                })
                .to_vec(),
            bones: vec![oxy_rig::Bone {
                name: "neck".into(),
                parent: None,
                head: 0,
                tail: 1,
                roll_plane: None,
            }],
            ..Default::default()
        };
        let mut source = editor(&dir);
        source.asset.rig = Some(rig.clone());
        source.set_pose(3);
        source.set_bone_rotation("neck".into(), [5.0, 20.0, 0.0]);
        source.commit_history();
        source.save_pose_preset("Look left").unwrap();
        assert!(source.save_pose_preset("look LEFT").is_err());
        assert_eq!(source.session().history.undo_label(), Some("Pose: Wave"));

        let mut target = editor(&dir);
        target.asset.rig = Some(rig);
        target.set("nose", 0.7);
        target.set_pose(1);
        target.set_bone_rotation("neck".into(), [34.0, 0.0, 0.0]);
        target.commit_history();
        assert_eq!(target.session().saved_poses.len(), 1);
        target.apply_pose_preset(0).unwrap();
        assert_eq!(target.value("nose"), 0.7);
        assert_eq!(target.pose, 3);
        assert_eq!(target.pose_offsets["neck"], [5.0, 20.0, 0.0]);
        assert_eq!(
            target.session().history.undo_label(),
            Some("Applied pose Look left")
        );
        target.undo();
        assert_eq!(target.pose, 1);
        assert_eq!(target.pose_offsets["neck"], [34.0, 0.0, 0.0]);
        target.redo();
        assert_eq!(target.pose_offsets["neck"], [5.0, 20.0, 0.0]);
        let path = dir.join("posed.oxyc");
        assert!(target.save_project(&path));
        target.delete_pose_preset(0).unwrap();
        assert!(target.session().saved_poses.is_empty());
        target.new_document();
        assert!(target.open_project(&path));
        assert_eq!(target.pose_offsets["neck"], [5.0, 20.0, 0.0]);
        let fresh = editor(&dir);
        assert!(fresh.session().saved_poses.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn captured_shape_is_reusable_and_embedded_when_applied() {
        let dir = tmp("capture");
        let mut ed = editor(&dir);
        assert!(ed.capture_shape("Neutral").is_err());
        assert!(!ed.bridge.morph_dir.exists());
        ed.set("nose", 0.6);
        ed.set_pose(1);
        ed.set_expression(oxy_io::expression::Expression::parse("smile").unwrap());
        ed.commit_history();

        let original = ed.asset.evaluate_full(&ed.params);
        ed.capture_shape("Test shape").unwrap();
        ed.commit_history_labelled("Capture shape");
        assert_eq!(ed.session().history.undo_label(), Some("Capture shape"));
        let id = "custom/test-shape";
        assert_eq!(ed.value(id), 0.0);
        assert_eq!(ed.value("nose"), 0.6);
        assert_eq!(ed.pose, 1);
        assert!(!ed.expression.is_neutral());
        assert_eq!(ed.asset.evaluate_full(&ed.params).body, original.body);

        ed.undo();
        assert!(ed.asset.catalog.param(id).is_none());
        ed.capture_shape("Test shape").unwrap();
        assert_eq!(ed.selected.1, "Captured");
        assert!(ed.asset.catalog.param("custom/test-shape-2").is_some());

        let mut another = editor(&dir);
        another.load_custom_morphs();
        another.set(id, 1.0);
        let recalled = another.asset.evaluate_full(&another.params);
        assert_eq!(recalled.body, original.body);

        let path = dir.join("captured.oxyc");
        assert!(another.save_project(&path));
        std::fs::remove_dir_all(&ed.bridge.morph_dir).unwrap();
        let mut fresh = editor(&dir);
        assert!(fresh.open_project(&path));
        assert_eq!(fresh.value(id), 1.0);
        assert_eq!(fresh.asset.catalog.param(id).unwrap().group[1], "Captured");
        assert_eq!(fresh.asset.evaluate_full(&fresh.params).body, original.body);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_new_open_round_trip() {
        let dir = tmp("save");
        let mut ed = editor(&dir);
        ed.set("nose", 0.4);
        ed.register_custom_morph(&CustomMorph {
            id: "brow".into(),
            label: "Brow".into(),
            indices: vec![1],
            deltas: vec![Vec3::Y * 0.1],
            captured: None,
        });
        ed.set("custom/brow", 1.0);
        ed.accessories.push(AccessoryItem::new(
            Accessory {
                name: "Hat".into(),
                positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
                triangles: vec![[0, 1, 2]],
                color: vec![],
            },
            false,
        ));
        ed.skin = [0.3, 0.2, 0.1];
        ed.set_pose(1);
        ed.export.blendshapes = true;
        ed.material.skin.blush = 0.6;
        ed.material.eyes.iris = [0.1, 0.4, 0.2];
        let mut face = oxy_io::expression::Expression::parse("surprise").unwrap();
        face.set_gaze(-12.0, 4.0);
        ed.set_expression(face.clone());
        assert!(ed.has_unsaved_changes());

        let path = dir.join("hero.oxyc");
        assert!(ed.save_project(&path));
        assert!(!ed.has_unsaved_changes());
        assert_eq!(ed.session().title(false), "hero.oxyc — OxyCharacter");
        assert_eq!(ed.session().title(true), "hero.oxyc * — OxyCharacter");

        ed.new_document();
        assert!(ed.expression.is_neutral());
        assert_eq!(ed.value("nose"), 0.0);
        assert!(ed.accessories.is_empty());
        // Delete the sculpt from the session to prove the project carries it.
        ed.delete_custom_morph("custom/brow");
        assert!(ed.asset.catalog.param("custom/brow").is_none());

        assert!(ed.open_project(&path));
        assert_eq!(ed.value("nose"), 0.4);
        assert_eq!(ed.value("custom/brow"), 1.0);
        assert!(ed.asset.catalog.param("custom/brow").is_some());
        assert_eq!(ed.accessories.len(), 1);
        assert!(!ed.accessories[0].visible);
        assert_eq!(ed.skin, [0.3, 0.2, 0.1]);
        assert_eq!(ed.pose, 1);
        assert!(ed.export.blendshapes);
        assert_eq!(ed.material.skin.blush, 0.6);
        assert_eq!(ed.material.eyes.iris, [0.1, 0.4, 0.2]);
        assert_eq!(ed.expression, face);
        assert!(!ed.has_unsaved_changes(), "freshly opened");
        assert!(!ed.session().history.can_undo());
        assert_eq!(ed.session().recent.len(), 1);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn unsaved_changes_prompt_and_recovery() {
        let dir = tmp("prompt");
        let mut ed = editor(&dir);
        ed.request(After::New);
        assert!(ed.session().confirm.is_none(), "no prompt without changes");
        ed.set("nose", 0.7);
        ed.request(After::New);
        assert_eq!(ed.session().confirm, Some(After::New));
        ed.resolve_confirm(None);
        assert_eq!(ed.value("nose"), 0.7, "cancel keeps the work");
        ed.request(After::Quit);
        ed.resolve_confirm(Some(false));
        assert!(ed.session().quit);

        // An autosave left behind is offered at the next start.
        ed.build_project()
            .unwrap()
            .save(&ed.session().autosave_path())
            .unwrap();
        let mut next = editor(&dir);
        assert!(next.session().recover.is_some());
        next.resolve_recover(true);
        assert_eq!(next.value("nose"), 0.7);
        assert!(
            next.has_unsaved_changes(),
            "recovered work still needs saving"
        );
        let mut third = editor(&dir);
        third.resolve_recover(false);
        assert!(!third.session().autosave_path().exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn clothing_is_undoable_and_round_trips() {
        let dir = tmp("wear");
        let mut ed = editor(&dir);
        let positions = vec![Vec3::new(0.1, 0.2, 0.05), Vec3::X, Vec3::Y];
        let mesh = oxy_fit::GarmentMesh::from_parts(positions.clone(), vec![[0, 1, 2]], vec![]);
        let binding = oxy_fit::bind(
            &ed.asset.mesh.base.positions,
            &ed.asset.mesh.base.indices,
            &[],
            &mesh.positions,
        );
        ed.worn.push(crate::clothing::WornGarment {
            id: "wrap".into(),
            name: "Wrap".into(),
            kind: oxy_fit::ItemKind::Garment,
            builtin: None,
            color: [0.2, 0.3, 0.4],
            fitted: positions,
            settings: oxy_fit::FitSettings::surface(1),
            skin: vec![],
            hidden_body: vec![0],
            hidden_self: vec![],
            mesh,
            binding,
        });
        ed.commit_history();
        assert_eq!(ed.session().history.undo_label(), Some("Wear Wrap"));
        let path = dir.join("hero.oxyc");
        assert!(ed.save_project(&path));
        let saved = Project::load(&path).unwrap();
        assert_eq!(saved.wardrobe[0].hidden_tris, vec![0]);
        assert!(saved.wardrobe[0].mesh.is_some());
        assert!(saved.wardrobe[0].builtin.is_none());
        ed.undo();
        assert!(ed.worn.is_empty(), "undo removes the garment");
        ed.redo();
        assert_eq!(ed.worn.len(), 1);
        ed.new_document();
        assert!(ed.worn.is_empty());
        assert!(ed.open_project(&path));
        assert_eq!(ed.worn.len(), 1);
        assert_eq!(ed.worn[0].name, "Wrap");
        assert!((ed.worn[0].settings.tightness - 0.5).abs() < 1e-4);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn save_without_a_path_asks_for_one() {
        let dir = tmp("ask");
        let mut ed = editor(&dir);
        ed.set("nose", 0.2);
        ed.save_or_ask();
        assert_eq!(ed.session().dialog_request, Some(PathDialog::SaveAs));
        assert!(ed.session().dialog.is_none());
        ed.session_mut().dialog_request = None;
        ed.request(After::New);
        ed.resolve_confirm(Some(true));
        assert_eq!(ed.session().dialog_request, Some(PathDialog::SaveAs));
        assert_eq!(ed.session().after_save, Some(After::New));
        assert_eq!(
            ed.value("nose"),
            0.2,
            "the character is unchanged until saved"
        );
        std::fs::remove_dir_all(dir).ok();
    }
}
