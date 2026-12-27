//! Searchable access to common workspace, project, and viewport commands.

use bevy_egui::egui::{self, Key, Modifiers};

use crate::{
    bridge::BrushChannel,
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
    selection: Option<usize>,
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    New,
    Dialog(PathDialog),
    Save,
    Undo,
    Redo,
    SendToOxyBrush(BrushChannel),
    CaptureShape,
    SavePose,
    SavedPoses,
    FrameBody,
    FrameHead,
    Skeleton,
    MirrorPose,
    Wardrobe,
    Inspector,
    Shelf,
    Workspace(RightMode),
    #[cfg(target_os = "macos")]
    ToggleGnm,
}

const COMMANDS: &[(&str, Action)] = &[
    ("New project", Action::New),
    ("Open project or avatar…", Action::Dialog(PathDialog::Open)),
    ("Save project", Action::Save),
    ("Save project as…", Action::Dialog(PathDialog::SaveAs)),
    ("Undo", Action::Undo),
    ("Redo", Action::Redo),
    (
        "Send to OxyBrush",
        Action::SendToOxyBrush(BrushChannel::Stable),
    ),
    (
        "Send to OxyBrush Beta",
        Action::SendToOxyBrush(BrushChannel::Beta),
    ),
    ("Capture shape as morph…", Action::CaptureShape),
    (
        "Import OxyBrush file (.oxb)…",
        Action::Dialog(PathDialog::ImportOxb),
    ),
    ("Export glTF (.glb)…", Action::Dialog(PathDialog::Export)),
    ("Frame full body", Action::FrameBody),
    ("Frame head", Action::FrameHead),
    ("Toggle skeleton", Action::Skeleton),
    ("Mirror pose", Action::MirrorPose),
    ("Save pose…", Action::SavePose),
    ("Show saved poses", Action::SavedPoses),
    ("Open wardrobe", Action::Wardrobe),
    ("Toggle inspector", Action::Inspector),
    ("Toggle shelf", Action::Shelf),
    ("GNM workspace", Action::Workspace(RightMode::Gnm)),
    ("Morph workspace", Action::Workspace(RightMode::Morph)),
    ("Face workspace", Action::Workspace(RightMode::Face)),
    ("Material workspace", Action::Workspace(RightMode::Material)),
    ("Pose workspace", Action::Workspace(RightMode::Pose)),
    ("Export workspace", Action::Workspace(RightMode::Export)),
];

impl Action {
    pub(crate) fn enabled(self, ed: &Editor) -> bool {
        match self {
            Self::Workspace(m) => {
                RightMode::visible(ed.session().gnm_enabled, ed.gnm.active()).any(|x| x == m)
            }
            Self::Wardrobe
            | Self::CaptureShape
            | Self::SendToOxyBrush(_)
            | Self::Dialog(PathDialog::ImportOxb) => !ed.gnm.active(),
            Self::Undo => ed.session().history.undo_label().is_some(),
            Self::Redo => ed.session().history.redo_label().is_some(),
            Self::Skeleton | Self::MirrorPose | Self::SavePose | Self::SavedPoses => {
                ed.asset.rig.is_some()
            }
            _ => true,
        }
    }

    pub(crate) fn run(self, ed: &mut Editor, state: &mut UiState, orbit: &mut Orbit, height: f32) {
        if !self.enabled(ed) {
            return;
        }
        match self {
            #[cfg(target_os = "macos")]
            Self::ToggleGnm => ed.toggle_gnm(state),
            Self::New => ed.request(After::New),
            Self::Dialog(kind) => ui::request_dialog(ed, kind),
            Self::Save => ed.save_or_ask(),
            Self::Undo => ed.undo(),
            Self::Redo => ed.redo(),
            Self::SendToOxyBrush(channel) => ed.send_to_oxybrush(channel),
            Self::CaptureShape => {
                state.name_dialog = Some(ui::NameDialog::new(ui::NameKind::Morph))
            }
            Self::SavePose => state.name_dialog = Some(ui::NameDialog::new(ui::NameKind::Pose)),
            Self::SavedPoses => {
                state.right_mode = RightMode::Pose;
                state.saved_poses = true;
                state.inspector_collapsed = false;
            }
            Self::FrameBody => *orbit = Orbit::frame(ed, height, false),
            Self::FrameHead => *orbit = Orbit::frame(ed, height, true),
            Self::Skeleton => ed.show_skeleton = !ed.show_skeleton,
            Self::MirrorPose => ed.mirror_pose(),
            Self::Wardrobe => {
                state.left_tab = LeftTab::Wardrobe;
                state.shelf_collapsed = false;
            }
            Self::Inspector => state.inspector_collapsed = !state.inspector_collapsed,
            Self::Shelf => state.shelf_collapsed = !state.shelf_collapsed,
            Self::Workspace(mode) => state.right_mode = mode,
        }
    }
}

pub fn open(state: &mut UiState) {
    state.commands = Some(Palette {
        query: String::new(),
        focus_search: true,
        selection: None,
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

/// Move among enabled rows, wrapping at the ends.
fn selection(enabled: &[usize], current: Option<usize>, step: i8) -> Option<usize> {
    if enabled.is_empty() {
        return None;
    }
    let position = current.and_then(|row| enabled.iter().position(|&i| i == row));
    let index = match (position, step) {
        (Some(i), -1) => i.checked_sub(1).unwrap_or(enabled.len() - 1),
        (Some(i), 1) => (i + 1) % enabled.len(),
        (Some(i), _) => i,
        (None, -1) => enabled.len() - 1,
        (None, _) => 0,
    };
    Some(enabled[index])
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
        let search_id = ui.make_persistent_id("search");
        let focused = ui.memory(|memory| memory.has_focus(search_id));
        let step = if focused {
            ui.input_mut(|input| {
                if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    1
                } else if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    -1
                } else {
                    0
                }
            })
        } else {
            0
        };
        let input = ui.add(
            egui::TextEdit::singleline(&mut palette.query)
                .id(search_id)
                .hint_text("Search commands…")
                .desired_width(width),
        );
        if input.changed() {
            palette.selection = None;
        }
        if std::mem::take(&mut palette.focus_search) {
            input.request_focus();
        }
        let enter =
            (input.has_focus() || input.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
        let query = palette.query.to_ascii_lowercase();
        let found: Vec<_> = COMMANDS
            .iter()
            .copied()
            .filter(|(_, a)| !matches!(a, Action::Workspace(_)) || a.enabled(ed))
            .filter(|(label, _)| matches(label, &query))
            .collect();
        if found.is_empty() {
            ui.weak("No matching commands.");
            return None;
        }
        let enabled: Vec<_> = found
            .iter()
            .enumerate()
            .filter_map(|(row, (_, action))| action.enabled(ed).then_some(row))
            .collect();
        palette.selection = selection(&enabled, palette.selection, step);
        let mut chosen = if enter {
            palette.selection.map(|row| found[row].1)
        } else {
            None
        };
        egui::ScrollArea::vertical()
            .max_height((ctx.viewport_rect().height() - 126.0).clamp(72.0, 300.0))
            .show(ui, |ui| {
                for (row, (label, action)) in found.into_iter().enumerate() {
                    let active = palette.selection == Some(row);
                    let response = ui.add_enabled(
                        action.enabled(ed),
                        egui::Button::selectable(active, label)
                            .min_size(egui::vec2(ui.available_width(), 22.0)),
                    );
                    if active && (step != 0 || input.changed()) {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        chosen = Some(action);
                    }
                }
            });
        ui.weak("↑ ↓ Select    Enter Run    Esc Close");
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
    fn keyboard_selection_skips_disabled_rows_and_wraps() {
        let enabled = [0, 2, 5];
        assert_eq!(selection(&enabled, None, 0), Some(0));
        assert_eq!(selection(&enabled, Some(0), 1), Some(2));
        assert_eq!(selection(&enabled, Some(5), 1), Some(0));
        assert_eq!(selection(&enabled, Some(0), -1), Some(5));
        assert_eq!(selection(&enabled, Some(3), 0), Some(0));
        assert_eq!(selection(&[], Some(0), 1), None);
    }

    #[test]
    fn find_command_matches_words_in_any_order() {
        assert!(matches("Send to OxyBrush", "oxybrush send"));
        assert!(!matches("Open project…", "open wardrobe"));
        assert!(matches("Face workspace", ""));
    }
}
