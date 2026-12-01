//! Searchable access to common workspace, project, and viewport commands.

use bevy_egui::egui::{self, Key, Modifiers};

use crate::{
    document::{After, PathDialog},
    editor::Editor,
    scene::Orbit,
    ui::{self, LeftTab, RightMode, UiState},
};

#[cfg(target_os = "macos")]
pub const SHORTCUT: &str = "Cmd+K";
#[cfg(not(target_os = "macos"))]
pub const SHORTCUT: &str = "Ctrl+K";

pub struct Palette {
    query: String,
    focus_search: bool,
}

#[derive(Clone, Copy)]
enum Action {
    New,
    Dialog(PathDialog),
    Save,
    Undo,
    Redo,
    SendToOxyBrush,
    FrameBody,
    FrameHead,
    Skeleton,
    MirrorPose,
    Wardrobe,
    Workspace(RightMode),
}

const COMMANDS: &[(&str, Action)] = &[
    ("New project", Action::New),
    ("Open project…", Action::Dialog(PathDialog::Open)),
    ("Save project", Action::Save),
    ("Save project as…", Action::Dialog(PathDialog::SaveAs)),
    ("Undo", Action::Undo),
    ("Redo", Action::Redo),
    ("Send to OxyBrush", Action::SendToOxyBrush),
    (
        "Import OxyBrush file (.oxb)…",
        Action::Dialog(PathDialog::ImportOxb),
    ),
    ("Export glTF (.glb)…", Action::Dialog(PathDialog::Export)),
    ("Frame full body", Action::FrameBody),
    ("Frame head", Action::FrameHead),
    ("Toggle skeleton", Action::Skeleton),
    ("Mirror pose", Action::MirrorPose),
    ("Open wardrobe", Action::Wardrobe),
    ("Morph workspace", Action::Workspace(RightMode::Morph)),
    ("Face workspace", Action::Workspace(RightMode::Face)),
    ("Material workspace", Action::Workspace(RightMode::Material)),
    ("Pose workspace", Action::Workspace(RightMode::Pose)),
    ("Export workspace", Action::Workspace(RightMode::Export)),
];

impl Action {
    fn enabled(self, ed: &Editor) -> bool {
        match self {
            Self::Undo => ed.session().history.undo_label().is_some(),
            Self::Redo => ed.session().history.redo_label().is_some(),
            Self::Skeleton | Self::MirrorPose => ed.asset.rig.is_some(),
            _ => true,
        }
    }

    fn run(self, ed: &mut Editor, state: &mut UiState, orbit: &mut Orbit, height: f32) {
        match self {
            Self::New => ed.request(After::New),
            Self::Dialog(kind) => ui::request_dialog(ed, kind),
            Self::Save => ed.save_or_ask(),
            Self::Undo => ed.undo(),
            Self::Redo => ed.redo(),
            Self::SendToOxyBrush => ed.send_to_oxybrush(),
            Self::FrameBody => *orbit = Orbit::full_body(height),
            Self::FrameHead => *orbit = Orbit::head(height),
            Self::Skeleton => ed.show_skeleton = !ed.show_skeleton,
            Self::MirrorPose => ed.mirror_pose(),
            Self::Wardrobe => {
                state.left_tab = LeftTab::Wardrobe;
                state.shelf_collapsed = false;
            }
            Self::Workspace(mode) => state.right_mode = mode,
        }
    }
}

pub fn open(state: &mut UiState) {
    state.commands = Some(Palette {
        query: String::new(),
        focus_search: true,
    });
}

pub fn shortcut(ctx: &egui::Context, state: &mut UiState) {
    if ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::K)) {
        open(state);
    }
}

fn matches(label: &str, query: &str) -> bool {
    let label = label.to_ascii_lowercase();
    query.split_whitespace().all(|word| label.contains(word))
}

pub fn show(
    ctx: &egui::Context,
    ed: &mut Editor,
    state: &mut UiState,
    orbit: &mut Orbit,
    height: f32,
) {
    let Some(palette) = state.commands.as_mut() else {
        return;
    };
    let modal = egui::Modal::new(egui::Id::new("find_command")).show(ctx, |ui| {
        let width = (ctx.viewport_rect().width() - 44.0).clamp(200.0, 380.0);
        ui.set_width(width);
        ui.heading(egui::RichText::new("Find command").color(crate::theme::TEXT));
        let input = ui.add(
            egui::TextEdit::singleline(&mut palette.query)
                .hint_text("Search commands…")
                .desired_width(width),
        );
        if std::mem::take(&mut palette.focus_search) {
            input.request_focus();
        }
        let enter =
            (input.has_focus() || input.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
        let query = palette.query.to_ascii_lowercase();
        let found: Vec<_> = COMMANDS
            .iter()
            .copied()
            .filter(|(label, _)| matches(label, &query))
            .collect();
        if found.is_empty() {
            ui.weak("No matching commands.");
            return None;
        }
        let mut chosen = enter
            .then(|| {
                found
                    .iter()
                    .find(|(_, action)| action.enabled(ed))
                    .map(|(_, action)| *action)
            })
            .flatten();
        egui::ScrollArea::vertical()
            .max_height(300.0)
            .show(ui, |ui| {
                for (label, action) in found {
                    if ui
                        .add_enabled(action.enabled(ed), egui::Button::new(label).frame(false))
                        .clicked()
                    {
                        chosen = Some(action);
                    }
                }
            });
        chosen
    });
    if let Some(action) = modal.inner {
        state.commands = None;
        action.run(ed, state, orbit, height);
    } else if modal.should_close() {
        state.commands = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_command_matches_words_in_any_order() {
        assert!(matches("Send to OxyBrush", "oxybrush send"));
        assert!(!matches("Open project…", "open wardrobe"));
        assert!(matches("Face workspace", ""));
    }
}
