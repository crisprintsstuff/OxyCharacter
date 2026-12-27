//! Character's macOS menu bar. Winit keeps the native title and window buttons.

use bevy::winit::{EventLoopProxyWrapper, WinitUserEvent};
use muda::{
    accelerator::{Accelerator, Code, Modifiers},
    CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

use crate::{
    bridge::BrushChannel,
    commands::{self, Action as Command},
    document::{After, PathDialog},
    editor::Editor,
    scene::Orbit,
    ui::{RightMode, UiState},
};
use oxy_plugin::runner::ScriptMode;

thread_local! {
    static NATIVE: RefCell<Option<NativeMenu>> = const { RefCell::new(None) };
}

pub fn service(
    proxy: &EventLoopProxyWrapper,
    ed: &mut Editor,
    state: &mut UiState,
    orbit: &mut Orbit,
    height: f32,
) {
    NATIVE.with_borrow_mut(|native| {
        let native = native.get_or_insert_with(|| NativeMenu::new(proxy));
        let mut changed = false;
        while let Ok(id) = native.events.try_recv() {
            if let Some(action) = id
                .strip_prefix("character:")
                .and_then(|n| n.parse::<usize>().ok())
                .and_then(|i| native.actions.get(i))
            {
                action.run(ed, state, orbit, height);
                changed = true;
            }
        }
        let now = Instant::now();
        if changed || now >= native.next_refresh {
            native.next_refresh = now + Duration::from_millis(250);
            let snapshot = Snapshot::from_editor(ed, state);
            if native.snapshot.as_ref() != Some(&snapshot) {
                native.rebuild(&snapshot);
                native.snapshot = Some(snapshot);
            }
        }
    });
}

#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    recent: Vec<PathBuf>,
    undo: Option<String>,
    redo: Option<String>,
    symmetric: bool,
    modified: bool,
    mode: RightMode,
    gnm_enabled: bool,
    gnm_active: bool,
    shelf: bool,
    inspector: bool,
    skeleton: bool,
    can_show_skeleton: bool,
    plugins: Vec<(String, PathBuf)>,
    plugin_running: bool,
}

impl Snapshot {
    fn from_editor(ed: &Editor, state: &UiState) -> Self {
        let history = &ed.session().history;
        Self {
            recent: ed.session().recent.clone(),
            undo: history.undo_label().map(|label| format!("Undo {label}")),
            redo: history.redo_label().map(|label| format!("Redo {label}")),
            symmetric: ed.symmetry,
            modified: ed.modified_only,
            mode: state.right_mode,
            gnm_enabled: ed.session().gnm_enabled,
            gnm_active: ed.gnm.active(),
            shelf: !state.shelf_collapsed,
            inspector: !state.inspector_collapsed,
            skeleton: ed.show_skeleton,
            can_show_skeleton: ed.asset.rig.is_some(),
            plugins: state
                .plugins
                .list
                .iter()
                .map(|p| (p.name.clone(), p.path.clone()))
                .collect(),
            plugin_running: state.plugins.is_running(),
        }
    }
}

enum Action {
    Run(Command),
    Recent(PathBuf),
    Symmetry,
    Modified,
    ResetAll,
    Randomize,
    RunPlugin(PathBuf),
    StopPlugin,
    Script(ScriptMode),
    PluginLog,
    Rescan,
    Find,
    Shortcuts,
    About,
    Quit,
}

impl From<Command> for Action {
    fn from(command: Command) -> Self {
        Self::Run(command)
    }
}

impl Action {
    fn run(&self, ed: &mut Editor, state: &mut UiState, orbit: &mut Orbit, height: f32) {
        match self {
            Self::Run(command) if command.enabled(ed) => command.run(ed, state, orbit, height),
            Self::Run(_) => {}
            Self::Recent(path) => ed.request(After::Open(path.clone())),
            Self::Symmetry => ed.symmetry = !ed.symmetry,
            Self::Modified => ed.modified_only = !ed.modified_only,
            Self::ResetAll => ed.reset_all(),
            Self::Randomize => ed.randomize(),
            Self::RunPlugin(path) => {
                if !state.plugins.is_running() {
                    state.plugins.request = Some((path.clone(), ScriptMode::OxyCharacter));
                }
            }
            Self::StopPlugin => state.plugins.stop = true,
            Self::Script(mode) => {
                state.plugins.script_mode = *mode;
                state.plugins.log_open = true;
            }
            Self::PluginLog => state.plugins.log_open = true,
            Self::Rescan => crate::plugins::rescan(&mut state.plugins, &ed.session().user_dir),
            Self::Find => commands::open(state),
            Self::Shortcuts => state.help_open = true,
            Self::About => state.about_open = true,
            Self::Quit => ed.request(After::Quit),
        }
    }
}

struct NativeMenu {
    _menu: Menu,
    snapshot: Option<Snapshot>,
    actions: Vec<Action>,
    events: mpsc::Receiver<String>,
    next_refresh: Instant,
}

impl NativeMenu {
    fn new(proxy: &EventLoopProxyWrapper) -> Self {
        let proxy = (**proxy).clone();
        let (sender, events) = mpsc::channel();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if sender.send(event.id.0).is_ok() {
                let _ = proxy.send_event(WinitUserEvent::WakeUp);
            }
        }));
        Self {
            _menu: Menu::new(),
            snapshot: None,
            actions: Vec::new(),
            events,
            next_refresh: Instant::now(),
        }
    }

    fn id(&mut self, action: impl Into<Action>) -> String {
        let id = format!("character:{}", self.actions.len());
        self.actions.push(action.into());
        id
    }

    fn item(&mut self, menu: &Submenu, label: &str, action: impl Into<Action>) {
        self.item_with(menu, label, action, true, None);
    }

    fn item_with(
        &mut self,
        menu: &Submenu,
        label: &str,
        action: impl Into<Action>,
        enabled: bool,
        key: Option<Accelerator>,
    ) {
        let _ = menu.append(&MenuItem::with_id(self.id(action), label, enabled, key));
    }

    fn check(
        &mut self,
        menu: &Submenu,
        label: &str,
        action: impl Into<Action>,
        on: bool,
        enabled: bool,
    ) {
        let _ = menu.append(&CheckMenuItem::with_id(
            self.id(action),
            label,
            enabled,
            on,
            None,
        ));
    }

    fn rebuild(&mut self, snapshot: &Snapshot) {
        self.actions.clear();
        let app = Submenu::new("OxyCharacter", true);
        self.item(&app, "About OxyCharacter", Action::About);
        let _ = app.append_items(&[
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
        ]);
        let cmd = |code| Some(Accelerator::new(Modifiers::META, code));
        self.item_with(
            &app,
            "Quit OxyCharacter",
            Action::Quit,
            true,
            cmd(Code::KeyQ),
        );

        let file = Submenu::new("File", true);
        self.item_with(&file, "New", Command::New, true, cmd(Code::KeyN));
        self.item_with(
            &file,
            "Open…",
            Command::Dialog(PathDialog::Open),
            true,
            cmd(Code::KeyO),
        );
        let recent = Submenu::new("Open Recent", !snapshot.recent.is_empty());
        for path in &snapshot.recent {
            self.item(
                &recent,
                &path.to_string_lossy(),
                Action::Recent(path.clone()),
            );
        }
        let _ = file.append(&recent);
        self.item_with(&file, "Save", Command::Save, true, cmd(Code::KeyS));
        self.item_with(
            &file,
            "Save As…",
            Command::Dialog(PathDialog::SaveAs),
            true,
            Some(Accelerator::new(
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyS,
            )),
        );
        let _ = file.append(&PredefinedMenuItem::separator());
        if !snapshot.gnm_active {
            self.item(
                &file,
                "Send to OxyBrush",
                Command::SendToOxyBrush(BrushChannel::Stable),
            );
            self.item(
                &file,
                "Send to OxyBrush Beta",
                Command::SendToOxyBrush(BrushChannel::Beta),
            );
            self.item(
                &file,
                "Import OxyBrush file (.oxb)…",
                Command::Dialog(PathDialog::ImportOxb),
            );
        }
        self.item(
            &file,
            "Export glTF (.glb)…",
            Command::Dialog(PathDialog::Export),
        );

        let edit = Submenu::new("Edit", true);
        // Egui owns Undo/Redo shortcuts so text fields handle them first.
        self.item_with(
            &edit,
            snapshot.undo.as_deref().unwrap_or("Undo"),
            Command::Undo,
            snapshot.undo.is_some(),
            None,
        );
        self.item_with(
            &edit,
            snapshot.redo.as_deref().unwrap_or("Redo"),
            Command::Redo,
            snapshot.redo.is_some(),
            None,
        );
        if !snapshot.gnm_active {
            let _ = edit.append(&PredefinedMenuItem::separator());
            self.item(&edit, "Reset all morphs", Action::ResetAll);
            self.item(&edit, "Randomize", Action::Randomize);
            self.check(
                &edit,
                "Symmetric editing",
                Action::Symmetry,
                snapshot.symmetric,
                true,
            );
            self.check(
                &edit,
                "Show modified only",
                Action::Modified,
                snapshot.modified,
                true,
            );
        }
        let mode = Submenu::new("Mode", true);
        for workspace in RightMode::visible(snapshot.gnm_enabled, snapshot.gnm_active) {
            self.check(
                &mode,
                workspace.label(),
                Command::Workspace(workspace),
                snapshot.mode == workspace,
                true,
            );
        }

        let viewport = Submenu::new("Viewport", true);
        self.item(&viewport, "Frame full body", Command::FrameBody);
        self.item(&viewport, "Frame head", Command::FrameHead);
        self.check(
            &viewport,
            "Show skeleton",
            Command::Skeleton,
            snapshot.skeleton,
            snapshot.can_show_skeleton,
        );

        let plugins = Submenu::new("Plugins", !snapshot.gnm_active);
        for (name, path) in &snapshot.plugins {
            self.item_with(
                &plugins,
                name,
                Action::RunPlugin(path.clone()),
                !snapshot.plugin_running,
                None,
            );
        }
        self.item_with(
            &plugins,
            "Stop plugin",
            Action::StopPlugin,
            snapshot.plugin_running,
            None,
        );
        self.item(
            &plugins,
            "Run script…",
            Action::Script(ScriptMode::OxyCharacter),
        );
        self.item(
            &plugins,
            "Run Character Creator Python…",
            Action::Script(ScriptMode::CharacterCreator),
        );
        self.item(&plugins, "Show log", Action::PluginLog);
        self.item(&plugins, "Rescan plugins", Action::Rescan);

        let window = Submenu::new("Window", true);
        let _ = window.append_items(&[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::maximize(Some("Zoom")),
            &PredefinedMenuItem::fullscreen(None),
            &PredefinedMenuItem::bring_all_to_front(None),
            &PredefinedMenuItem::separator(),
        ]);
        self.check(
            &window,
            "GNM workspace",
            Command::ToggleGnm,
            snapshot.gnm_enabled,
            true,
        );
        self.check(&window, "Shelf", Command::Shelf, snapshot.shelf, true);
        self.check(
            &window,
            "Inspector",
            Command::Inspector,
            snapshot.inspector,
            true,
        );

        let help = Submenu::new("Help", true);
        self.item(&help, "Find command", Action::Find);
        self.item(&help, "Keyboard shortcuts", Action::Shortcuts);

        let menu = Menu::new();
        let _ = menu.append_items(&[
            &app, &file, &edit, &mode, &viewport, &plugins, &window, &help,
        ]);
        menu.init_for_nsapp();
        window.set_as_windows_menu_for_nsapp();
        help.set_as_help_menu_for_nsapp();
        self._menu = menu;
    }
}
