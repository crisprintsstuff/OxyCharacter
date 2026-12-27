# OxyCharacter

A clean-room, Rust-native parametric 3D character creator: shape a base human
with sliders, auto-refit its skeleton, dress it, and export rigged glTF.

![OxyCharacter's Morph workspace with a dressed starter character](docs/images/editor-morph.png)

- **[docs/ROADMAP.md](docs/ROADMAP.md)** — status, next milestones, known gaps
- **[docs/PLAN.md](docs/PLAN.md)** — scope, architecture and algorithms
- **[CONTRIBUTING.md](CONTRIBUTING.md)** · **[AGENTS.md](AGENTS.md)** (AI agents) · [docs/TESTING.md](docs/TESTING.md) · [docs/CLEAN_ROOM.md](docs/CLEAN_ROOM.md) · [CHANGELOG.md](CHANGELOG.md)

## Download

Get prebuilt packages from [GitHub Releases](https://github.com/crisprintsstuff/OxyCharacter/releases).
The [v0.0.3-alpha notes](docs/release-notes/v0.0.3-alpha.md) cover the current
source tree, including the redesigned workspaces, reusable shapes and poses,
supported avatar import, and the OxyBrush Beta round trip.

| Platform | Package |
|---|---|
| Windows x86_64 | Setup executable or portable ZIP |
| macOS, Apple Silicon and Intel | Universal DMG |
| Linux x86_64 | Flatpak, AppImage or portable tar.gz |

Each package includes the editor, the `oxy` command-line tool, the CC0
character bundle and licence files. Use `SHA256SUMS.txt` on the release to
verify the downloads.

**Windows.** Run Setup for a per-user install, a Start Menu entry and an optional desktop shortcut. Projects live in `%APPDATA%\OxyCharacter`. For a portable install, extract the ZIP and run `oxycharacter.exe`. Projects stay in the `user` folder beside the executable. Starting with v0.0.2-alpha, launching the editor opens just its window. Run `oxy.exe` from a terminal for command-line tasks.

**macOS.** Open the disk image and drag **OxyCharacter** to Applications. The command-line tool is `OxyCharacter.app/Contents/MacOS/oxy`. Builds are ad-hoc signed unless the project has configured Developer ID secrets, so Gatekeeper will block a downloaded app the first time. Right-click the app, choose **Open**, then **Open** again. Or, in Terminal:

```sh
xattr -dr com.apple.quarantine /Applications/OxyCharacter.app
```

**Linux Flatpak.** Install with
`flatpak install --user OxyCharacter-v0.0.3-alpha-linux-x86_64.flatpak`.
Launch OxyCharacter from your application menu or run
`flatpak run io.github.crisprintsstuff.OxyCharacter`. The Flatpak stores its data under
`~/.var/app/io.github.crisprintsstuff.OxyCharacter/data/oxycharacter`.
Use a native install for direct OxyBrush launching, or open the linked
project from the Flatpak data folder manually in native OxyBrush.

**Linux portable.** Extract the tar.gz and run `./oxycharacter`. The archive is portable (`user/` beside the binaries). The AppImage launches the editor; `./OxyCharacter-v0.0.3-alpha-linux-x86_64.AppImage oxy info makehuman.oxyb` runs the CLI. The AppImage stores projects under `$XDG_DATA_HOME/oxycharacter` or `~/.local/share/oxycharacter`.

You need a Vulkan driver. The v0.0.3-alpha tar.gz and AppImage need glibc 2.39 or newer (Ubuntu 24.04, Debian 13, Fedora 40 and later).

## Optional GNM Shape workspace (unreleased)

Enable **Window → GNM workspace**, choose a local [GNM Shape 4.0 archive](https://huggingface.co/google/gnm-v4/tree/main/v4_0)
and adjust Identity or Expression. Use Head or OpenXR Head for a standalone
head, or Body (preview) for a whole character. The workspace is off by
default. OxyBrush, Python and network access are unnecessary.

Filter controls by group, use **Vary identity** for small variations, or
save a named combination of both control lists under **Presets**.
**Clay preview** shows the form in one colour without changing the export.

For Body, open **GNM → Pose**, select a joint and adjust its local angles.
**Show skeleton** displays the 64 control joints. In **Export**, keep the
default static mesh or select **Include Body rig** to keep the pose editable.
Choose up to 68 expression blendshapes by name on any linked model.
**All OpenXR** selects the full set on OpenXR Head.

Save as .oxyc to keep the original controls. Posed
Bodies use v4 and all other GNM projects use v3. Editors that only
understand v3 cannot open a posed Body. You can reopen and export a static GLB while the workspace
is disabled. Re-enable and relink the original file to edit. See the
[workflow and limitations](docs/specs/gnm.md) and [licences](assets/LICENSES.md).

```sh
oxy gnm info /path/to/gnm_head.npz --channels
oxy gnm export /path/to/gnm_body.npz bent.glb --rotate right_elbow=60,0,0 --rigged
oxy gnm export /path/to/gnm_openxr_head.npz face.glb --openxr
oxy gnm export /path/to/gnm_head.npz head.glb --expression lower_face_region_000=0.5
```

## Quick start

```sh
# 1. Fetch the CC0 base mesh + morph targets and build the binary bundle (~50 MB)
tools/fetch-assets.sh

# 2. Run the editor
cargo run --release -p oxy-app
```

Headless tools:

```sh
cargo run --release -p oxy-cli -- info   assets/generated/makehuman.oxyb
cargo run --release -p oxy-cli -- export assets/generated/makehuman.oxyb out.glb gender=1 muscle=0.8
```

Editor options (useful for scripted screenshots / smoke tests):

```sh
oxycharacter --set gender=1 --select Head/Nose --hover nose/nose-scale-horiz-decr-incr \
             --head --screenshot shot.png --frames 40
oxycharacter --dialog open --screenshot dialog.png --frames 40   # typed-path dialog, no portal window
```

Linux without a GPU: `Xvfb :99 & DISPLAY=:99 VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json oxycharacter …`
(needs `mesa-vulkan-drivers`).

## Editor

The header follows OxyBrush Beta. On Windows and Linux the menus, project
title, command search, and window buttons share one row. Drag the open area
around the title to move the window, or double-click it to maximize and
restore. On macOS the menus are in the system menu bar and the window keeps
its native title and traffic-light buttons.

Undo and Redo sit on the left of the workspace row, with **Morph**, **Face**,
**Material**, **Pose** and **Export** on the right. The following row holds
the active workspace’s controls and the **Shelf** and **Inspector** toggles.
The inspector scrolls as a single panel in short windows. Collapse **Browse**
to get straight to the properties.

Open **Find command** with **Ctrl+K** (**Cmd+K** on macOS). Type to filter,
use **↑** and **↓** to select a command, and press **Enter** to run it. In
**Morph**, point at a slider to highlight its region. **Quick adjust**
opens the last pointed-at morph in a toolbar popover. **Capture shape…**
saves the current body shape as a new slider under **Custom › Captured**.
The slider starts at zero. To reuse the shape, start a default character
or choose **Edit › Reset all morphs**, then set the captured slider to 1.
The capture includes the fitted skeleton. Pose, expression, materials and
clothing stay separate. Active captured morphs travel with saved projects.

![Pose workspace with the skeleton overlay and bone controls](docs/images/pose-wave-skeleton.png)

- **Shelf:** body presets (procedural silhouette cards), skin-tone swatches
  plus a custom color, the **wardrobe** (clothing and hair) and OxyBrush
  accessories. The rail opens the same pages.
- **Viewport:** orbit (LMB), pan (RMB/MMB), zoom (wheel). Mesh stats sit in the
  status bar. Hovering or dragging a slider tints the region it affects.
- **Morph:** search (workspace controls), category tabs with modified counts, sliders with
  a value readout, reset and range-end labels. Symmetry links left and right
  (the X axis). Double-click resets a slider. "Modified" hides untouched sliders.
- **Material, Pose, Export:** the other modes. Reset, randomize and framing stay
  on the rail and the menus. Export asks for a `.glb` path (the suggestion is
  `exports/<project>.glb`) and includes whatever is worn.

![Region highlight](docs/images/editor-nose-highlight.png)

## Face and expressions

**Face** mode sets the expression: presets (*Smile, Big smile, Sad, Angry,
Surprise, Fear, Disgust, Wink, Blink, Kiss*), mouth shapes for speech
(*A, E, I, O, U, M B P, F V, L, S Z, CH SH, TH*), 34 unit sliders (brows,
eyes, nose, mouth, neck; from the CC0 MakeHuman expression units) and gaze.
Expressions are carried over to the current face shape, so they follow the
morph sliders, and they are saved and undoable like everything else.

Exports keep the face neutral and add every unit, preset and mouth shape as
a named blendshape (`expr.mouth-open`, `face.smile`, `viseme.oh`, …), units at
their current weight. They are written as sparse accessors, so the 55 targets
add about 1 MB. `--no-expressions` bakes the current expression in instead.

```sh
oxy expressions assets/generated/makehuman.oxyb       # list units, presets, visemes
oxy export assets/generated/makehuman.oxyb hero.glb --expression smile,mouth-open:0.2
```

![Face mode: surprise with gaze](docs/images/face-surprise.png)

No teeth, tongue, eyelashes or brows yet, so an open mouth shows an empty
interior. GLB exports carry the Face workspace's eye gaze. Rigged exports
set the initial eye bone rotations and keep the neutral eye bind. Static
exports bake the gaze into the mesh. From the CLI, use
`oxy export assets/generated/makehuman.oxyb portrait.glb --gaze 20,5`.

## Skin and eyes

**Material** mode sets the look. Skin is **procedural**: a
layer stack (tone, variation, freckles, blush, eye shadow, lips, surface
detail, roughness) baked into albedo, normal and roughness textures over the
body's UVs. Face regions come from the rig's face-bone weights, so they follow
any face shape. Eyes are generated eyeballs on the rig's eye bones with a
procedural iris (presets or any colour). No image files are needed; exports
embed the baked textures (1024–4096 px) and pass the glTF validator.

![Material tab with procedural skin and blue eyes](docs/images/material-head.png)

## Clothing and hair

The **Wardrobe** page (rail icon, and the chip on the shelf) puts clothes and hair on the character. A T-shirt,
trousers, a skirt and hair are generated from the body (nothing is downloaded
for them). They **refit when the body changes** and **skin with the skeleton**
when you pose.

- **Fit** keeps a gap off the skin. **Loose** (the skirt) follows the body's
  overall shape instead of hugging the legs. **Hold** does not refit.
- **Tightness** pulls an item in or lets it stand off. The middle is the
  shape it was made at.
- **Hide body underneath** drops body triangles that sit fully under the
  item. A shirt on top of trousers hides the waistband where they overlap.
- Hair is a set of cards with a strand texture. Pick a colour from the
  swatches.
- **Load package** reads a folder of `manifest.json` plus OBJ meshes.
  Pieces that come back from OxyBrush are fitted when they sit on the body,
  and left as props when they don't.

Worn items are saved in the project and undo with everything else. Export
includes them as skinned meshes; hair keeps its strand texture.

```sh
oxycharacter --wardrobe-tab --wear tee,pants,hair --screenshot dressed.png --frames 40
oxy wardrobe assets/generated/makehuman.oxyb
oxy export assets/generated/makehuman.oxyb hero.glb --wear tee,pants,hair --tpose
```

![T-shirt, trousers and hair](docs/images/wardrobe-full.png)

![The same clothes in the wave pose](docs/images/wardrobe-pose.png)

## Plugins

Python plugins drive the character: sliders, materials, poses, expressions, procedural
sculpted morphs, wardrobe, export and projects. Run them from the **Plugins**
menu (a run is one undo step) or headless:

```sh
oxy plugin assets/generated/makehuman.oxyb examples/plugins/crowd_export.py -- out/ 8
```

The SDK (`python/oxycharacter`) is pure Python; plugins talk to OxyCharacter
over their stdin/stdout, with no network involved.

![The pointed-ears example plugin, run from the editor](docs/images/plugin-pointed-ears.png)

The [plugin guide](docs/PLUGINS.md) covers the OxyCharacter SDK and the
optional Character Creator Python adapter. Use **Plugins → Run Character
Creator Python…** for scripts that query the active avatar or skeleton.

## Importing Character Creator avatars

Open supported Character Creator `.ccAvatar` files with **File → Open…**
or `oxycharacter --open avatar.ccAvatar`. The recovered mesh and rig open
in **Pose**. Save as `.oxyc` to keep the body, rig and pose edits in one
project that can reopen independently of the original avatar.

For headless workflows, `oxy extract-cc-rig` creates a rigged `.oxyb`
bundle. `oxy extract-cc-body` and `oxy extract-cc-sculpt` create static
bundles. See the [interoperability spec](docs/specs/cc-interop.md) for
the supported layouts and skinning details.

## Projects, undo and autosave

- **File › New / Open / Open recent / Save / Save as** — projects are small,
  human-readable JSON files (`.oxyc`) with slider edits, skin, pose,
  export options, sculpted morphs, clothing and accessories. Imported
  avatar projects also embed the recovered base mesh and rig. A topology
  fingerprint keeps morphs matched to the correct base mesh.
- **Undo / redo** for every edit; a slider drag is one step.
- The title shows `*` for unsaved changes; New, Open and closing the window
  ask before discarding them.
- **Autosave** every minute while there are unsaved changes; after a crash
  the next start offers to recover.

| Shortcut | Action |
|---|---|
| Ctrl+Z / Ctrl+Shift+Z (or Ctrl+Y) | Undo / redo |
| Ctrl+S / Ctrl+Shift+S | Save / save as |
| Ctrl+O / Ctrl+N | Open / new |

Open, Save as, glTF export and Import .oxb use the system file dialog when the
desktop provides one (an XDG file chooser on Linux), with filters for `.oxyc`,
`.oxb` and `.glb`. Open starts in the most recent project's folder, Save as
in the current file's folder, export in `exports/`, and import in
`user/oxybrush/` when that folder exists. On macOS the chooser opens as a
sheet attached to the OxyCharacter window. **Open recent** stays in the File
menu. If there is no native dialog (a headless session, or Linux without the
portal), the same actions use a small path field that still lists recent
projects. `OXY_FILE_DIALOG=fallback` forces that field; `=native` forces the
system dialog.

![Typed path dialog used when no native file chooser is available](docs/images/file-dialog-fallback.png)

![Unsaved-changes prompt after reopening and editing a project](docs/images/project-unsaved-prompt.png)

## Rig, poses and export

Raised arms carry the shoulders in the viewport and in T-pose export. The
starter body blends the upper arm into the chest and lets the clavicle
carry more of the motion near the neck. You can still pose each clavicle
directly.

Use **Pose → Save pose…** to capture the current pose and its joint
rotations. Choose it from **Poses → Saved** on another character with the
same rig. Applying a saved pose is one undo step. Right-click a preset to
remove it from the library. Your projects keep any poses you've applied.
Share presets by copying the `.oxypose` files from the user `poses/` folder.

The character carries a 163-bone skeleton (the CC0 MakeHuman default rig:
body, fingers, toes and face) that **refits to every morph**: joints are
averages of points that the morph targets move, including sculpts brought
back from OxyBrush.

- **Pose** mode: preview poses (*Rest/A-pose, T-pose, Relaxed, Wave, Stride*)
  with linear-blend skinning. Open **Bone** to search by joint name, or
  click a bone in the viewport with **Show skeleton** enabled. Drag a
  rotation ring or enter local X, Y and Z offsets. **Mirror pose** flips
  rotations left to right on the default rig and supported imported avatars.
  Offsets layer over the selected preset, support undo and redo, and are saved
  with the project. Use **Reset bone** or **Reset all rotations** to remove
  offsets.
- **Export (.glb)**: choose **Rest**, **T-pose**, or **Current pose**. Current
  pose captures your joint edits and gaze and moves fitted clothing and hair
  with the character. Loose accessories keep their placement in this mode.
  Leave **Skeleton and skin weights** on for an editable rig with a rest bind,
  or turn it off for a static posed mesh. Sculpts can be baked or exported as
  named **blendshapes**. The CLI can export a preset with `oxy export ... --pose Wave`.

Exports pass the Khronos glTF validator with no errors or warnings, and load
and deform in three.js. The same files were imported headless in **Blender
4.0.2** and **Godot 4.7.2** (`tools/check-gltf-engines`): static mesh,
rigged rest pose, T-pose bind, a blendshape, embedded textures (albedo,
normal, roughness, iris) and a skinned accessory. In both engines the bind
pose reproduces the mesh, skin weights sum to 1, rotating the upper arm and
the eye bone deforms the body and eyeball, the T-pose left wrist stays level
with the shoulder, and the shape key moves vertices. Godot renames mesh
nodes that contain `.` (`eye.L` → `eye_L`) and keeps the bone names
(`upperarm01.L`). Unity and Unreal have not been run.

```sh
oxy export assets/generated/makehuman.oxyb hero.glb --tpose --texture-size 2048 gender=1 muscle=0.7
oxy export assets/generated/makehuman.oxyb hero.glb --blendshapes --morphs user/morphs
oxy export assets/generated/makehuman.oxyb hero.glb --wear tee,pants,hair --tpose
oxy export assets/generated/makehuman.oxyb hero.glb --accessory hat.obj
```

## Sculpting in OxyBrush

OxyCharacter round-trips with [OxyBrush](https://github.com/crisprintsstuff/OxyBrush)
through its native `.oxb` project files: no export/import dance, no shared code.

1. Choose **File → Send to OxyBrush Beta** to open the character in Beta.
   **Send to OxyBrush** opens Stable. Each send creates its own project and
   link file in `user/oxybrush/`.
2. Sculpt the body or add pieces. In Brush, choose **File → Send back to
   OxyCharacter** to return the edits. This also works after **Save As**.
   Saving directly to the sent file triggers the same import.
3. Keep the sending document open in OxyCharacter. When **Import from
   OxyBrush** appears, review the returned items and apply them:
   - the reshaped **body becomes a morph slider** under *Custom › Sculpted*
     (saved to `user/morphs/` and reloaded on start; 🗑 deletes it);
   - **new pieces become accessories** (shelf → *Accessories*). A piece that
     sits on the body is fitted to later shape changes; one held away only
     follows the skeleton. Both export with the body.

The bridge finds OxyStudio installs and conventional executables. Set
`OXYBRUSH_BETA_BIN` or `OXYBRUSH_BIN` to launch a portable build. If the
chosen app cannot start, the status bar shows the saved file path for
manual open. To recover a transfer after switching documents, use
**File → Import OxyBrush file (.oxb)** with the matching character open.

How it works: OxyBrush re-sorts vertices when it loads a mesh, so OxyCharacter
recovers the vertex correspondence from mesh connectivity (≈30–60 ms for the
13k-vertex body) and measures the sculpt against the body it sent (parameters
are kept in a `.oxylink.json` file next to the `.oxb`). Files saved by OxyBrush ≥ 2.5.8 carry a vertex map (`VMAP`) that gives the
correspondence exactly; it is checked against the topology and the matcher is
the fallback. Sculpting on
**subdivision levels** (Ctrl+D in OxyBrush) is fine: level 0 becomes the
morph; detail finer than the base mesh stays in OxyBrush for now. Remeshing or
destructive subdivision changes the topology, so such a body can only come
back as a separate mesh. See [ADR 0004](docs/adr/0004-oxybrush-bridge.md).

These screenshots show the import review and the resulting morph and accessory.

![A sculpt coming back from OxyBrush](docs/images/oxybrush-live-loop.png)

![Imported sculpt slider and cube accessory](docs/images/oxybrush-imported.png)

Headless equivalents:

```sh
oxy send-oxybrush   assets/generated/makehuman.oxyb out.oxb gender=1
oxy import-oxybrush assets/generated/makehuman.oxyb out.oxb --save-morphs user/morphs
```

## Status

| Milestone | State |
|---|---|
| M0 foundations | ✅ |
| M1 see a human (import, bundle, editor, static glTF export) | ✅ |
| OxyBrush bridge (send, live re-import as morphs/accessories) | ✅ |
| M2 rigged & exportable (skeleton refit, poses, skinned glTF, T-pose bind, blendshapes) | ✅ |
| M3 project files, undo/redo, autosave & recovery | ✅ |
| M4 materials (UVs, procedural skin, eyes, textured glTF) | ✅ |
| M5 clothing & hair (fit, hide-under, hair cards, export) | ✅ |
| P1 plugins (own Python API over stdio, editor menu, headless) | ✅ |
| M6 face & expressions (units, presets, visemes, gaze, blendshape export) | ✅ |

| Crate | What it does |
|---|---|
| `oxy-mesh` | Mesh, sparse morph targets, blending, normals, topology correspondence, delta transport |
| `oxy-morph` | Sliders, macro grids with gains, parameter catalog |
| `oxy-rig` | Joints anchored to body/aux points, bones, posing, skinning, weight transfer, pose presets |
| `oxy-io` | OBJ / sparse-target import, MakeHuman CC0 importer, `.oxyb` bundle, `.glb` export, expressions, `.oxb` read/write, OxyBrush bridge |
| `oxy-material` | UV rasterizer, 3D noise, layer stack, skin regions from bone weights, texture encoding, eyeballs + iris |
| `oxy-plugin` | Plugin API v1: stdio JSON-RPC protocol, `Host` trait + dispatcher, process runner, discovery |
| `oxy-project` | `.oxyc` project format (versioned, migrations, base fingerprint), snapshot undo history |
| `oxy-fit` | Clothing and hair: bind, refit, loose radial-basis fit, weight transfer, hide-under |
| `oxy-cli` | `oxy` command-line tool |
| `oxy-app` | Bevy + egui editor (`oxycharacter`) |

```sh
cargo test --workspace
# include the real-data integration test:
OXY_MAKEHUMAN_DATA=assets/cache/makehuman/makehuman/data cargo test --workspace --release
```

Assets and their licenses: [assets/LICENSES.md](assets/LICENSES.md).

## License

Code: MIT OR Apache-2.0 ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
Fetched assets keep their own licences (CC0 for the MakeHuman data); see
[assets/LICENSES.md](assets/LICENSES.md).
