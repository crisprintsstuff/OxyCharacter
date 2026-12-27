# OxyCharacter roadmap

**Last updated:** 2026-12-27 (GNM export verification, unreleased) · **Version:** 0.0.3-alpha

Status of each milestone, what's left, and what comes next. Design and
algorithms behind them are in [PLAN.md](PLAN.md); decisions in [adr/](adr/).

Legend: ✅ done · 🚧 in progress · ⏳ planned · ❔ needs a decision

## Summary

| # | Milestone | Status |
|---|---|---|
| M0 | Foundations: workspace, CI, mesh/morph/rig cores | ✅ |
| M1 | See a human: CC0 base, bundle, editor, live sliders, static glTF | ✅ |
| M1.5 | OxyBrush bridge: send, live re-import as morphs / accessories | ✅ |
| M2 | Rigged & exportable: skeleton refit, poses, skinned glTF | ✅ |
| M3 | Projects, undo/redo, autosave & recovery | ✅ |
| M4 | Materials: UVs, procedural skin, eyes, texture export | ✅ |
| M5 | Clothing & hair: fitting, weight transfer, hide-under | ✅ |
| P1 | Plugins: own Python API (stdio JSON-RPC), editor menu, headless runs | ✅ |
| M6 | Face & expressions: units, presets, visemes, gaze, blendshape export | ✅ |
| M7 | Production export: LODs, atlases, engine presets, FBX | ⏳ next |
| M8+ | Stretch: photo-to-head, cloth preview, scripting, USD | ⏳ |

## Character authoring

The optional [GNM workspace](specs/gnm.md) supports local v4.0 shape
editing, presets, identity variations and [64-joint Body posing](adr/0023-gnm-body.md).
[Editable GLB export](adr/0024-gnm-editable-export.md) keeps the Body rig
and selected expression targets, including OpenXR Head channels. Static
export remains the default. Local comparisons passed for all three original
v4.0 archives, including [all Head expression deltas](TESTING.md#editable-gnm-export).
Packaged builds remain a release check. Next steps include twist helpers,
materials, wardrobe and sculpt transfer under [ADR 0022](adr/0022-optional-gnm-workspace.md).

[Shape capture and parity gaps](specs/capture-shape-morph.md) tracks
body shaping, wardrobe authoring and production export. The Morph workspace
can save a combination of sliders as a reusable library morph. The
[Pose workspace](specs/pose-presets.md) finds bones by name, mirrors the
default and supported imported rigs, and saves reusable poses.

## Interoperability

The [interop spec](specs/cc-interop.md) tracks two paths. The Python adapter
runs scripts that use its documented avatar and skeleton queries. The native
header probe identifies the container. The experimental extractors recover
the body as a poseable bundle and the embedded sculpt as a static mesh.
File → Open loads supported rigged avatars into Pose. Saved projects
embed the imported body and rig. Native morph, material, clothing and full project import need their own
verified records.

## Done

### M0 — Foundations ✅
Cargo workspace, CI (fmt, clippy, test), clean-room policy, `oxy-mesh`
(sparse morph blending), `oxy-morph` (sliders), `oxy-rig` (anchor refit).

### M1 — See a human ✅
- CC0 MakeHuman base mesh (body group) and 840 targets → 328 sliders with our
  own taxonomy and auto-paired bipolar sliders; macro grid (gender, age,
  muscle, weight, height).
- `.oxyb` binary bundle; `oxy` CLI (`import-makehuman`, `info`, `export`).
- Bevy + egui editor: morph categories and sliders, region highlight on hover,
  symmetry, search, presets, randomize, skin swatches. The window chrome was
  restyled on 2026-11-09 to the shared Oxy family layout (mode switch, tool
  rail, shelf, stacked inspector) without dropping those editors. The
  dark slate and copper workspace tabs match OxyBrush Beta. A command
  palette opens from the title row or Ctrl+K (Cmd+K on macOS).
  Arrow keys move between enabled commands. Both outer panels can be hidden,
  and shorter windows combine the inspector sections in one scrolling view.

### M1.5 — OxyBrush bridge ✅
- Independent `.oxb` reader/writer; `VMAP` (OxyBrush ≥ 2.5.8) for exact
  vertex correspondence, topology matching as fallback.
- Send to OxyBrush (+ link file), file watch, import dialog: reshaped body →
  custom morph slider (subdivision level 0 when present), new pieces →
  accessories. Drag-and-drop import. Separate send commands find Stable and
  Beta installs. The active document watches its own outstanding transfers.

### M2 — Rigged & exportable ✅
- CC0 MakeHuman default skeleton (163 bones) and weights; joints on aux
  points so the skeleton refits exactly to every morph; sculpts derive aux
  motion.
- Pose presets (rest/A, T, relaxed, wave, stride) with CPU skinning and a
  skeleton overlay; accessories follow poses. Clavicles share upper-arm\n  elevation in the editor and T-pose export, with smoothed starter weights.
- Skinned glTF: joint hierarchy, inverse bind matrices, four weights per
  vertex, a T-pose bind option, sculpts as blendshapes and fitted accessories.
  **Current pose** preserves the editor's pose with a rest bind in rigged
  files and bakes it in static files.
- Verified: Khronos validator 0 errors / 0 warnings; three.js deforms correctly.
  Blender 4.0.2 and Godot 4.7.2 (headless, `tools/check-gltf-engines`) import
  static, rigged rest, T-pose, blendshape, textured and accessory files and
  deform them. Unity and Unreal have not been run.

### M3 — Projects & UX ✅
- `.oxyc` JSON projects: changed sliders only, skin, pose, export options,
  embedded sculpts and accessories, base fingerprint, migration hook.
- Undo/redo (one step per finished edit), unsaved marker and prompts, recent
  files, autosave every 60 s with crash recovery, shortcuts.

### M4 — Materials ✅
- UVs from the base mesh: a separate *render mesh* split at UV seams, mapped
  back to base vertices; morphs, skinning and projects stay on the welded mesh
  (bundle v3).
- `oxy-material`: UV rasterizer (texel → surface point, dilated), 3D value
  noise, layer stack (colour/noise sources, region/noise masks, blend modes)
  baked to albedo (sRGB), tangent-space normal and occlusion-roughness-metal.
- Procedural skin (tone, variation, detail, roughness, freckles, blush, eye
  shadow, lips) with face regions from face-bone skin weights; generated
  eyeballs on the eye bones with a procedural iris.
- Editor Material tab; textured viewport (own tangents matching the bake);
  material settings undoable and saved in projects (optional field).
- glTF: UVs, tangents, embedded PNG textures, eyes rigged to the eye bones;
  Khronos validator 0 errors / 0 warnings; renders correctly in three.js.
- Viewport bake 1024² ≈ 0.2 s on 4 cores, done when a slider is released.

Not yet: image layers (tattoos/decals, imported textures), GPU compositing,
teeth/tongue/eyelashes/brows, subsurface scattering, eye wetness/cornea
geometry, texture painting.

### M5 — Clothing & hair ✅

- `oxy-fit`: bind (closest triangle, barycentrics, tangent-frame offset),
  refit, Laplacian smoothing, push-out, per-item tightness, Gaussian RBF for
  loose items. Skin weights are a smoothed barycentric transfer.
- Hide-under: body triangles fully covered by a garment are not drawn or
  exported. A higher layer hides covered triangles of a lower one (shirt over
  trousers). Garments fit to the body, not to each other.
- Wardrobe shelf (rail icon and chip) with four original items generated from the body (T-shirt,
  trousers, skirt, hair cards). Hair uses a procedural alpha-tested strand
  texture; export adds `KHR_materials_anisotropy`.
- Wardrobe packages: a folder with `manifest.json` and OBJ meshes
  (`oxycharacter-wardrobe` v1). OxyBrush pieces that sit on the body are
  bound at import and refit; pieces held away stay rigid.
- Items, fit settings and hidden-triangle lists are in projects and undo.
  Export adds them as skinned meshes and drops hidden body triangles.
- `oxy wardrobe` lists built-ins; `oxy export --wear` / `--wardrobe` includes
  them.

Not yet: mesh thumbnails in the browser, glTF import of packages, zip
packages, collision between garment layers, cloth simulation, anisotropic
highlights in the viewport (the export carries the extension; Bevy's standard
material does not).

### P1 — Plugins ✅
- `oxy-plugin`: API v1 (sliders, materials, poses, body mesh/joints/measure,
  procedural sculpted morphs, wardrobe, export, projects, notify) over the
  plugin process's stdin/stdout (JSON-RPC, `Content-Length` frames); one
  dispatcher for every host.
- Python SDK `python/oxycharacter` (pure Python); example plugins; editor
  Plugins menu with log window, a run = one undo step; `oxy plugin` headless;
  SDK and examples shipped in release packages.
- Running other character creators' plugins unchanged was considered and
  declined (clean room, [ADR 0011](adr/0011-plugin-api.md)); a porting guide
  is in [PLUGINS.md](PLUGINS.md).
- Not yet: plugin UI (panels, dialogs), host→plugin change notifications,
  plugin settings persistence.

### M6 — Face & expressions ✅
- The 34 CC0 MakeHuman expression units (mean of the three ancestry
  versions) as sparse targets `expr/<unit>`; stable ids, our own labels and
  groups (`oxy_io::expression`).
- Our own presets (10) and visemes (11) as unit mixes.
- Transport onto the shaped face: per-vertex rotation and scale fitted over a
  3-ring neighbourhood (`oxy_mesh::transport`), cached per shape in the
  editor. Expressions move the body only; the skeleton stays put.
- Gaze turns the eye bones (±35° / ±25°) in the viewport and GLB. The CLI exposes it with `oxy export --gaze YAW,PITCH`.
- Editor **Face** mode (presets, mouth shapes, gaze, unit sliders with
  region highlight); expression in `DocState`, undo and `.oxyc`
  (optional field).
- glTF: neutral body plus `expr.*` (current weights), `face.*` and
  `viseme.*` morph targets as sparse accessors; `--no-expressions` bakes it.
  Validator 0 errors / 0 warnings.
- `oxy expressions`, `oxy export --expression`, editor `--face-tab
  --expression --gaze`; plugin API `expression.list/get/set` (additive).
- Decision: [ADR 0012](adr/0012-face-expressions.md); spec:
  [specs/face.md](specs/face.md).

Not yet: teeth, tongue and mouth interior; eyelashes and brows; a jaw bone
driven by the jaw-open unit; expression animation and lip
sync; cheek puff and tongue units.

## Next: M7 — Production export ⏳

## Later

### M7 — Production export ⏳
LODs, texture atlasing, engine presets (Unity/Unreal/Godot/Bevy), reduced
game skeleton option, FBX, `oxy export` batch; performance pass (GPU morph
path while dragging, rayon elsewhere; < 16 ms per slider update).

### M8+ — Stretch ⏳
Photo-to-head fitting, cloth simulation preview, USD. (Scripting landed early as P1; next for it: plugin panels/dialogs and change notifications.)

## Known gaps (cross-cutting)

- **Unity and Unreal imports not tried.** Blender 4.0.2 and Godot 4.7.2 were
  checked headless (see above). Nothing has been opened in Unity or Unreal.
- **Never run on a real GPU, Windows or macOS:** everything so far ran under
  Linux software rendering (lavapipe). The native file dialog was not shown
  on a desktop portal for the same reason; the typed-path fallback was.
- **Native file dialogs need a desktop session.** Headless runs and Linux
  without `org.freedesktop.portal.FileChooser` keep the typed-path dialog
  (recent projects included). `OXY_FILE_DIALOG=native` forces the system dialog.
- **No teeth, tongue, eyelashes or brows** yet; eyes are simple spheres. An
  open-mouth expression shows an empty mouth.
- **Accessories that sit away from the body don't refit** (they only skin).
  Fitted ones use smoothed weight transfer; rigid ones still use
  nearest-vertex. There is no collision between overlapping garments.
- **Skinning is linear blend.** Extreme bends can still pinch at joints.\n  Corrective shapes and dual-quaternion skinning are future work.
- **Posing** supports per-bone rotation offsets over presets, including
  direct bone picking, rotation rings in the viewport, and left/right pose
  mirroring. Animation clips
  and inverse kinematics are still open.
- **Breast/cup and proportion targets** that depend on body type are not
  imported yet.
- **Releases.** v0.0.1-alpha is published, but its Linux packages need
  glibc 2.43; v0.0.2-alpha and v0.0.3-alpha are published and build
  them on Ubuntu 24.04 (glibc 2.39). Older distributions are not supported.
  Installers were exercised on the GitHub runners by the release pull
  requests' dry-runs. The editor GUI was smoked under Linux lavapipe
  from the packaged layout. It was not opened on a Windows or macOS desktop,
  and the macOS build is ad-hoc signed until Apple secrets are configured.
- **Clothing is still rough.** The starter garments are generated shells.
  Edges, sleeve joins and layering can look crude. Garments do not collide
  with each other. Hair's anisotropic highlight is in the glTF only.

## How to update this file

When a milestone item lands, tick it here, update "Last updated", add a line
to [CHANGELOG.md](../CHANGELOG.md) under *Unreleased*, and mention what was
verified (and how) in the PR.
