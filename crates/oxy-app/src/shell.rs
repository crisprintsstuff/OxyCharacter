//! Editor chrome for the Oxy family layout.
//!
//! Feature widgets stay in [`crate::ui`]: shelf pages ([`crate::ui::draw_shelf`]),
//! morph lists and sliders, material sections, pose and export controls, and
//! the file / OxyBrush dialogs. This file only places them.
//!
//! To add a shelf page (clothing, for example): extend [`crate::ui::LeftTab`]
//! and the match in [`crate::ui::draw_shelf`], then add a rail button in
//! [`rail`]. To add a mode, extend [`crate::ui::RightMode`] and the matches
//! in [`mode_switch`], [`tool_options`] and [`right_stack`].

use bevy::{ecs::system::NonSendMarker, prelude::*, window::PrimaryWindow};
use bevy_egui::{egui, EguiContexts};
use egui::{Color32, Margin, RichText, Stroke};

use crate::bridge::BrushChannel;
use crate::commands;
#[cfg(not(target_os = "macos"))]
use crate::document::After;
use crate::document::PathDialog;
use crate::editor::Editor;
use crate::scene::{CharacterHeight, Orbit, ViewportRect};
use crate::theme::{self, Icon, ACCENT, BAR, BORDER, CANVAS, RAIL, TEXT, TEXT_DIM, TOOL_BAR};
use crate::ui::{self, LeftTab, MaterialSection, RightMode, UiState};

#[allow(clippy::too_many_arguments)]
pub fn ui_system(
    // The native file picker uses AppKit and Winit's main-thread windows.
    _main_thread: NonSendMarker,
    #[cfg(target_os = "macos")] primary_window: Query<Entity, With<PrimaryWindow>>,
    #[cfg(not(target_os = "macos"))] mut primary_window: Query<
        (Entity, &mut Window),
        With<PrimaryWindow>,
    >,
    #[cfg(target_os = "macos")] proxy: Res<bevy::winit::EventLoopProxyWrapper>,
    mut contexts: EguiContexts,
    mut editor: ResMut<Editor>,
    mut state: ResMut<UiState>,
    mut rect_res: ResMut<ViewportRect>,
    mut orbit: ResMut<Orbit>,
    height: Res<CharacterHeight>,
    time: Res<Time>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    if !state.styled {
        theme::install(&ctx);
        state.styled = true;
    }
    let mut root = egui::Ui::new(
        ctx.clone(),
        "root".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    let ed = &mut *editor;
    ed.poll_avatar_import();
    ed.poll_gnm();
    if state.base_revision != ed.base_revision {
        state.base_revision = ed.base_revision;
        if ed.gnm.active() {
            state.right_mode = if ed.session().gnm_enabled {
                RightMode::Gnm
            } else {
                RightMode::Export
            };
            state.inspector_collapsed = false;
        } else if ed.session().has_embedded_base() {
            state.right_mode = RightMode::Pose;
            if state.left_tab == LeftTab::Presets {
                state.left_tab = LeftTab::Skin;
            }
            state.inspector_collapsed = false;
        } else {
            state.right_mode = RightMode::Morph;
        }
        state.quick_morph = None;
        state.reset_bone_picker();
        state.accessory_focus = None;
        state.wardrobe_focus = None;
        let (lo, hi) = oxy_io::makehuman::bounds(&ed.asset.mesh.base.positions);
        *orbit = Orbit::frame(ed, hi.y - lo.y, false);
    }
    let loading_avatar = ed.session().avatar_import_running() || ed.gnm.loading();
    let previous_hover = ed.hovered.take();
    if !loading_avatar && state.name_dialog.is_none() && state.delete_pose.is_none() {
        commands::shortcut(&ctx, &mut state);
        if state.commands.is_none() {
            ui::shortcuts(&ctx, ed);
        }
    }
    #[cfg(target_os = "macos")]
    let parent = {
        crate::native_menu::service(&proxy, ed, &mut state, &mut orbit, height.0);
        primary_window.single().ok()
    };
    #[cfg(not(target_os = "macos"))]
    let parent = primary_window
        .single_mut()
        .ok()
        .map(|(entity, mut window)| {
            let maximized = bevy::winit::WINIT_WINDOWS.with_borrow(|windows| {
                windows
                    .get_window(entity)
                    .is_some_and(|window| window.is_maximized())
            });
            top_bar(
                &mut root,
                ed,
                &mut state,
                &mut orbit,
                height.0,
                &mut window,
                maximized,
            );
            crate::title_bar::resize_edges(&ctx, &mut window, maximized);
            entity
        });
    workspace_bar(&mut root, ed, &mut state);
    tool_options(&mut root, ed, &mut state, &mut orbit, height.0);
    status_bar(&mut root, ed, &state, height.0, &time);
    if !ed.gnm.active() && !state.shelf_collapsed {
        shelf(&mut root, ed, &mut state);
    }
    if !ed.gnm.active() {
        rail(&mut root, ed, &mut state, &mut orbit, height.0);
    }
    if !state.inspector_collapsed {
        right_stack(&mut root, ed, &mut state);
    }
    let viewport = viewport(&mut root, &orbit);
    rect_res.min = bevy::math::Vec2::new(viewport.min.x, viewport.min.y);
    rect_res.max = bevy::math::Vec2::new(viewport.max.x, viewport.max.y);

    ui::bridge_windows(&ctx, ed);
    ui::document_windows(&ctx, ed);
    crate::plugins::window(&ctx, &mut state.plugins);
    ui::service_dialogs(&ctx, ed, &mut state, parent);
    commands::show(&ctx, ed, &mut state, &mut orbit, height.0);
    ui::name_dialog(&ctx, ed, &mut state);
    ui::delete_pose_dialog(&ctx, ed, &mut state);
    help_window(&ctx, &mut state.help_open);
    about_window(&ctx, ed, &mut state.about_open);

    if ed.session().avatar_import_running() {
        egui::Modal::new("opening-avatar".into()).show(&ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Opening Character Creator avatar…");
            });
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    if ed.gnm.loading() {
        egui::Modal::new("gnm-loading".into()).show(&ctx, |ui| {
            ui.spinner();
            ui.label("Reading local model…");
            if ui.button("Cancel").clicked() {
                ed.gnm.cancel();
            }
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
    state.pointer_busy = ed.gnm.loading()
        || ed.session().avatar_import_running()
        || state.commands.is_some()
        || state.name_dialog.is_some()
        || state.delete_pose.is_some()
        || ctx.egui_is_using_pointer();
    if ed.hovered.is_none() {
        ed.hovered = ed.pinned_hover.clone();
    }
    if let Some(id) = ed
        .hovered
        .as_ref()
        .filter(|id| state.quick_morph.as_ref() != Some(*id) && !egui::Popup::is_any_open(&ctx))
    {
        state.quick_morph = Some(id.clone());
    }
    if ed.hovered != previous_hover {
        ed.highlight_dirty = true;
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn top_bar(
    root: &mut egui::Ui,
    ed: &mut Editor,
    state: &mut UiState,
    orbit: &mut Orbit,
    height: f32,
    window: &mut Window,
    maximized: bool,
) {
    egui::Panel::top("menu")
        .show_separator_line(false)
        .frame(theme::bar_frame(BAR).inner_margin(Margin::symmetric(8, 2)))
        .show(root, |ui| {
            let (full, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 27.0), egui::Sense::empty());
            let wide = full.width() >= 820.0;
            let menu_width = if wide { 402.0 } else { 74.0 };
            let left = egui::Rect::from_min_size(full.min, egui::vec2(menu_width, full.height()));
            let right =
                egui::Rect::from_min_max(egui::pos2(full.right() - 312.0, full.top()), full.max);
            let mut right_ui = row_ui(ui, right, egui::Layout::right_to_left(egui::Align::Center));
            if crate::title_bar::buttons(&mut right_ui, window, maximized) {
                ed.request(After::Quit);
            }
            find_command(&mut right_ui, state);
            let mut left_ui = row_ui(ui, left, egui::Layout::left_to_right(egui::Align::Center));
            if wide {
                egui::MenuBar::new().ui(&mut left_ui, |ui| menus(ui, ed, state, orbit, height));
            } else {
                egui::containers::menu::MenuButton::new("Menu").ui(&mut left_ui, |ui| {
                    menus(ui, ed, state, orbit, height);
                });
            }
            let title_area = egui::Rect::from_min_max(
                egui::pos2(left.right() + 4.0, full.top()),
                egui::pos2(right.left() - 4.0, full.bottom()),
            );
            let dirty = ed.has_unsaved_changes();
            let title = ed.session().title(dirty);
            crate::title_bar::title(ui, title_area, &title, window, maximized);
            hairline(ui, BORDER);
        });
}

fn find_command(ui: &mut egui::Ui, state: &mut UiState) {
    if ui
        .add(egui::Button::new("Find command").shortcut_text(commands::SHORTCUT))
        .on_hover_text("Search OxyCharacter commands and workspaces")
        .clicked()
    {
        commands::open(state);
    }
}

fn split_bar(full: egui::Rect, split: f32) -> (egui::Rect, egui::Rect) {
    (
        egui::Rect::from_min_max(full.min, egui::pos2(split - 6.0, full.max.y)),
        egui::Rect::from_min_max(egui::pos2(split, full.min.y), full.max),
    )
}

fn row_ui(ui: &mut egui::Ui, rect: egui::Rect, layout: egui::Layout) -> egui::Ui {
    ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout))
}

fn workspace_bar(root: &mut egui::Ui, ed: &mut Editor, state: &mut UiState) {
    egui::Panel::top("workspaces")
        .show_separator_line(false)
        .frame(theme::bar_frame(BAR).inner_margin(Margin::symmetric(8, 2)))
        .show(root, |ui| {
            let (full, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::empty());
            let (left, right) = split_bar(full, full.left() + 240.0);
            let mut tools = row_ui(ui, left, egui::Layout::left_to_right(egui::Align::Center));
            history_tools(&mut tools, ed);
            #[cfg(target_os = "macos")]
            find_command(&mut tools, state);
            let mut workspace = row_ui(ui, right, egui::Layout::right_to_left(egui::Align::Center));
            mode_switch(&mut workspace, ed, state);
            hairline(ui, BORDER);
        });
}

fn panel_tools(ui: &mut egui::Ui, ed: &mut Editor, state: &mut UiState) {
    if theme::chip(ui, "Inspector", !state.inspector_collapsed, true)
        .on_hover_text("Show or hide the workspace inspector")
        .clicked()
    {
        state.inspector_collapsed = !state.inspector_collapsed;
    }
    if ed.gnm.active() {
        return;
    }
    if theme::chip(ui, "Shelf", !state.shelf_collapsed, true)
        .on_hover_text("Show or hide the character shelf")
        .clicked()
    {
        state.shelf_collapsed = !state.shelf_collapsed;
    }
    if theme::icon_button(ui, Icon::Send, "Send to OxyBrush", false, true).clicked() {
        ed.send_to_oxybrush(BrushChannel::Stable);
    }
    if theme::icon_button(
        ui,
        Icon::Import,
        "Import an OxyBrush project (.oxb)",
        false,
        true,
    )
    .clicked()
    {
        ui::request_dialog(ed, PathDialog::ImportOxb);
    }
}

fn history_tools(ui: &mut egui::Ui, ed: &mut Editor) {
    let can_redo = ed.session().history.redo_label().is_some();
    let can_undo = ed.session().history.undo_label().is_some();
    let redo_tip = ed
        .session()
        .history
        .redo_label()
        .map_or_else(|| "Redo".to_string(), |l| format!("Redo {l}"));
    let undo_tip = ed
        .session()
        .history
        .undo_label()
        .map_or_else(|| "Undo".to_string(), |l| format!("Undo {l}"));
    if theme::icon_button(ui, Icon::Undo, undo_tip, false, can_undo).clicked() {
        ed.undo();
    }
    if theme::icon_button(ui, Icon::Redo, redo_tip, false, can_redo).clicked() {
        ed.redo();
    }
}

#[cfg(not(target_os = "macos"))]
fn menus(ui: &mut egui::Ui, ed: &mut Editor, state: &mut UiState, orbit: &mut Orbit, height: f32) {
    file_menu(ui, ed);
    edit_menu(ui, ed);
    mode_menu(ui, ed, state);
    window_menu(ui, ed, state);
    viewport_menu(ui, ed, orbit, height);
    let user_dir = ed.session.as_ref().map(|s| s.user_dir.clone());
    if !ed.gnm.active() {
        crate::plugins::menu(ui, &mut state.plugins, user_dir.as_deref());
    }
    help_menu(ui, state);
}

#[cfg(not(target_os = "macos"))]
fn file_menu(ui: &mut egui::Ui, ed: &mut Editor) {
    egui::containers::menu::MenuButton::new("File").ui(ui, |ui| {
        if ui
            .add(egui::Button::new("New").shortcut_text("Ctrl+N"))
            .clicked()
        {
            ed.request(After::New);
        }
        if ui
            .add(egui::Button::new("Open…").shortcut_text("Ctrl+O"))
            .clicked()
        {
            ui.close();
            ui::request_dialog(ed, PathDialog::Open);
        }
        let recent = ed.session().recent.clone();
        ui.add_enabled_ui(!recent.is_empty(), |ui| {
            egui::containers::menu::MenuButton::new("Open recent").ui(ui, |ui| {
                for p in recent {
                    if ui.button(p.display().to_string()).clicked() {
                        ed.request(After::Open(p));
                    }
                }
            });
        });
        if ui
            .add(egui::Button::new("Save").shortcut_text("Ctrl+S"))
            .clicked()
        {
            ui.close();
            ed.save_or_ask();
        }
        if ui
            .add(egui::Button::new("Save as…").shortcut_text("Ctrl+Shift+S"))
            .clicked()
        {
            ui.close();
            ui::request_dialog(ed, PathDialog::SaveAs);
        }
        ui.separator();
        if !ed.gnm.active() {
            if ui.button("Send to OxyBrush").clicked() {
                ed.send_to_oxybrush(BrushChannel::Stable);
            }
            if ui.button("Send to OxyBrush Beta").clicked() {
                ed.send_to_oxybrush(BrushChannel::Beta);
            }
            if ui.button("Import OxyBrush file (.oxb)…").clicked() {
                ui.close();
                ui::request_dialog(ed, PathDialog::ImportOxb);
            }
            ui.separator();
        }
        if ui.button("Export glTF (.glb)…").clicked() {
            ui.close();
            ui::request_dialog(ed, PathDialog::Export);
        }
        ui.separator();
        if ui.button("Quit").clicked() {
            ed.request(After::Quit);
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn edit_menu(ui: &mut egui::Ui, ed: &mut Editor) {
    egui::containers::menu::MenuButton::new("Edit").ui(ui, |ui| {
        let undo = ed
            .session()
            .history
            .undo_label()
            .map(|l| format!("Undo {l}"));
        let redo = ed
            .session()
            .history
            .redo_label()
            .map(|l| format!("Redo {l}"));
        if ui
            .add_enabled(
                undo.is_some(),
                egui::Button::new(undo.unwrap_or_else(|| "Undo".into())).shortcut_text("Ctrl+Z"),
            )
            .clicked()
        {
            ed.undo();
        }
        if ui
            .add_enabled(
                redo.is_some(),
                egui::Button::new(redo.unwrap_or_else(|| "Redo".into()))
                    .shortcut_text("Ctrl+Shift+Z"),
            )
            .clicked()
        {
            ed.redo();
        }
        ui.separator();
        if ed.gnm.active() {
            return;
        }
        if ui.button("Reset all morphs").clicked() {
            ed.reset_all();
        }
        if ui.button("Randomize").clicked() {
            ed.randomize();
        }
        ui.checkbox(&mut ed.symmetry, "Symmetric editing");
        ui.checkbox(&mut ed.modified_only, "Show modified only");
    });
}

#[cfg(not(target_os = "macos"))]
fn mode_menu(ui: &mut egui::Ui, ed: &mut Editor, state: &mut UiState) {
    egui::containers::menu::MenuButton::new("Mode").ui(ui, |ui| {
        for mode in RightMode::visible(ed.session().gnm_enabled, ed.gnm.active()) {
            if ui
                .selectable_label(state.right_mode == mode, mode.label())
                .clicked()
            {
                state.right_mode = mode;
            }
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn window_menu(ui: &mut egui::Ui, ed: &mut Editor, state: &mut UiState) {
    egui::containers::menu::MenuButton::new("Window").ui(ui, |ui| {
        let mut on = ed.session().gnm_enabled;
        if ui.checkbox(&mut on, "GNM workspace").changed() {
            ed.toggle_gnm(state);
        }
        let mut shown = !state.shelf_collapsed;
        if ui.checkbox(&mut shown, "Shelf").changed() {
            state.shelf_collapsed = !shown;
        }
        let mut shown = !state.inspector_collapsed;
        if ui.checkbox(&mut shown, "Inspector").changed() {
            state.inspector_collapsed = !shown;
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn viewport_menu(ui: &mut egui::Ui, ed: &mut Editor, orbit: &mut Orbit, height: f32) {
    egui::containers::menu::MenuButton::new("Viewport").ui(ui, |ui| {
        if ui.button("Frame full body").clicked() {
            *orbit = Orbit::frame(ed, height, false);
        }
        if ui.button("Frame head").clicked() {
            *orbit = Orbit::frame(ed, height, true);
        }
        ui.add_enabled_ui(ed.asset.rig.is_some(), |ui| {
            ui.checkbox(&mut ed.show_skeleton, "Show skeleton");
        });
        ui.separator();
        ui.label(RichText::new("LMB orbit").size(11.0).color(TEXT_DIM));
        ui.label(RichText::new("RMB or MMB pan").size(11.0).color(TEXT_DIM));
        ui.label(RichText::new("Wheel zoom").size(11.0).color(TEXT_DIM));
    });
}

#[cfg(not(target_os = "macos"))]
fn help_menu(ui: &mut egui::Ui, state: &mut UiState) {
    egui::containers::menu::MenuButton::new("Help").ui(ui, |ui| {
        if ui.button("Keyboard shortcuts").clicked() {
            state.help_open = true;
        }
        if ui.button("About OxyCharacter").clicked() {
            state.about_open = true;
        }
    });
}

fn mode_switch(ui: &mut egui::Ui, ed: &mut Editor, state: &mut UiState) {
    ui.spacing_mut().item_spacing.x = 4.0;
    let required = RightMode::visible(ed.session().gnm_enabled, ed.gnm.active()).count() as f32
        * (theme::WORKSPACE_TAB_WIDTH + 4.0)
        - 4.0;
    if ui.available_width() < required {
        egui::ComboBox::from_id_salt("compact_workspace")
            .selected_text(state.right_mode.label())
            .width(ui.available_width().min(145.0))
            .show_ui(ui, |ui| {
                for mode in RightMode::visible(ed.session().gnm_enabled, ed.gnm.active()) {
                    ui.selectable_value(&mut state.right_mode, mode, mode.label());
                }
            })
            .response
            .on_hover_text("Switch workspace");
        return;
    }
    for mode in RightMode::visible(ed.session().gnm_enabled, ed.gnm.active()).rev() {
        let icon = match mode {
            RightMode::Gnm => Icon::Head,
            RightMode::Morph => Icon::Preset,
            RightMode::Face => Icon::Head,
            RightMode::Material => Icon::Skin,
            RightMode::Pose => Icon::Bone,
            RightMode::Export => Icon::Send,
        };
        if theme::workspace_tab(ui, mode.label(), icon, state.right_mode == mode).clicked() {
            state.right_mode = mode;
        }
    }
}

fn tool_options(
    root: &mut egui::Ui,
    ed: &mut Editor,
    state: &mut UiState,
    orbit: &mut Orbit,
    height: f32,
) {
    egui::Panel::top("tools")
        .show_separator_line(false)
        .frame(theme::bar_frame(TOOL_BAR))
        .show(root, |ui| {
            ui.horizontal_top(|ui| {
                let workspace_width = (ui.available_width() - 222.0).max(175.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(workspace_width, 24.0),
                    egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        match state.right_mode {
                            RightMode::Gnm => crate::gnm::tools(ui, ed),
                            RightMode::Morph => morph_tools(ui, ed, state),
                            RightMode::Material => material_tools(ui, ed),
                            RightMode::Pose => pose_tools(ui, ed, state, orbit, height),
                            RightMode::Face => face_tools(ui, ed, orbit, height),
                            RightMode::Export => export_tools(ui, ed),
                        }
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    panel_tools(ui, ed, state)
                });
            });
            hairline(ui, BORDER);
        });
}

fn morph_tools(ui: &mut egui::Ui, ed: &mut Editor, state: &mut UiState) {
    let focus = state.quick_morph.as_deref();
    theme::search_field(ui, &mut ed.search, "Search morphs…", 174.0);
    ui.separator();
    if theme::chip(ui, "Mirror X", ed.symmetry, true).clicked() {
        ed.symmetry = !ed.symmetry;
    }
    ui.separator();
    if theme::chip(ui, "Modified", ed.modified_only, true).clicked() {
        ed.modified_only = !ed.modified_only;
    }
    ui.separator();
    ui.add_enabled_ui(
        focus.is_some_and(|id| ed.asset.catalog.param(id).is_some()),
        |ui| {
            let (button, _) = egui::containers::menu::MenuButton::new("Quick adjust")
                .config(
                    egui::containers::menu::MenuConfig::default()
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
                )
                .ui(ui, |ui| {
                    if let Some(id) = focus {
                        ui.horizontal(|ui| ui::compact_param(ui, ed, id));
                    }
                });
            button.on_hover_text("Adjust the last morph you pointed at");
        },
    );
    ui.separator();
    if ui.button("Reset group").clicked() {
        let (t, s) = ed.selected.clone();
        ed.reset_group(&t, &s);
    }
    if ui
        .button("Capture shape…")
        .on_hover_text("Save the current shape to your morph library")
        .clicked()
    {
        state.name_dialog = Some(ui::NameDialog::new(ui::NameKind::Morph));
    }
}

fn material_tools(ui: &mut egui::Ui, ed: &mut Editor) {
    labeled_unit(ui, "Variation", &mut ed.material.skin.variation, 0.0..=1.0);
    labeled_unit(ui, "Detail", &mut ed.material.skin.detail, 0.0..=1.0);
    labeled_unit(
        ui,
        "Roughness",
        &mut ed.material.skin.roughness,
        0.25..=0.85,
    );
    if ui
        .button("New pattern")
        .on_hover_text("Re-seed the procedural variation")
        .clicked()
    {
        let seed = ed.material.skin.seed.wrapping_add(1);
        ed.material.skin.seed = seed;
    }
}

fn pose_tools(
    ui: &mut egui::Ui,
    ed: &mut Editor,
    state: &mut UiState,
    orbit: &mut Orbit,
    height: f32,
) {
    if ed.session().has_embedded_base() {
        ui.label("Imported rest shape");
    } else {
        let names: Vec<&str> = oxy_rig::pose::PRESETS.iter().map(|p| p.name).collect();
        let current = names.get(ed.pose).copied().unwrap_or("Pose");
        egui::ComboBox::from_id_salt("pose-quick")
            .selected_text(current)
            .width(140.0)
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    if ui.selectable_label(ed.pose == i, *name).clicked() {
                        ed.set_pose(i);
                    }
                }
            });
    }
    if ui
        .add_enabled(ed.asset.rig.is_some(), egui::Button::new("Save pose…"))
        .clicked()
    {
        state.name_dialog = Some(ui::NameDialog::new(ui::NameKind::Pose));
    }
    ui.checkbox(&mut ed.show_skeleton, "Skeleton");
    ui.separator();
    if ui.button("Frame body").clicked() {
        *orbit = Orbit::full_body(height);
    }
    if ui.button("Frame head").clicked() {
        *orbit = Orbit::head(height);
    }
}

fn face_tools(ui: &mut egui::Ui, ed: &mut Editor, orbit: &mut Orbit, height: f32) {
    let on = ed.expression.units.len();
    ui.label(
        RichText::new(if on == 0 {
            "Neutral".to_string()
        } else {
            format!("{on} unit(s) active")
        })
        .size(11.5)
        .color(TEXT_DIM),
    );
    if ui.button("Neutral").clicked() {
        ed.set_expression(Default::default());
    }
    if ui.button("Look ahead").clicked() {
        let mut e = ed.expression.clone();
        e.gaze = [0.0, 0.0];
        ed.set_expression(e);
    }
    ui.separator();
    if ui.button("Frame head").clicked() {
        *orbit = Orbit::head(height);
    }
    if ui.button("Frame body").clicked() {
        *orbit = Orbit::full_body(height);
    }
}

fn export_tools(ui: &mut egui::Ui, ed: &mut Editor) {
    if ed.gnm.active() {
        crate::gnm::export_button(ui, ed);
        return;
    }
    ui::export_pose_controls(ui, ed);
    ui.separator();
    ui.label(RichText::new("Textures").size(11.5).color(TEXT_DIM));
    egui::ComboBox::from_id_salt("tex-size")
        .selected_text(format!("{}", ed.export.texture_size))
        .width(72.0)
        .show_ui(ui, |ui| {
            for size in [1024u32, 2048, 4096] {
                ui.selectable_value(&mut ed.export.texture_size, size, size.to_string());
            }
        });
    if ui.button("Export .glb…").clicked() {
        ui::request_dialog(ed, PathDialog::Export);
    }
}

fn labeled_unit(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) {
    ui.label(RichText::new(label).size(11.5).color(TEXT_DIM));
    ui.spacing_mut().slider_width = 88.0;
    ui.add(
        egui::Slider::new(value, range.clone())
            .show_value(false)
            .trailing_fill(true),
    );
    ui.add(
        egui::DragValue::new(value)
            .range(range)
            .speed(0.005)
            .fixed_decimals(2),
    );
}

fn status_bar(root: &mut egui::Ui, ed: &Editor, state: &UiState, height: f32, time: &Time) {
    let fps = 1.0 / time.delta_secs().max(1e-4);
    let verts = ed.asset.mesh.base.vertex_count();
    let tris = ed.asset.mesh.base.indices.len() / 3;
    let stats = format!(
        "Body · {} verts · {} tris · {:.2} m · {} morphs · {:.0} FPS",
        compact_count(verts),
        compact_count(tris),
        height,
        ed.active_targets,
        fps
    );
    let linked = !ed.bridge.watched.is_empty();
    let link_tip = match ed.bridge.watched.as_slice() {
        [] => "Choose a Send to OxyBrush command in the File menu to start a round trip.".into(),
        [(path, _)] => format!("Watching {} for saves", path.display()),
        files => format!("Watching {} projects for OxyBrush saves", files.len()),
    };
    egui::Panel::bottom("status")
        .show_separator_line(false)
        .frame(theme::bar_frame(BAR).inner_margin(Margin::symmetric(10, 3)))
        .show(root, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(RichText::new(stats).size(11.0).color(TEXT_DIM))
                    .on_hover_text(format!(
                        "LMB orbit · RMB or MMB pan · wheel zoom\nBase mesh: {} · {}",
                        ed.asset.meta.name, ed.asset.meta.license
                    ));
                let reserve = 210.0;
                let msg_w = (ui.available_width() - reserve).max(16.0);
                ui.add_sized(
                    [msg_w, 16.0],
                    egui::Label::new(RichText::new(&ed.status).size(11.0).color(TEXT_DIM))
                        .truncate(),
                )
                .on_hover_text(&ed.status);
                theme::status_dot(ui, linked);
                ui.label(
                    RichText::new(if linked { "Connected" } else { "Idle" })
                        .size(11.0)
                        .color(if linked { TEXT } else { TEXT_DIM }),
                )
                .on_hover_text(link_tip);
                ui.label(
                    RichText::new(state.right_mode.label())
                        .size(11.0)
                        .color(TEXT),
                );
            });
        });
}

fn compact_count(n: usize) -> String {
    if n >= 10_000 {
        format!("{:.1}k", n as f32 / 1000.0)
    } else {
        n.to_string()
    }
}

fn shelf(root: &mut egui::Ui, ed: &mut Editor, state: &mut UiState) {
    let viewport_room = root.available_height();
    let max_height = (viewport_room * 0.46).clamp(0.0, 320.0);
    egui::Panel::bottom("shelf")
        .resizable(true)
        .default_size(theme::SHELF_HEIGHT.min(max_height))
        .size_range(150.0_f32.min(max_height)..=max_height)
        .show_separator_line(false)
        .frame(
            egui::Frame::NONE
                .fill(CANVAS)
                .inner_margin(Margin::symmetric(8, 6)),
        )
        .show(root, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Shelf").strong().size(12.0).color(TEXT));
                ui.add_space(8.0);
                for (label, tab) in [
                    ("Presets", LeftTab::Presets),
                    ("Skin", LeftTab::Skin),
                    ("Wardrobe", LeftTab::Wardrobe),
                    ("Accessories", LeftTab::Accessories),
                ] {
                    let n = match tab {
                        LeftTab::Accessories => ed.accessories.len(),
                        LeftTab::Wardrobe => ed.worn.iter().filter(|w| w.settings.visible).count(),
                        _ => 0,
                    };
                    let text = if n > 0 {
                        format!("{label} ({n})")
                    } else {
                        label.to_string()
                    };
                    let mut resp = theme::chip(ui, &text, state.left_tab == tab, true);
                    if tab == LeftTab::Skin {
                        resp = resp.on_hover_text(
                            "Layered skin (freckles, blush, lips, eyes) is edited in Material mode.",
                        );
                    }
                    if resp.clicked() {
                        state.left_tab = tab;
                    }
                }
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .id_salt(("shelf-body", state.left_tab))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui::draw_shelf(
                        ui,
                        ed,
                        state.left_tab,
                        &mut state.preset_filter,
                        &mut state.package_path,
                        &mut state.wardrobe_focus,
                        &mut state.accessory_focus,
                    );
                });
        });
}

fn rail(root: &mut egui::Ui, ed: &mut Editor, state: &mut UiState, orbit: &mut Orbit, height: f32) {
    egui::Panel::left("rail")
        .exact_size(theme::RAIL_WIDTH)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            egui::Frame::NONE
                .fill(RAIL)
                .inner_margin(Margin::symmetric(0, 8)),
        )
        .show(root, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("rail-tools")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        if theme::icon_button(
                            ui,
                            Icon::Preset,
                            "Body presets",
                            state.left_tab == LeftTab::Presets,
                            true,
                        )
                        .clicked()
                        {
                            state.left_tab = LeftTab::Presets;
                            state.shelf_collapsed = false;
                        }
                        if theme::icon_button(
                            ui,
                            Icon::Skin,
                            "Skin tones",
                            state.left_tab == LeftTab::Skin,
                            true,
                        )
                        .clicked()
                        {
                            state.left_tab = LeftTab::Skin;
                            state.shelf_collapsed = false;
                        }
                        let worn = ed.worn.iter().filter(|w| w.settings.visible).count();
                        let wardrobe_tip = if worn == 0 {
                            "Wardrobe".to_string()
                        } else {
                            format!("Wardrobe ({worn})")
                        };
                        if theme::icon_button(
                            ui,
                            Icon::Wardrobe,
                            wardrobe_tip,
                            state.left_tab == LeftTab::Wardrobe,
                            true,
                        )
                        .clicked()
                        {
                            state.left_tab = LeftTab::Wardrobe;
                            state.shelf_collapsed = false;
                        }
                        let tip = if ed.accessories.is_empty() {
                            "Accessories".to_string()
                        } else {
                            format!("Accessories ({})", ed.accessories.len())
                        };
                        if theme::icon_button(
                            ui,
                            Icon::Accessory,
                            tip,
                            state.left_tab == LeftTab::Accessories,
                            true,
                        )
                        .clicked()
                        {
                            state.left_tab = LeftTab::Accessories;
                            state.shelf_collapsed = false;
                        }
                        ui.separator();
                        if theme::icon_button(ui, Icon::Frame, "Frame the full body", false, true)
                            .clicked()
                        {
                            *orbit = Orbit::full_body(height);
                        }
                        if theme::icon_button(ui, Icon::Head, "Frame the head", false, true)
                            .clicked()
                        {
                            *orbit = Orbit::head(height);
                        }
                        if theme::icon_button(
                            ui,
                            Icon::Bone,
                            "Show skeleton",
                            ed.show_skeleton,
                            ed.asset.rig.is_some(),
                        )
                        .clicked()
                        {
                            ed.show_skeleton = !ed.show_skeleton;
                        }
                        if theme::icon_button(
                            ui,
                            Icon::Symmetry,
                            "Symmetric editing",
                            ed.symmetry,
                            true,
                        )
                        .clicked()
                        {
                            ed.symmetry = !ed.symmetry;
                        }
                        ui.separator();
                        if theme::icon_button(ui, Icon::Reset, "Reset all morphs", false, true)
                            .clicked()
                        {
                            ed.reset_all();
                        }
                        if theme::icon_button(
                            ui,
                            Icon::Random,
                            "Randomize the character",
                            false,
                            true,
                        )
                        .clicked()
                        {
                            ed.randomize();
                        }
                    });
                });
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [rect.right_top(), rect.right_bottom()],
                Stroke::new(1.0, BORDER),
            );
        });
}

fn right_stack(root: &mut egui::Ui, ed: &mut Editor, state: &mut UiState) {
    let max_width = (root.available_width() * 0.48).clamp(0.0, 520.0);
    egui::Panel::right("inspector")
        .resizable(true)
        .default_size(360.0_f32.min(max_width))
        .size_range(300.0_f32.min(max_width)..=max_width)
        .show_separator_line(false)
        .frame(egui::Frame::NONE.fill(CANVAS).inner_margin(Margin::same(8)))
        .show(root, |ui| {
            let avail = ui.available_height();
            if avail < 370.0 {
                egui::ScrollArea::vertical()
                    .id_salt(("compact-inspector", state.right_mode.label()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .fill(theme::PANEL)
                            .stroke(Stroke::new(1.0, BORDER))
                            .corner_radius(theme::RADIUS)
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                egui::CollapsingHeader::new("Browse")
                                    .id_salt(("compact-browse", state.right_mode.label()))
                                    .default_open(true)
                                    .show(ui, |ui| upper_card(ui, ed, state, false));
                                ui.separator();
                                lower_card(ui, ed, state, false);
                            });
                    });
                return;
            }

            let gap = theme::GAP;
            let top_h = (avail - gap) * 0.42;
            theme::card(ui, top_h, |ui| upper_card(ui, ed, state, true));
            ui.add_space(gap);
            let rest = ui.available_height();
            theme::card(ui, rest, |ui| lower_card(ui, ed, state, true));
        });
}

fn inspector_section(
    ui: &mut egui::Ui,
    section: &str,
    mode: RightMode,
    scroll: bool,
    draw: impl FnOnce(&mut egui::Ui),
) {
    if scroll {
        egui::ScrollArea::vertical()
            .id_salt((section, mode.label()))
            .auto_shrink([false, false])
            .show(ui, draw);
    } else {
        draw(ui);
    }
}

fn upper_card(ui: &mut egui::Ui, ed: &mut Editor, state: &mut UiState, scroll: bool) {
    let mode = state.right_mode;
    match mode {
        RightMode::Morph => morph_tabs(ui, ed),
        RightMode::Material => material_tabs(ui, state),
        _ => {
            let heading = if mode == RightMode::Pose {
                "Poses"
            } else {
                mode.label()
            };
            ui.label(RichText::new(heading).strong().size(12.5).color(TEXT));
        }
    }
    ui.add_space(4.0);
    inspector_section(ui, "inspector-browser", mode, scroll, |ui| match mode {
        RightMode::Gnm => crate::gnm::summary(ui, ed),
        RightMode::Export if ed.gnm.active() => crate::gnm::export_summary(ui, ed),
        RightMode::Morph => ui::morph_sub_list(ui, ed),
        RightMode::Material => ui::material_browser(ui, ed, state.material_section),
        RightMode::Face => ui::face_list(ui, ed),
        RightMode::Pose => ui::pose_list(ui, ed, state),
        RightMode::Export => ui::export_summary(ui, ed),
    });
}

fn lower_card(ui: &mut egui::Ui, ed: &mut Editor, state: &mut UiState, scroll: bool) {
    let mode = state.right_mode;
    if mode == RightMode::Export && ed.gnm.active() {
        crate::gnm::export_filter(ui, ed);
    } else {
        ui.label(RichText::new("Properties").strong().size(12.5).color(TEXT));
    }
    ui.add_space(2.0);
    if mode == RightMode::Morph {
        let title = if ed.search.trim().is_empty() {
            format!("{}  ·  {}", ed.selected.0, ed.selected.1)
        } else {
            "Search results".into()
        };
        ui.add(egui::Label::new(RichText::new(&title).size(11.5).color(TEXT_DIM)).truncate())
            .on_hover_text(title);
    }
    inspector_section(ui, "inspector-properties", mode, scroll, |ui| match mode {
        RightMode::Gnm => crate::gnm::controls(ui, ed),
        RightMode::Export if ed.gnm.active() => crate::gnm::export_controls(ui, ed),
        RightMode::Morph => ui::morph_sliders(ui, ed),
        RightMode::Material => ui::material_properties(ui, ed, state.material_section),
        RightMode::Face => ui::face_properties(ui, ed),
        RightMode::Pose => ui::pose_properties(ui, ed, state),
        RightMode::Export => ui::export_controls(ui, ed),
    });
}

fn morph_tabs(ui: &mut egui::Ui, ed: &mut Editor) {
    if !ed.search.trim().is_empty() {
        ui.label(RichText::new("Search").strong().size(12.5).color(TEXT));
        return;
    }
    let tops: Vec<String> = ed.categories.iter().map(|c| c.top.clone()).collect();
    if tops.is_empty() {
        ui.label(RichText::new("No morph categories").color(TEXT_DIM));
        return;
    }
    let labels: Vec<&str> = tops.iter().map(String::as_str).collect();
    let current = tops.iter().position(|t| t == &ed.selected.0).unwrap_or(0);
    if let Some(i) = theme::text_tabs(ui, "morph-top", &labels, current) {
        let top = tops[i].clone();
        let sub = ed
            .categories
            .iter()
            .find(|c| c.top == top)
            .and_then(|c| {
                if ed.selected.0 == top && c.subs.iter().any(|s| s == &ed.selected.1) {
                    Some(ed.selected.1.clone())
                } else {
                    c.subs.first().cloned()
                }
            })
            .unwrap_or_default();
        ed.selected = (top, sub);
    }
}

fn material_tabs(ui: &mut egui::Ui, state: &mut UiState) {
    let labels = ["Skin", "Eyes", "Bake"];
    let current = match state.material_section {
        MaterialSection::Skin => 0,
        MaterialSection::Eyes => 1,
        MaterialSection::Bake => 2,
    };
    if let Some(i) = theme::text_tabs(ui, "mat-sec", &labels, current) {
        state.material_section = match i {
            0 => MaterialSection::Skin,
            1 => MaterialSection::Eyes,
            _ => MaterialSection::Bake,
        };
    }
}

fn viewport(root: &mut egui::Ui, orbit: &Orbit) -> egui::Rect {
    let central = egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(root, |ui| {
            let rect = ui.max_rect();
            paint_vignette(ui.painter(), rect);
            paint_gizmo(ui.painter(), orbit, rect);
            rect
        });
    central.inner
}

fn paint_vignette(painter: &egui::Painter, rect: egui::Rect) {
    let depth = 110.0;
    let edge = Color32::from_black_alpha(165);
    let clear = Color32::TRANSPARENT;
    // Top
    shade(
        painter,
        egui::Rect::from_min_max(
            rect.left_top(),
            egui::pos2(rect.right(), rect.top() + depth),
        ),
        edge,
        edge,
        clear,
        clear,
    );
    // Bottom
    shade(
        painter,
        egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.bottom() - depth),
            rect.right_bottom(),
        ),
        clear,
        clear,
        edge,
        edge,
    );
    // Left
    shade(
        painter,
        egui::Rect::from_min_max(
            rect.left_top(),
            egui::pos2(rect.left() + depth, rect.bottom()),
        ),
        edge,
        clear,
        edge,
        clear,
    );
    // Right
    shade(
        painter,
        egui::Rect::from_min_max(
            egui::pos2(rect.right() - depth, rect.top()),
            rect.right_bottom(),
        ),
        clear,
        edge,
        clear,
        edge,
    );
}

fn shade(
    painter: &egui::Painter,
    rect: egui::Rect,
    tl: Color32,
    tr: Color32,
    bl: Color32,
    br: Color32,
) {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    let uv = egui::Pos2::ZERO;
    let mut mesh = egui::Mesh::default();
    mesh.vertices.extend([
        egui::epaint::Vertex {
            pos: rect.left_top(),
            uv,
            color: tl,
        },
        egui::epaint::Vertex {
            pos: rect.right_top(),
            uv,
            color: tr,
        },
        egui::epaint::Vertex {
            pos: rect.right_bottom(),
            uv,
            color: br,
        },
        egui::epaint::Vertex {
            pos: rect.left_bottom(),
            uv,
            color: bl,
        },
    ]);
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_gizmo(painter: &egui::Painter, orbit: &Orbit, rect: egui::Rect) {
    let center = rect.right_top() + egui::vec2(-46.0, 46.0);
    painter.circle_filled(center, 26.0, Color32::from_black_alpha(90));
    painter.circle_stroke(center, 26.0, Stroke::new(1.0, BORDER));
    let rot = Quat::from_euler(EulerRot::YXZ, orbit.yaw, -orbit.pitch, 0.0);
    let right = rot * Vec3::X;
    let up = rot * Vec3::Y;
    let axes = [
        (Vec3::X, Color32::from_rgb(226, 84, 74), "X"),
        (Vec3::Y, Color32::from_rgb(88, 196, 108), "Y"),
        (Vec3::Z, Color32::from_rgb(90, 150, 240), "Z"),
    ];
    let mut order = [0, 1, 2];
    let depth = |v: Vec3| v.dot(rot * Vec3::Z);
    order.sort_by(|a, b| {
        depth(axes[*a].0)
            .partial_cmp(&depth(axes[*b].0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for i in order {
        let (dir, color, label) = axes[i];
        let end = center + egui::vec2(dir.dot(right), -dir.dot(up)) * 18.0;
        painter.line_segment([center, end], Stroke::new(2.0, color));
        painter.circle_filled(end, 2.4, color);
        let delta = end - center;
        let nudge = if delta.length_sq() > 4.0 {
            delta.normalized() * 10.0
        } else {
            egui::vec2(0.0, -12.0)
        };
        painter.text(
            end + nudge,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(10.0),
            color,
        );
    }
}

fn hairline(ui: &egui::Ui, color: Color32) {
    let r = ui.max_rect();
    ui.painter()
        .line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, color));
}

fn help_window(ctx: &egui::Context, open: &mut bool) {
    if !*open {
        return;
    }
    egui::Window::new("Shortcuts")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(open)
        .show(ctx, |ui| {
            egui::Grid::new("shortcuts")
                .num_columns(2)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    for (key, action) in [
                        ("Ctrl+Z", "Undo"),
                        ("Ctrl+Shift+Z", "Redo"),
                        ("Ctrl+Y", "Redo"),
                        ("Ctrl+S", "Save"),
                        ("Ctrl+Shift+S", "Save as"),
                        ("Ctrl+O", "Open"),
                        ("Ctrl+N", "New"),
                        (commands::SHORTCUT, "Find command"),
                        ("↑ / ↓", "Select a result in Find command"),
                        ("Enter", "Run the selected command"),
                    ] {
                        let key = if cfg!(target_os = "macos") {
                            key.replace("Ctrl+", "Cmd+")
                        } else {
                            key.to_owned()
                        };
                        ui.label(RichText::new(key).color(ACCENT));
                        ui.label(action);
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
            ui.label(
                RichText::new("Double-click a slider to reset it.")
                    .size(11.0)
                    .color(TEXT_DIM),
            );
            ui.label(
                RichText::new("LMB orbit · RMB or MMB pan · wheel zoom")
                    .size(11.0)
                    .color(TEXT_DIM),
            );
        });
}

fn about_window(ctx: &egui::Context, ed: &Editor, open: &mut bool) {
    if !*open {
        return;
    }
    egui::Window::new("About OxyCharacter")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(open)
        .show(ctx, |ui| {
            let (logo, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
            theme::brand_mark(ui.painter(), logo);
            ui.label(RichText::new("OxyCharacter").strong().size(16.0));
            ui.label(
                RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).color(TEXT_DIM),
            );
            ui.add_space(6.0);
            ui.label("Parametric character editor. Shape, pose, skin and export.");
            ui.add_space(6.0);
            ui.label(RichText::new("Base mesh").strong());
            ui.label(ed.asset.meta.name.as_str());
            ui.label(RichText::new(ed.asset.meta.license.as_str()).color(TEXT_DIM));
            ui.add_space(6.0);
            ui.label(RichText::new("Interface").strong());
            ui.label(
                RichText::new("Typeface: Roboto (Apache-2.0).")
                    .size(11.5)
                    .color(TEXT_DIM),
            );
            ui.label(
                RichText::new("Icons: original geometry in the theme module.")
                    .size(11.5)
                    .color(TEXT_DIM),
            );
            ui.label(
                RichText::new("Colors and spacing live in crates/oxy-app/src/theme.rs.")
                    .size(11.5)
                    .color(TEXT_DIM),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::{IntoSystem, System};

    #[test]
    fn native_file_dialog_ui_runs_on_the_main_thread() {
        let mut system = IntoSystem::<(), (), _>::into_system(ui_system);
        system.initialize(&mut World::new());
        assert!(!system.is_send());
    }
}
