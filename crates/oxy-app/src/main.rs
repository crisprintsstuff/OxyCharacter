//! OxyCharacter editor.
//!
//! ```text
//! oxycharacter [--bundle PATH] [--set id=value ...] [--select "Top/Sub"]
//!              [--hover PARAM_ID] [--head] [--size WxH]
//!              [--import-oxb FILE.oxb [--apply-import]] [--send-oxybrush | --send-oxybrush-beta]
//!              [--gnm-rotate joint=x,y,z ...]
//!              [--pose NAME] [--skeleton] [--pose-tab] [--export-tab] [--material-tab] [--wardrobe-tab]
//!              [--face-tab] [--expression smile,mouth-open:0.4] [--gaze YAW,PITCH]
//!              [--wear tee,pants,hair] [--iris NAME] [--open FILE.oxyc] [--run-plugin FILE.py]
//!              [--save-as FILE.oxyc] [--close]
//!              [--dialog open|save|export|import]
//!              [--screenshot out.png [--frames N]]
//! ```

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod bridge;
mod clothing;
mod commands;
mod document;
mod editor;
mod file_dialog;
mod gnm;
#[cfg(test)]
#[path = "../../oxy-io/tests/support/gnm.rs"]
mod gnm_fixture;
mod look;
#[cfg(target_os = "macos")]
mod native_menu;
mod plugins;
mod scene;
mod shell;
mod theme;
#[cfg(not(target_os = "macos"))]
mod title_bar;
mod ui;
mod viewport_pose;
mod wardrobe_ui;

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::PathBuf;
use std::process::ExitCode;

use bevy::{
    prelude::*,
    render::view::screenshot::{save_to_disk, Screenshot},
    window::WindowResolution,
};
use bevy_egui::{EguiPlugin, EguiPrimaryContextPass};

use bridge::BrushChannel;
use document::PathDialog;
use editor::Editor;
use scene::{CharacterHeight, Orbit, ViewportRect};
use ui::UiState;

#[derive(Default)]
struct Args {
    bundle: Option<PathBuf>,
    sets: Vec<(String, f32)>,
    select: Option<(String, String)>,
    hover: Option<String>,
    head: bool,
    size: (u32, u32),
    screenshot: Option<PathBuf>,
    frames: u32,
    import_oxb: Option<PathBuf>,
    apply_import: bool,
    send_oxybrush: Option<BrushChannel>,
    pose: Option<String>,
    skeleton: bool,
    pose_tab: bool,
    gnm_pose: oxy_io::gnm::BodyPose,
    export_tab: bool,
    face_tab: bool,
    expression: Option<String>,
    gaze: Option<[f32; 2]>,
    material_tab: bool,
    wardrobe_tab: bool,
    wear: Option<String>,
    iris: Option<String>,
    open: Option<PathBuf>,
    run_plugin: Option<PathBuf>,
    save_as: Option<PathBuf>,
    close: bool,
    /// Show the typed-path dialog (screenshot / automation). Skips the native dialog.
    dialog: Option<PathDialog>,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        size: (1600, 900),
        frames: 30,
        ..Default::default()
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--bundle" => a.bundle = Some(val()?.into()),
            "--set" => {
                let kv = val()?;
                let (k, v) = kv.split_once('=').ok_or("--set expects id=value")?;
                a.sets.push((k.into(), v.parse().map_err(|_| format!("bad value in {kv}"))?));
            }
            "--select" => {
                let s = val()?;
                let (t, sub) = s.split_once('/').ok_or("--select expects Top/Sub")?;
                a.select = Some((t.into(), sub.into()));
            }
            "--hover" => a.hover = Some(val()?),
            "--head" => a.head = true,
            "--size" => {
                let s = val()?;
                let (w, h) = s.split_once('x').ok_or("--size expects WxH")?;
                a.size = (w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            "--screenshot" => a.screenshot = Some(val()?.into()),
            "--frames" => a.frames = val()?.parse().map_err(|_| "bad frame count")?,
            "--import-oxb" => a.import_oxb = Some(val()?.into()),
            "--apply-import" => a.apply_import = true,
            "--send-oxybrush" => a.send_oxybrush = Some(BrushChannel::Stable),
            "--send-oxybrush-beta" => a.send_oxybrush = Some(BrushChannel::Beta),
            "--pose" => a.pose = Some(val()?),
            "--skeleton" => a.skeleton = true,
            "--gnm-rotate" => {
                oxy_io::gnm::add_rotation(&mut a.gnm_pose, &val()?).map_err(|e| e.to_string())?
            }
            "--pose-tab" => a.pose_tab = true,
            "--export-tab" => a.export_tab = true,
            "--face-tab" => a.face_tab = true,
            "--expression" => a.expression = Some(val()?),
            "--gaze" => {
                a.gaze = Some(oxy_io::expression::parse_gaze(&val()?)?);
            }
            "--material-tab" => a.material_tab = true,
            "--wardrobe-tab" => a.wardrobe_tab = true,
            "--wear" => a.wear = Some(val()?),
            "--iris" => a.iris = Some(val()?),
            "--open" => a.open = Some(val()?.into()),
            "--run-plugin" => a.run_plugin = Some(val()?.into()),
            "--save-as" => a.save_as = Some(val()?.into()),
            "--close" => a.close = true,
            "--dialog" => {
                a.dialog = Some(match val()?.as_str() {
                    "open" => PathDialog::Open,
                    "save" | "save-as" => PathDialog::SaveAs,
                    "export" => PathDialog::Export,
                    "import" | "import-oxb" => PathDialog::ImportOxb,
                    other => {
                        return Err(format!(
                            "--dialog expects open, save, export or import (got {other})"
                        ))
                    }
                })
            }
            "-h" | "--help" => return Err("see crate docs: oxycharacter [--bundle PATH] [--set id=v] [--select Top/Sub] [--hover ID] [--head] [--size WxH] [--import-oxb FILE [--apply-import]] [--screenshot out.png [--frames N]]".into()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(a)
}

/// Scripted screenshot capture (used for docs and CI smoke tests).
#[derive(Resource)]
struct Automation {
    screenshot: Option<PathBuf>,
    frames: u32,
    frame: u32,
    head: bool,
    save_as: Option<PathBuf>,
    close: bool,
}

fn automation(
    mut commands: Commands,
    mut auto: ResMut<Automation>,
    mut orbit: ResMut<Orbit>,
    height: Res<CharacterHeight>,
    mut exit: MessageWriter<AppExit>,
    mut editor: ResMut<Editor>,
) {
    auto.frame += 1;
    if auto.frame == 5 {
        if let Some(p) = auto.save_as.take() {
            editor.save_project(&p);
            println!("{}", editor.status);
        }
        if auto.close {
            // Same path as the window's close button.
            editor.request(document::After::Quit);
        }
    }
    if auto.frame == 3 {
        *orbit = Orbit::frame(&editor, height.0, auto.head);
    }
    let Some(path) = auto.screenshot.clone() else {
        return;
    };
    if auto.frame == auto.frames {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
    if auto.frame == auto.frames + 15 {
        exit.write(AppExit::Success);
    }
}

fn export(mut state: ResMut<UiState>, mut editor: ResMut<Editor>) {
    let Some(path) = state.export_path.take() else {
        return;
    };
    let ed = &mut *editor;
    if ed.gnm.active() {
        let kind = if ed.gnm.export.editable() {
            "editable GLB"
        } else {
            "static mesh"
        };
        ed.status = match ed.export_gnm(&path) {
            Ok(()) => format!("Exported {kind} to {}", path.display()),
            Err(e) => format!("Export failed: {e}"),
        };
        return;
    }
    let (accessories, worn, hidden) = ed.clothing_export();
    let opts = ed.export_options();
    let result = (|| {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        oxy_io::export::character_glb(
            &ed.asset,
            &ed.params,
            &accessories,
            &ed.material,
            &opts,
            &worn,
            &hidden,
            BufWriter::new(File::create(&path)?),
        )
    })();
    ed.status = match result {
        Ok(st) => format!(
            "Exported {} ({} mesh(es), {} bones, {} blendshape(s))",
            path.display(),
            st.meshes,
            st.bones,
            st.blendshapes
        ),
        Err(e) => format!("Export failed: {e}"),
    };
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    // Installed builds keep makehuman.oxyb next to the executable (or in the
    // macOS app's Resources, or the AppImage's share directory). A source
    // checkout still resolves assets/generated/makehuman.oxyb from the
    // current directory. See oxy_io::locate and ADR 0010.
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("oxycharacter"));
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let explicit = args
        .bundle
        .clone()
        .or_else(|| std::env::var_os("OXY_BUNDLE").map(PathBuf::from));
    let bundle = match oxy_io::locate::find_bundle(explicit.as_deref(), &exe, &cwd) {
        Ok(path) => path,
        Err(tried) => {
            eprintln!(
                "could not find the character bundle ({}).",
                oxy_io::locate::BUNDLE_NAME
            );
            eprintln!("looked in:");
            for path in tried {
                eprintln!("  {}", path.display());
            }
            eprintln!(
                "pass --bundle PATH, set OXY_BUNDLE, or run tools/fetch-assets.sh from a source checkout"
            );
            return ExitCode::FAILURE;
        }
    };
    let asset = match File::open(&bundle)
        .map_err(oxy_io::IoError::from)
        .and_then(|f| oxy_io::bundle::read(BufReader::new(f)))
    {
        Ok(a) => a,
        Err(e) => {
            eprintln!("could not load character bundle {}: {e}", bundle.display());
            eprintln!("run `tools/fetch-assets.sh` first (downloads the CC0 base mesh and builds the bundle)");
            return ExitCode::FAILURE;
        }
    };

    let user_dir = std::env::var_os("OXY_USER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| oxy_io::locate::user_dir_from_env(&exe, &cwd));
    let mut editor = Editor::new(asset, &user_dir);
    editor.load_custom_morphs();
    editor.init_session(&user_dir);
    if let Some(p) = &args.open {
        if !editor.open_path(p) {
            eprintln!("{}", editor.status);
            return ExitCode::FAILURE;
        }
    }
    if !args.gnm_pose.is_empty() {
        if let Err(e) = editor.pose_gnm(args.gnm_pose.clone()) {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    }
    if let Some(shape) = &editor.gnm.shape {
        if !shape.bones().is_empty() {
            editor.gnm.posing = args.pose_tab;
            if let Some(i) = shape
                .bones()
                .iter()
                .position(|b| args.gnm_pose.contains_key(&b.name))
            {
                editor.gnm.joint = i;
            }
        }
    }
    if editor.gnm.active()
        && (args.pose.is_some()
            || args.expression.is_some()
            || args.gaze.is_some()
            || args.wear.is_some())
    {
        eprintln!("Starter poses, gaze, expressions and clothing are unavailable on GNM");
        return ExitCode::FAILURE;
    }
    for (k, v) in &args.sets {
        if editor.asset.catalog.param(k).is_none() {
            eprintln!("unknown param {k}");
            return ExitCode::FAILURE;
        }
        editor.set(k, *v);
    }
    if let Some(sel) = args.select.clone() {
        editor.selected = sel;
    }
    editor.pinned_hover = args.hover.clone();
    if args.expression.is_some() || args.gaze.is_some() {
        let mut e =
            match oxy_io::expression::Expression::parse(args.expression.as_deref().unwrap_or("")) {
                Ok(e) => e,
                Err(err) => {
                    eprintln!("{err}");
                    return ExitCode::FAILURE;
                }
            };
        if let Some([y, p]) = args.gaze {
            e.set_gaze(y, p);
        }
        editor.set_expression(e);
    }
    if let Some(name) = &args.pose {
        match oxy_rig::pose::PRESETS
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
        {
            Some(i) => editor.set_pose(i),
            None => {
                let names: Vec<_> = oxy_rig::pose::PRESETS.iter().map(|p| p.name).collect();
                eprintln!("unknown pose {name}; one of {names:?}");
                return ExitCode::FAILURE;
            }
        }
    }
    editor.show_skeleton |= args.skeleton;
    if let Some(spec) = &args.wear {
        editor.wear_specs(spec);
        // A scripted `--wear` with no project is the starting document, not an
        // unsaved edit. Wearing on top of `--open` stays an edit.
        if args.open.is_none() {
            let snap = editor.snapshot();
            if let Some(s) = editor.session.as_mut() {
                s.history.reset(snap.clone());
                s.saved = snap;
            }
        }
    }
    if let Some(name) = &args.iris {
        match ui::IRIS_PRESETS
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            Some((_, rgb)) => editor.material.eyes.iris = *rgb,
            None => {
                eprintln!("unknown iris colour {name}");
                return ExitCode::FAILURE;
            }
        }
    }
    if let Some(channel) = args.send_oxybrush {
        // Scripted runs never start other programs.
        editor.bridge.launch = false;
        editor.send_to_oxybrush(channel);
        println!(
            "sent {}",
            editor
                .bridge
                .watched
                .last()
                .map_or_else(String::new, |w| w.0.display().to_string())
        );
    }
    if let Some(p) = &args.import_oxb {
        editor.open_oxb(p);
        if args.apply_import {
            editor.apply_pending();
        }
    }
    if let Some(kind) = args.dialog {
        let s = editor.session.as_mut().expect("session");
        s.force_typed = true;
        s.dialog_request = Some(kind);
    }

    let base_revision = editor.base_revision;
    let imported_base = editor.session().has_embedded_base();
    let gnm = editor.gnm.active();
    let editing = editor.session().gnm_enabled;
    let use_pose = args.pose_tab || imported_base;
    App::new()
        .insert_resource(ClearColor(Color::srgb(
            theme::VIEWPORT_BG_SRGB[0],
            theme::VIEWPORT_BG_SRGB[1],
            theme::VIEWPORT_BG_SRGB[2],
        )))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "OxyCharacter".into(),
                decorations: cfg!(target_os = "macos"),
                resize_constraints: bevy::window::WindowResizeConstraints {
                    min_width: 560.0,
                    min_height: 380.0,
                    ..default()
                },
                resolution: WindowResolution::new(args.size.0, args.size.1),
                ..default()
            }),
            // Closing asks about unsaved changes first (see document::close_requested).
            close_when_requested: false,
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .insert_resource(editor)
        .insert_resource(CharacterHeight(1.7))
        .insert_resource(ViewportRect::default())
        .init_resource::<viewport_pose::PoseGesture>()
        .insert_resource(UiState {
            base_revision,
            plugins: crate::plugins::PluginState {
                request: args
                    .run_plugin
                    .clone()
                    .map(|path| (path, Default::default())),
                ..Default::default()
            },
            right_mode: if gnm && editing && !args.export_tab {
                ui::RightMode::Gnm
            } else if gnm || args.export_tab {
                ui::RightMode::Export
            } else if args.material_tab {
                ui::RightMode::Material
            } else if args.face_tab && !args.pose_tab {
                ui::RightMode::Face
            } else if use_pose {
                ui::RightMode::Pose
            } else {
                ui::RightMode::Morph
            },
            left_tab: if args.wardrobe_tab {
                ui::LeftTab::Wardrobe
            } else if imported_base {
                ui::LeftTab::Skin
            } else {
                ui::LeftTab::Presets
            },
            ..Default::default()
        })
        .insert_resource(Automation {
            screenshot: args.screenshot,
            save_as: args.save_as.clone(),
            close: args.close,
            frames: args.frames,
            frame: 0,
            head: args.head,
        })
        .add_systems(
            Startup,
            (scene::setup, scene::configure_gizmos, look::setup_look).chain(),
        )
        .add_systems(EguiPrimaryContextPass, shell::ui_system)
        .add_systems(
            Update,
            (
                viewport_pose::interact,
                scene::orbit_controls.run_if(|s: Res<UiState>| !s.pointer_busy),
                scene::update_character,
                scene::apply_camera,
                export,
                document::session_system,
                document::close_requested,
                bridge::watch,
                plugins::plugin_system,
                bridge::file_drop,
                scene::sync_accessories,
                scene::sync_clothing,
                scene::draw_floor,
                scene::draw_skeleton,
                viewport_pose::draw,
                look::bake_textures,
                look::sync_eyes,
                automation,
            )
                .chain(),
        )
        .run();
    ExitCode::SUCCESS
}
