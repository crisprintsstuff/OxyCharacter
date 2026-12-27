//! OxyBrush bridge in the editor: send the character to OxyBrush, watch the
//! file for saves, and turn what comes back into custom morphs or accessories.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bevy::prelude::*;
use bevy::window::FileDragAndDrop;
use oxy_io::oxybrush::{self, Accessory, CustomMorph, Imported};

use crate::editor::Editor;

pub use oxy_io::oxybrush::CUSTOM_PREFIX;

/// One piece of an `.oxb` waiting for the user's decision.
pub struct PendingItem {
    pub item: Imported,
    pub include: bool,
    /// Morph label or accessory name.
    pub name: String,
}

pub struct PendingImport {
    pub path: PathBuf,
    pub items: Vec<PendingItem>,
    pub notes: Vec<String>,
    /// Body the pieces were modelled on (grounded), for fitting accessories.
    pub reference: Vec<oxy_io::glam::Vec3>,
}

pub struct AccessoryItem {
    pub acc: Accessory,
    pub visible: bool,
    /// Bone influences transferred from the body (computed on first pose).
    pub influences: Option<Vec<oxy_rig::Influence>>,
    /// Rigid by default (a prop). Surface/loose when the mesh sits on the body.
    pub settings: oxy_fit::FitSettings,
    pub binding: Option<oxy_fit::GarmentBind>,
    /// Fitted rest-pose positions. `None` keeps `acc.positions` (rigid).
    pub fitted: Option<Vec<oxy_io::glam::Vec3>>,
    /// Body triangles this accessory hides.
    pub hidden_body: Vec<u32>,
}

impl AccessoryItem {
    pub fn new(acc: Accessory, visible: bool) -> Self {
        Self {
            acc,
            visible,
            influences: None,
            settings: oxy_fit::FitSettings::rigid(),
            binding: None,
            fitted: None,
            hidden_body: Vec::new(),
        }
    }
}

#[derive(Clone, Copy)]
pub enum BrushChannel {
    Stable,
    Beta,
}

impl BrushChannel {
    pub fn name(self) -> &'static str {
        match self {
            Self::Stable => "OxyBrush",
            Self::Beta => "OxyBrush Beta",
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Self::Stable => "OxyBrush",
            Self::Beta => "OxyBrush-Beta",
        }
    }

    fn override_variable(self) -> &'static str {
        match self {
            Self::Stable => "OXYBRUSH_BIN",
            Self::Beta => "OXYBRUSH_BETA_BIN",
        }
    }

    fn command(self) -> &'static str {
        match self {
            Self::Stable => "oxybrush",
            Self::Beta => "oxybrush-beta",
        }
    }
}

pub struct Bridge {
    /// Folder for files sent to OxyBrush.
    pub send_dir: PathBuf,
    /// Folder for saved custom morphs.
    pub morph_dir: PathBuf,
    /// Sent projects and the last save seen for each one.
    pub watched: Vec<(PathBuf, Option<SystemTime>)>,
    pub pending: Option<PendingImport>,
    pub launch: bool,
    since_check: f32,
}

impl Bridge {
    pub fn new(user_dir: &Path) -> Self {
        Self {
            send_dir: user_dir.join("oxybrush"),
            morph_dir: user_dir.join("morphs"),
            watched: Vec::new(),
            pending: None,
            launch: true,
            since_check: 0.0,
        }
    }

    fn next_return(&mut self) -> Option<PathBuf> {
        self.watched.iter_mut().find_map(|(path, seen)| {
            let now = mtime(path)?;
            if Some(now) == *seen {
                return None;
            }
            *seen = Some(now);
            Some(path.clone())
        })
    }
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn reserve_transfer(root: &Path, stem: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(root)?;
    let mut suffix = 0;
    loop {
        let name = if suffix == 0 {
            stem.to_owned()
        } else {
            format!("{stem}-{suffix}")
        };
        let dir = root.join(&name);
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir.join(format!("{name}.oxb"))),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => suffix += 1,
            Err(err) => return Err(err),
        }
    }
}

impl Editor {
    pub fn rebuild_categories(&mut self) {
        self.categories = crate::editor::categories_of(&self.asset.catalog);
    }

    /// Add (or replace) a custom morph slider backed by `m`.
    pub fn register_custom_morph(&mut self, m: &CustomMorph) {
        let id = self.asset.add_custom_morph(m);
        self.params.remove(&id);
        self.rebuild_categories();
        self.dirty = true;
    }

    fn remove_custom_param(&mut self, id: &str) {
        self.asset.remove_param(id);
        self.params.remove(id);
    }

    /// Delete a custom morph slider and its file.
    pub fn delete_custom_morph(&mut self, id: &str) {
        if let Some(stem) = id.strip_prefix(CUSTOM_PREFIX) {
            let _ = std::fs::remove_file(self.bridge.morph_dir.join(format!("{stem}.target")));
        }
        self.remove_custom_param(id);
        self.rebuild_categories();
        if self.selected.0 == "Custom"
            && self.modified_count("Custom", None) == 0
            && !self.categories.iter().any(|c| c.top == "Custom")
        {
            self.selected = self
                .categories
                .first()
                .map(|category| (category.top.clone(), category.subs[0].clone()))
                .unwrap_or_default();
        }
        self.dirty = true;
        self.status = format!("Deleted morph {id}");
    }

    pub fn load_custom_morphs(&mut self) {
        let (morphs, errors) = oxybrush::load_custom_morphs(&self.bridge.morph_dir, &self.asset);
        for m in &morphs {
            self.register_custom_morph(m);
        }
        for e in errors {
            eprintln!("skipping custom morph {e}");
        }
    }

    pub fn capture_shape(&mut self, label: &str) -> oxy_io::Result<()> {
        let label = label.trim();
        if label.is_empty() || label.chars().count() > 80 || label.chars().any(char::is_control) {
            return Err(oxy_io::IoError::Invalid(
                "enter a name of 1–80 characters".into(),
            ));
        }
        let stem = oxybrush::slug(label);
        let mut morph = self
            .asset
            .capture_shape(&self.params, stem.clone(), label.into())?;
        for suffix in 1.. {
            if suffix != 1 {
                morph.id = format!("{stem}-{suffix}");
            }
            if self
                .asset
                .catalog
                .param(&format!("{CUSTOM_PREFIX}{}", morph.id))
                .is_some()
            {
                continue;
            }
            match oxybrush::save_new_custom_morph(&self.bridge.morph_dir, &morph) {
                Ok(()) => break,
                Err(oxy_io::IoError::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(err),
            }
        }
        self.register_custom_morph(&morph);
        self.selected = ("Custom".into(), oxybrush::CAPTURED_GROUP.into());
        self.search.clear();
        self.modified_only = false;
        self.status = format!(
            "Saved {label}. Set the slider to 1 on a default character to reuse this shape."
        );
        Ok(())
    }

    /// Write the current character to a new `.oxb`, start watching it and
    /// (optionally) open it in OxyBrush.
    pub fn send_to_oxybrush(&mut self, channel: BrushChannel) {
        if self.gnm.active() {
            self.status = "OxyBrush transfer is unavailable for GNM".into();
            return;
        }
        let seconds = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let stem = match channel {
            BrushChannel::Stable => format!("character-{seconds}"),
            BrushChannel::Beta => format!("character-beta-{seconds}"),
        };
        let path = match reserve_transfer(&self.bridge.send_dir, &stem) {
            Ok(path) => path,
            Err(err) => {
                self.status = format!("Could not prepare a file for {}: {err}", channel.name());
                return;
            }
        };
        let (body, ground_offset) = self.asset.evaluate_grounded(&self.params);
        let link = oxybrush::Link {
            params: self.params.clone(),
            ground_offset,
            vertex_count: body.len(),
        };
        let accs: Vec<Accessory> = self.accessories.iter().map(|a| a.acc.clone()).collect();
        if let Err(e) = oxybrush::send(&path, &body, &self.asset.triangles(), &accs, &link) {
            self.status = format!("Could not write {}: {e}", path.display());
            return;
        }
        self.bridge.watched.push((path.clone(), mtime(&path)));
        let launched = self.bridge.launch && launch_oxybrush(channel, &path);
        let app = channel.name();
        self.status = if launched {
            format!("Opened in {app}. Choose Send back to OxyCharacter from its File menu.")
        } else {
            format!(
                "Saved {}. Open it in {app} and send back to OxyCharacter.",
                path.display()
            )
        };
    }

    /// Read an `.oxb` and prepare the import dialog.
    pub fn open_oxb(&mut self, path: &Path) {
        if self.gnm.active() {
            self.status = "OxyBrush transfer is unavailable for GNM".into();
            return;
        }
        let scene = match oxy_io::oxb::load(path) {
            Ok(s) => s,
            Err(e) => {
                self.status = format!("Could not open {}: {e}", path.display());
                return;
            }
        };
        let mut notes = Vec::new();
        let link = oxybrush::read_link(path)
            .filter(|l| l.vertex_count == self.asset.mesh.base.vertex_count());
        let params = match &link {
            Some(l) => l.params.clone(),
            None => {
                notes.push(
                    "No link file: morphs are measured against the character as it is now.".into(),
                );
                self.params.clone()
            }
        };
        let (reference, _) = self.asset.evaluate_grounded(&params);
        let items = oxybrush::classify(&scene, &self.asset.triangles(), &reference);
        let stem = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut pending = Vec::new();
        for item in items {
            let (include, name) = match &item {
                Imported::Morph {
                    piece,
                    used_base_level,
                    ..
                } => {
                    if *used_base_level {
                        notes.push(format!("“{piece}” has subdivision levels: its level 0 becomes the morph (finer detail stays in OxyBrush)."));
                    }
                    let label = if piece == oxybrush::BODY_PIECE {
                        format!("Sculpt {stem}")
                    } else {
                        piece.clone()
                    };
                    (true, label)
                }
                Imported::Unchanged { .. } => continue,
                Imported::Accessory(a) => {
                    if a.name == oxybrush::BODY_PIECE {
                        notes.push(format!(
                            "“{}” no longer matches the body's topology (subdivided or remeshed?), so it can only come in as a separate mesh. Use subdivision levels in OxyBrush to keep it a morph.",
                            a.name
                        ));
                    }
                    if self.accessories.iter().any(|x| x.acc.name == a.name) {
                        notes.push(format!(
                            "“{}” replaces the accessory of the same name.",
                            a.name
                        ));
                    }
                    (a.name != oxybrush::BODY_PIECE, a.name.clone())
                }
            };
            pending.push(PendingItem {
                item,
                include,
                name,
            });
        }
        if pending.is_empty() {
            self.status = format!("{}: nothing changed", path.display());
            return;
        }
        self.bridge.pending = Some(PendingImport {
            path: path.to_owned(),
            items: pending,
            notes,
            reference,
        });
    }

    /// Apply the pending import: save + register morphs, add accessories.
    pub fn apply_pending(&mut self) {
        let Some(p) = self.bridge.pending.take() else {
            return;
        };
        let (mut morphs, mut accs) = (0, 0);
        for it in p.items.into_iter().filter(|i| i.include) {
            match it.item {
                Imported::Morph {
                    indices, deltas, ..
                } => {
                    let mut id = oxybrush::slug(&it.name);
                    let base = id.clone();
                    let mut n = 2;
                    while self
                        .asset
                        .catalog
                        .param(&format!("{CUSTOM_PREFIX}{id}"))
                        .is_some()
                    {
                        id = format!("{base}-{n}");
                        n += 1;
                    }
                    let m = CustomMorph {
                        id,
                        label: it.name,
                        indices,
                        deltas,
                        captured: None,
                    };
                    if let Err(e) = oxybrush::save_custom_morph(&self.bridge.morph_dir, &m) {
                        self.status = format!("Could not save morph: {e}");
                    }
                    self.register_custom_morph(&m);
                    self.set(&format!("{CUSTOM_PREFIX}{}", m.id), 1.0);
                    self.selected = ("Custom".into(), "Sculpted".into());
                    morphs += 1;
                }
                Imported::Accessory(mut a) => {
                    a.name = it.name;
                    self.accessories.retain(|x| x.acc.name != a.name);
                    let (settings, binding, influences) = crate::clothing::accessory_fit(
                        &a,
                        &p.reference,
                        &self.asset.mesh.base.indices,
                        self.asset.rig.as_ref().map(|r| r.skin.as_slice()),
                    );
                    let mut item = AccessoryItem::new(a, true);
                    item.settings = settings;
                    item.binding = binding;
                    item.influences = influences;
                    self.accessories.push(item);
                    accs += 1;
                }
                Imported::Unchanged { .. } => {}
            }
        }
        self.accessories_dirty = true;
        let name = p.path.file_name().unwrap_or_default().to_string_lossy();
        self.status =
            format!("Imported {morphs} morph(s) and {accs} accessory mesh(es) from {name}");
    }
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    metadata.is_file()
}

#[cfg(windows)]
const BRUSH_ENTRY: &str = "oxybrush.exe";
#[cfg(target_os = "macos")]
const BRUSH_ENTRY: &str = "OxyBrush.app/Contents/MacOS/oxybrush";
#[cfg(not(any(windows, target_os = "macos")))]
const BRUSH_ENTRY: &str = "oxybrush";

fn managed_oxybrush(data_dir: &Path, channel: BrushChannel) -> Option<PathBuf> {
    std::fs::read_dir(data_dir.join("OxyStudio/Apps").join(channel.folder()))
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let version = semver::Version::parse(entry.file_name().to_str()?).ok()?;
            let path = entry.path().join(BRUSH_ENTRY);
            let stable = version.pre.is_empty();
            (stable == matches!(channel, BrushChannel::Stable) && is_executable(&path))
                .then_some((version, path))
        })
        .max_by(|(a, _), (b, _)| a.cmp_precedence(b))
        .map(|(_, path)| path)
}

#[cfg(target_os = "macos")]
fn beta_bundle(bundle: &Path) -> bool {
    std::fs::read_to_string(bundle.join("Contents/Info.plist"))
        .ok()
        .and_then(|plist| {
            let (_, field) = plist.split_once("<key>CFBundleGetInfoString</key>")?;
            let field = field
                .trim_start()
                .strip_prefix("<string>")?
                .split_once("</string>")?
                .0;
            Some(field.contains("-beta"))
        })
        .unwrap_or(false)
}

fn installed_oxybrush(channel: BrushChannel) -> Option<PathBuf> {
    #[cfg(windows)]
    let conventional = ["ProgramW6432", "ProgramFiles", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .flat_map(|root| {
            let entry = match channel {
                BrushChannel::Stable => "OxyBrush/oxybrush.exe",
                BrushChannel::Beta => "OxyBrush Beta/oxybrush-beta.exe",
            };
            [root.join(entry), root.join("Programs").join(entry)]
        })
        .find(|path| is_executable(path));
    #[cfg(target_os = "macos")]
    let conventional = dirs::home_dir()
        .map(|home| home.join("Applications"))
        .into_iter()
        .chain([PathBuf::from("/Applications")])
        .find_map(|root| {
            let stable = matches!(channel, BrushChannel::Stable);
            if !stable {
                let explicit = root.join("OxyBrush Beta.app/Contents/MacOS/oxybrush");
                if is_executable(&explicit) {
                    return Some(explicit);
                }
            }
            let entry = root.join(BRUSH_ENTRY);
            (is_executable(&entry) && beta_bundle(&root.join("OxyBrush.app")) != stable)
                .then_some(entry)
        });
    #[cfg(not(any(windows, target_os = "macos")))]
    let conventional = std::env::var_os("PATH").and_then(|paths| {
        let command = match channel {
            BrushChannel::Stable => "oxybrush-stable",
            BrushChannel::Beta => "oxybrush-beta",
        };
        std::env::split_paths(&paths)
            .map(|root| root.join(command))
            .find(|path| is_executable(path))
    });

    conventional.or_else(|| {
        #[cfg(target_os = "linux")]
        let sandbox = dirs::home_dir()
            .map(|home| home.join(".var/app/io.github.crisprintsstuff.OxyStudio/data"));
        #[cfg(not(target_os = "linux"))]
        let sandbox = None;

        [dirs::data_local_dir(), sandbox]
            .into_iter()
            .flatten()
            .find_map(|root| managed_oxybrush(&root, channel))
    })
}

/// Open the file in the explicitly configured app or a local OxyBrush install.
fn launch_oxybrush(channel: BrushChannel, path: &Path) -> bool {
    let bin = std::env::var_os(channel.override_variable())
        .or_else(|| installed_oxybrush(channel).map(PathBuf::into_os_string))
        .unwrap_or_else(|| channel.command().into());
    std::process::Command::new(bin).arg(path).spawn().is_ok()
}

/// Poll the watched file once a second; a newer save opens the import dialog.
pub fn watch(time: Res<Time>, mut editor: ResMut<Editor>) {
    let ed = &mut *editor;
    ed.bridge.since_check += time.delta_secs();
    if ed.bridge.since_check < 1.0 || ed.bridge.pending.is_some() {
        return;
    }
    ed.bridge.since_check = 0.0;
    if let Some(path) = ed.bridge.next_return() {
        ed.open_oxb(&path);
    }
}

/// Dropping an `.oxb` on the window imports it.
pub fn file_drop(mut drops: MessageReader<FileDragAndDrop>, mut editor: ResMut<Editor>) {
    for d in drops.read() {
        if let FileDragAndDrop::DroppedFile { path_buf, .. } = d {
            if path_buf
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("oxb"))
            {
                editor.open_oxb(path_buf);
            } else {
                editor.status = format!(
                    "{}: only OxyBrush .oxb files can be dropped here",
                    path_buf.display()
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn discovers_the_newest_complete_install_for_each_channel() {
        let dir = std::env::temp_dir().join(format!("oxybrush-discovery-{}", std::process::id()));
        for (channel, versions, expected) in [
            (
                BrushChannel::Stable,
                ["4.9.0", "4.10.0", "5.0.0-beta.2"],
                "4.10.0",
            ),
            (
                BrushChannel::Beta,
                ["5.0.0-beta.2", "5.0.0-beta.12", "5.0.0"],
                "5.0.0-beta.12",
            ),
        ] {
            let root = dir.join("OxyStudio/Apps").join(channel.folder());
            for version in versions {
                let executable = root.join(version).join(BRUSH_ENTRY);
                std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
                std::fs::write(&executable, []).unwrap();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755))
                        .unwrap();
                }
            }
            std::fs::create_dir(root.join("6.0.0-beta.1")).unwrap();
            std::fs::create_dir(root.join("6.0.0")).unwrap();
            assert_eq!(
                managed_oxybrush(&dir, channel),
                Some(root.join(expected).join(BRUSH_ENTRY))
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reserving_the_same_transfer_name_keeps_both_files() {
        let dir = std::env::temp_dir().join(format!("oxybrush-unique-send-{}", std::process::id()));
        let a = reserve_transfer(&dir, "character-beta-42").unwrap();
        std::fs::write(&a, b"first transfer").unwrap();
        let b = reserve_transfer(&dir, "character-beta-42").unwrap();
        assert_ne!(a, b);
        assert_eq!(std::fs::read(a).unwrap(), b"first transfer");
        std::fs::remove_dir_all(dir).unwrap();
    }

    use super::*;
    use oxy_io::glam::Vec3;
    use oxy_io::{AssetMeta, CharacterAsset};
    use oxy_mesh::{Mesh, MorphableMesh};

    fn tetra_editor(dir: &Path) -> Editor {
        let base = Mesh::new(
            vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z],
            vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        )
        .unwrap();
        let asset = CharacterAsset {
            meta: AssetMeta::default(),
            mesh: MorphableMesh {
                base,
                targets: vec![],
                aux: vec![],
            },
            catalog: oxy_morph::Catalog::default(),
            rig: None,
            render: None,
        };
        let mut ed = Editor::new(asset, dir);
        ed.bridge.launch = false;
        ed
    }

    #[test]
    fn watches_both_channels_until_the_document_changes() {
        let dir = std::env::temp_dir().join(format!("oxybrush-watch-doc-{}", std::process::id()));
        let mut ed = tetra_editor(&dir);
        ed.init_session(&dir);
        ed.send_to_oxybrush(BrushChannel::Stable);
        ed.send_to_oxybrush(BrushChannel::Beta);
        let [stable, beta] = ed.bridge.watched.as_slice() else {
            panic!("two transfers")
        };
        let [stable, beta] = [stable.0.clone(), beta.0.clone()];
        for path in [&stable, &beta] {
            std::fs::File::open(path)
                .unwrap()
                .set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(60))
                .unwrap();
        }
        assert_eq!(ed.bridge.next_return().as_ref(), Some(&stable));
        assert_eq!(ed.bridge.next_return().as_ref(), Some(&beta));
        assert_eq!(ed.bridge.next_return(), None);

        ed.new_document();
        assert!(ed.bridge.watched.is_empty());
        assert!(stable.is_file() && beta.is_file());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn send_sculpt_import_apply_and_delete() {
        let dir = std::env::temp_dir().join(format!("oxy-app-bridge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut ed = tetra_editor(&dir);
        ed.send_to_oxybrush(BrushChannel::Beta);
        let (sent, _) = ed
            .bridge
            .watched
            .last()
            .cloned()
            .expect("watching the sent file");

        // "Sculpt" in another tool: move the apex up, reorder vertices, add a piece.
        let mut scene = oxy_io::oxb::load(&sent).unwrap();
        let body = &mut scene.pieces[0];
        let apex = body.positions.iter().position(|p| p.z > 0.5).unwrap();
        body.positions[apex].z += 0.25;
        body.positions.swap(0, 3);
        for t in &mut body.triangles {
            for i in t.iter_mut() {
                *i = match *i {
                    0 => 3,
                    3 => 0,
                    x => x,
                };
            }
        }
        scene.pieces.push(oxy_io::oxb::Piece::new(
            "Hat",
            vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            vec![[0, 1, 2]],
        ));
        oxy_io::oxb::save(&scene, &sent).unwrap();

        std::fs::File::open(&sent)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(60))
            .unwrap();
        let returned = ed.bridge.next_return().expect("watch found Beta's save");
        assert_eq!(returned, sent);
        ed.open_oxb(&returned);
        let pending = ed.bridge.pending.as_ref().expect("import dialog");
        assert_eq!(pending.items.len(), 2);
        ed.apply_pending();

        let id = ed
            .asset
            .catalog
            .params
            .iter()
            .find(|p| p.id.starts_with(CUSTOM_PREFIX))
            .unwrap()
            .id
            .clone();
        assert_eq!(ed.value(&id), 1.0);
        assert_eq!(ed.accessories.len(), 1);
        let (pos, _) = ed.asset.evaluate_grounded(&ed.params);
        assert!(
            pos.iter().any(|p| (p.z - 1.25).abs() < 1e-5),
            "sculpt applied"
        );
        assert!(ed.categories.iter().any(|c| c.top == "Custom"));

        // Morph survives a restart, and deleting removes the file.
        let mut again = tetra_editor(&dir);
        again.load_custom_morphs();
        assert!(again.asset.catalog.param(&id).is_some());
        again.delete_custom_morph(&id);
        let mut third = tetra_editor(&dir);
        third.load_custom_morphs();
        assert!(third.asset.catalog.param(&id).is_none());
        std::fs::remove_dir_all(dir).ok();
    }
}
