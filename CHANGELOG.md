# Changelog

All notable changes to OxyCharacter. Dates are when the change landed on the
development branch. Publishing a version starts the build for its GitHub Release. See
[CONTRIBUTING.md](CONTRIBUTING.md#cutting-a-release).

## [Unreleased]

### Added

- Optional GNM Shape 4.0 workspace, off by default. Edit local Head, OpenXR
  Head and Body preview models, save a source-independent mesh with relinkable
  controls, and export static GLB. Unposed GNM projects use .oxyc v3.
- Inspect and export local models with `oxy gnm info` and `oxy gnm export`.
- Browse GNM controls in groups, vary identity, and save or load named
  presets for a linked archive. Frame standalone heads by their bounds
  and inspect the surface with an optional clay preview.
- Pose a linked GNM Body using 64 controls with identity-dependent joint
  positions, a skeleton overlay and linear blend skinning. Save rotations
  in .oxyc v4 or bake them into a static GLB. The CLI accepts `--rotate`
  and can report posed joint coordinates.
- Export a linked GNM Body with an editable 64-joint rig. Keep up to
  68 named facial blendshapes on any linked model, including the full
  OpenXR Head set. The CLI adds `--rigged`, `--blendshape` and `--openxr`.
  Static GLB remains the default and works offline.

## [0.0.3-alpha] — 2026-12-09

### Changed

- Match OxyBrush's window header. Windows and Linux put menus and window
  buttons on one row. macOS uses a native menu bar and title bar. Workspace
  tabs sit on the right, with Shelf and Inspector on the tools row.

### Fixed

- Open Save As and other native file choosers from the main thread with the
  editor window as their parent. The File menu closes before the chooser opens.

## [0.0.2-alpha] — 2026-12-02

### Added
- Linux Flatpak packages include the editor, CLI, character bundle, and
  plugin SDK.
- **File → Send to OxyBrush Beta** opens a linked sculpting copy in the Beta
  app. Use **Send back to OxyCharacter** in Brush to review morphs and
  accessories in the sending document.
- **Export → Current pose** captures the pose preset, joint edits and gaze.
  Rigged GLBs keep their rest bind. Static GLBs bake the pose into the
  geometry. The CLI accepts `--pose NAME` for built-in presets.
- Search the Pose bone picker by name. Imported rigs show readable joint
  labels and support **Mirror pose**.
- Open supported `.ccAvatar` bodies directly in Pose. Save the mesh, rig and
  joint edits together in an `.oxyc` project.
- Extract a poseable body from a supported native avatar with
  `oxy extract-cc-rig`, including its bone hierarchy and skin weights.
- Extract the static body from a supported native avatar with
  `oxy extract-cc-body`.
- Extract a supported embedded sculpt from a native avatar into a static
  mesh bundle with `oxy extract-cc-sculpt`.
- **Save pose…** creates reusable named poses from the current starting pose
  and joint rotations. Apply them from **Poses → Saved** in one undo step.
- Run compatible Character Creator Python scripts and unpacked plugin
  folders through the plugin runner. The first adapter reads the active
  avatar and its skeleton hierarchy.
- `oxy inspect-cc` reports the header of a native character or project file.
- **Capture shape…** saves the current body shape and fitted joint positions
  to the local library as a reusable morph slider.
- Hide the inspector from the workspace bar or Find command. Scroll the
  whole inspector in short windows and use arrow keys in Find command.
- OxyBrush Beta’s workspace styling, with a dedicated workspace row and
  searchable project, viewport and workspace commands.
- **Send to OxyBrush** finds default and OxyStudio-managed installations.
- **Mirror pose** flips the current body pose left to right as one undo step.
- **Pose** mode can select and highlight a bone, edit local rotation offsets
  over a preset, and save those offsets in projects with undo and redo.
- Click a bone in the Pose viewport and drag a colored rotation ring. Each
  drag is one undo step.
- Optional desktop shortcut in the Windows setup wizard.

### Changed
- Publishing a GitHub Release builds and attaches the packages, checksums
  and notes. The workflow checks the tag against the workspace version.

### Fixed
- Windows desktop builds open the editor without a console window.
- GLB export carries the Face workspace's eye gaze with or without a skeleton.
  CLI exports accept `--gaze YAW,PITCH`.
- Reduce neck and underarm pinching in raised-arm poses with smoother
  starter-body skin weights.
- Keep the viewport steady when moving across morph sliders. The toolbar’s
  Quick adjust popover shows the last morph under the pointer.
- Keep the shelf and inspector within the window as it narrows or shortens.
  The tool rail scrolls when it runs out of room.
- Smooth starter-body shoulder weights and let the clavicles follow raised
  arms in the viewport and T-pose export.
- Build the Windows portable package as a ZIP and validate it with a ZIP
  reader before release. This restores Windows extraction and OxyStudio
  installation.
- Linux packages are built on Ubuntu 24.04 instead of the newest runner, so
  they need glibc 2.39 rather than 2.43. The v0.0.1-alpha Linux tar.gz and
  AppImage did not start on Ubuntu 24.04 or other current distributions.
  The package check now fails if a binary needs a newer glibc.

## [0.0.1-alpha] — 2026-11-10

### Added
- **Face and expressions (M6):** the 34 CC0 expression units, our own
  presets and mouth shapes (visemes), and gaze. Expressions are carried onto
  the current face shape. Editor **Face** mode; saved in projects (optional
  `expression` field) and undoable. glTF export adds `expr.*`, `face.*` and
  `viseme.*` blendshapes (sparse accessors) or bakes the expression
  (`--no-expressions`). `oxy expressions`, `oxy export --expression`, editor
  `--face-tab --expression --gaze`, plugin methods `expression.list/get/set`.
  See [ADR 0012](docs/adr/0012-face-expressions.md).
- **Plugins (P1):** OxyCharacter's own Python plugin API over stdio
  JSON-RPC (`oxy-plugin`, API v1), pure-Python SDK (`python/oxycharacter`),
  example plugins, editor Plugins menu and log (a run is one undo step),
  `--run-plugin`, headless `oxy plugin`; SDK and examples in release packages.
- **Release packages.** Pushing a tag `v*` builds the editor and the CLI for
  Linux x86_64, macOS (universal) and Windows x86_64 and publishes a GitHub
  Release. The CC0 character bundle is built in that workflow and shipped in
  the package; the app does not download it. Windows gets an installer and a
  portable zip, macOS a disk image, Linux a tar archive and an AppImage.
  Checksums are `SHA256SUMS.txt`. Tags containing `-alpha`, `-beta` or `-rc`
  are pre-releases. See [the notes](docs/release-notes/v0.0.1-alpha.md) and
  [ADR 0010](docs/adr/0010-release-packages.md).
- **Clothing and hair (M5):** `oxy-fit` binds garments to the body and refits
  them when it changes (surface fit, loose radial-basis fit, push-out,
  tightness); smoothed skin-weight transfer; hide-under masks, including a
  higher layer hiding a lower one. Wardrobe shelf (rail icon and chip) with
  original T-shirt, trousers, skirt and hair cards (procedural strand
  texture). Wardrobe packages (`manifest.json` + OBJ). OxyBrush pieces that
  sit on the body are fitted. Projects store items, fit settings and hidden
  triangles; glTF export includes them skinned, with hair alpha and
  `KHR_materials_anisotropy`. `oxy wardrobe`, `oxy export --wear` /
  `--wardrobe`. See [ADR 0009](docs/adr/0009-clothing-and-hair.md).
- **Editor chrome:** the window follows the Oxy family layout (dark panels, blue
  accent, rounded cards) from `crates/oxy-app/src/theme.rs`, so it can stay in
  step with OxyBrush. Morph, Face, Material, Pose and Export are a centered mode
  switch; presets, skin tones, wardrobe and accessories sit on a bottom shelf;
  morph categories and sliders stack on the right; mesh stats and the OxyBrush
  link sit in the status bar. The typed-path file dialog uses the same theme.
  The UI face is Roboto (Apache-2.0); icons are original geometry. See
  [ADR 0008](docs/adr/0008-oxy-family-theme.md).
- **Native file dialogs.** Open, Save as, glTF export and Import .oxb use the
  system file chooser (the `rfd` crate, polled asynchronously so the editor
  keeps drawing) with filters for `.oxyc`, `.oxb` and `.glb` and a sensible
  starting folder. Recent projects stay in the File menu. Linux without an
  XDG file chooser, and headless runs, keep the typed-path dialog (recent
  files included). `OXY_FILE_DIALOG=native|fallback` overrides the probe;
  `--dialog open|save|export|import` always opens the typed dialog for
  screenshots. See [ADR 0007](docs/adr/0007-native-file-dialogs.md).
- **Engine checks for glTF.** `tools/check-gltf-engines` imports an export in
  Blender and, when it is installed, Godot: skeleton, skin weights, bind-pose
  error, a posed arm, shape keys, textures and a skinned accessory.
  `oxy export --accessory file.obj` adds an OBJ mesh to that export.
- **Materials (M4):** UV render mesh (bundle v3); `oxy-material` crate with a
  procedural layer stack baked to albedo/normal/roughness textures; skin
  controls (tone, variation, detail, roughness, freckles, blush, eye shadow,
  lips) with face regions from bone weights; generated eyes with procedural
  irises; Material tab; textured glTF export with tangents and embedded PNGs
  (`--texture-size`, `--no-textures`, `--no-eyes`); material settings in
  projects and undo.
- Smaller dev builds: dependencies without debug info.
- **Projects (M3):** `.oxyc` project files (changed sliders only, skin, pose,
  export options, embedded sculpted morphs and accessories, base-mesh
  fingerprint, migration hook); New/Open/Open recent/Save/Save as; undo/redo;
  unsaved-changes marker and prompts; autosave with crash recovery; shortcuts.
- **Rig and export (M2):** CC0 163-bone skeleton that refits to every morph;
  pose presets with skeleton overlay; skinned glTF with T-pose bind option,
  sculpts as blendshapes and skinned accessories; `oxy export --tpose
  --blendshapes --morphs --no-skeleton`.
- **OxyBrush bridge (M1.5):** `.oxb` read/write; Send to OxyBrush with live
  re-import (reshaped body → morph slider, new pieces → accessories); VMAP
  support (OxyBrush ≥ 2.5.8) with topology matching as fallback; drag-and-drop
  import; `oxy send-oxybrush` / `import-oxybrush`.
- **Editor (M1):** CC0 MakeHuman base body with 328 sliders, macro sliders,
  region highlight, symmetry, search, presets, randomize, skin swatches,
  static glTF export; `.oxyb` asset bundle; `oxy` CLI.
- **Foundations (M0):** workspace, CI, mesh/morph/rig cores, clean-room policy.
- Contributor docs: AGENTS.md, CONTRIBUTING.md, docs/ROADMAP.md,
  docs/TESTING.md, docs/CLEAN_ROOM.md; licence files; pinned toolchain.

### Changed
- glTF morph targets are written as sparse accessors when that is smaller.
- The editor's Export button asks for a `.glb` path (default
  `exports/<project>.glb`) instead of writing `exports/character-<time>.glb`
  with no prompt.

### Known limitations
See [docs/ROADMAP.md › Known gaps](docs/ROADMAP.md#known-gaps-cross-cutting).
