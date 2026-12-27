# OxyCharacter — Plan & Implementation Path

OxyCharacter is a clean-room, Rust-native **parametric 3D character creator**.
It belongs to the same category of tool as commercial character creators: you
start from a base human, shape it with sliders, set skin and materials, fit
clothing and hair, and export a rigged, game-ready character.

---

## 0. Clean-room ground rules (read first)

> Current rules and the source log live in [CLEAN_ROOM.md](CLEAN_ROOM.md); live status is in [ROADMAP.md](ROADMAP.md).

"Clean-room" means we reproduce the *category of functionality*, not anyone's
implementation, assets, or trade dress.

| Allowed | Not allowed |
|---|---|
| Studying public marketing pages, docs and videos to learn *what features exist* | Decompiling, disassembling or debugging the commercial binaries |
| Using open standards (glTF 2.0, FBX via open readers, USD, OBJ, ARKit blendshape *names*) | Reverse-engineering proprietary file formats (e.g. the vendor's avatar/content containers) |
| Original or permissively licensed assets (CC0 / CC-BY / our own) | Shipping, converting or "inspired-by tracing" of vendor base meshes, morphs, textures or content-store items |
| Our own names, UI and icons | Using the vendor's product names, logos, UI layout or screenshots as design references to copy |

Process rules:
1. Keep a `docs/specs/` folder of **behavioral specs written in our own words**
   ("the user can drag a slider that changes nose width; clothing follows").
   Implementers work from these specs, not from the commercial product.
2. Every asset in `assets/` gets an entry in `assets/LICENSES.md` (source, license, author).
3. Record design decisions in `docs/adr/` so the independent origin of each
   algorithm can be shown.
4. Prefer open formats for interoperability. Native file work follows the
   maintainer-supplied fixture rules in [CLEAN_ROOM.md](CLEAN_ROOM.md).

---

## 1. Feature scope

What the finished tool does, grouped by subsystem:

| Subsystem | Capabilities |
|---|---|
| **Base body** | One base human mesh with a consistent topology (quad-dominant, ~15–25k verts), UVs, eyes/teeth/tongue/eyelash sub-meshes |
| **Morphs** | Hundreds of sparse morph targets; user-facing sliders (bipolar ±, unipolar), macro sliders (gender, age, weight, muscle, height) that blend lower-level targets, left/right symmetry, slider dependencies |
| **Rig** | Humanoid skeleton that **auto-refits** to the morphed body; skin weights; optional facial bones; twist bones |
| **Expressions** | Facial blendshape set (52 ARKit-style names + extras), corrective shapes that are re-derived after body morphing |
| **Materials** | PBR skin with layered texture editing (base, tone, makeup, tattoos, blemishes, SSS, micro-normal), eyes, hair shading |
| **Content fitting** | Clothing, shoes and hair *conform* to any morphed body; skin-weight transfer; per-item hide-under-clothes masks |
| **Posing / preview** | Pose library, simple animation playback (glTF clips), turntable, lighting presets |
| **Export** | glTF 2.0 (primary), FBX (secondary), USD (later); LOD generation; texture baking/atlasing; engine presets (Unity/Unreal/Godot/Bevy) |
| **Project files** | Our own versioned, diff-friendly format (RON/JSON + binary blobs) storing parameters plus embedded surfaces for imported bases |
| **Advanced (stretch)** | Photo-to-head fitting, procedural hair cards, cloth physics preview, plugin/scripting API |

---

## 2. Architecture

```
            ┌────────────────────────────── oxy-app (Bevy + egui) ──────────────────────────────┐
            │  viewport · slider panels · material editor · content browser · export dialog     │
            └──────────────▲───────────────────────────────▲───────────────────────▲────────────┘
                           │ evaluated meshes / skeleton   │ textures              │ commands
┌──────────────┐  ┌────────┴──────┐  ┌──────────────┐  ┌───┴──────────┐  ┌─────────┴────────┐
│ oxy-morph    │→ │ oxy-mesh      │→ │ oxy-rig      │  │ oxy-material │  │ oxy-project      │
│ sliders →    │  │ mesh, sparse  │  │ skeleton,    │  │ layer stack, │  │ save/load, undo, │
│ target wts   │  │ morph blend   │  │ joint refit, │  │ GPU compose  │  │ versioning       │
└──────────────┘  └───────┬───────┘  │ skinning     │  └──────────────┘  └──────────────────┘
                          │          └──────┬───────┘
                  ┌───────┴──────┐   ┌──────┴───────┐   ┌──────────────┐
                  │ oxy-fit      │   │ oxy-expr     │   │ oxy-io       │
                  │ clothing/hair│   │ blendshapes, │   │ glTF/FBX/OBJ │
                  │ conforming   │   │ correctives  │   │ import/export│
                  └──────────────┘   └──────────────┘   └──────────────┘
```

**Key principle:** all character logic lives in **engine-agnostic crates**
(depending only on `glam`, `serde`, etc.). The GUI is a thin shell. This keeps
the core testable headlessly, usable from a CLI (`oxy-cli` batch export), and
portable to another renderer later.

### Technology choices

| Concern | Choice | Why |
|---|---|---|
| Math | `glam` | Fast, SIMD, standard in the Rust gamedev ecosystem |
| App/render | **Bevy** (+ `bevy_egui`) | PBR, skinning, morph targets, glTF loading and ECS out of the box; we get a viewport in days instead of months. Raw `wgpu` remains an option behind the same core crates. |
| UI | `egui` | Immediate mode suits hundreds of sliders; easy to make dockable panels (`egui_dock`) |
| glTF | `gltf` (read) + own writer / `gltf-json` | Mature, spec-complete |
| FBX | `ufbx` bindings (read), own minimal ASCII/binary writer later | ufbx is MIT and robust |
| Spatial queries | `bvh` / own BVH, `kiddo` (k-d tree) | Closest-point queries for fitting |
| Linear algebra | `nalgebra` / `faer` | RBF solves, least-squares joint fitting |
| Serialization | `serde` + `ron` (human-readable) + `bincode`/raw blobs | Diff-friendly projects |
| Image | `image`, GPU compositing via wgpu compute | Texture layer stacks |
| Parallelism | `rayon` | Morph evaluation, fitting over many vertices |

---

The optional Character Creator Python adapter uses the existing plugin host
for supported calls. Native file investigation starts with a bounded header
probe and matched authoring and export fixtures. The named body and local
sculpt caches produce separate bundles. The body's native pose and skin
can be recovered from its linked skin palette. The editor opens that
body with its rig and embeds the base in saved projects. See
[ADR 0019](adr/0019-open-native-avatars.md),
[ADR 0018](adr/0018-native-avatar-skin.md), [ADR 0017](adr/0017-native-avatar-body.md),
[ADR 0015](adr/0015-character-creator-python-adapter.md) and
[the interoperability spec](specs/cc-interop.md).

The Pose picker searches imported joints by their readable labels and
original names. Pose mirroring uses explicit left and right counterparts
on each supported rig. See [ADR 0020](adr/0020-pose-bone-picker.md).

### Optional GNM workspace

The [GNM spec](specs/gnm.md) covers a separate source topology and a local
model reader in oxy-io. Project v3 embeds a static .oxyb snapshot and a
digest-bound recipe. v1 and v2 keep their original formats. Local GNM
presets reuse the recipe and validate against the linked model before
applying a single edit. Group, page, search and clay preview are transient.
[ADR 0022](adr/0022-optional-gnm-workspace.md) covers rollout.
[ADR 0023](adr/0023-gnm-body.md) adds identity-dependent pivots and
bone-aligned rotation for the Body control skeleton. Pose after evaluating
the shaped surface. Save the posed result with its named rotations in v4.
Static export and offline recovery both use that exact surface.
[ADR 0024](adr/0024-gnm-editable-export.md) uses the linked archive for
optional editable GLBs. Gather the Body skin and selected expression
deltas through each tile's seam map. Preserve the current pose with local
joint transforms and the selected expressions with default morph weights.

## 3. Core algorithms (our own designs)

### 3.1 Sparse morph blending (`oxy-mesh`)
- Each morph target stores only the vertices it moves: `(index: u32, delta: Vec3)`, plus optional normal deltas.
- Evaluation: `P = base + Σ wᵢ · Δᵢ` — accumulate into one scratch buffer; skip targets with `|w| < ε`.
- Upload either the final positions (CPU path, simple) or the active targets as GPU morph targets (fast interactive path for the slider being dragged).
- Normals recomputed from the topology after blending (area-weighted), or blended from normal deltas for speed.

### 3.2 Slider → target mapping (`oxy-morph`)
- **Bipolar slider** `[-1, 1]` drives a "neg" target and a "pos" target.
- **Macro sliders** (gender, age, weight, muscle, proportions) form an N-D grid; the active corner targets get **multilinear interpolation weights**, so e.g. *old + heavy + female* is a blend of authored corner shapes.
- **Dependent targets**: a target can be scaled by macro weights (e.g. a nose shape authored separately for male/female bases).
- Symmetry: L/R sliders can be linked; mirrored targets are generated via a precomputed vertex symmetry map.

### 3.3 Skeleton refit (`oxy-rig`)
- Each joint has an **anchor**: a set of vertex indices + weights on the base mesh (e.g. a ring of verts around the knee). After morphing, joint position = weighted centroid of its anchor verts. Robust, cheap, and independent of any vendor approach.
- Joint orientations recomputed from child positions with a fixed roll reference (keeps the rig "game-standard").
- Bind pose recomputed → inverse bind matrices regenerated for export.
- Skin weights stay valid because topology never changes. The starter import
  tapers arm influence toward the clavicle near the neck and smooths weights
  where the shoulders and underarms meet the torso. It uses body polygon
  edges before selecting the top four influences. Preview poses and T-pose export share the clavicle
  correction in the rig crate.
- Saved poses reuse the built-in pose and local rotations already stored in a
  project. A library entry checks the rig layout before copying its pose
  into the document. See [ADR 0014](adr/0014-reusable-pose-presets.md).
- Current-pose GLB export uses the viewport pose with the shaped rest bind,
  or bakes the pose into static geometry. See [ADR 0021](adr/0021-current-pose-export.md).

### 3.4 Clothing / hair conforming (`oxy-fit`)
1. **Bind** (once per asset, at authoring time): for every garment vertex, find the closest point on the *base* body (BVH), store `(triangle, barycentrics, signed offset along normal, local tangent frame)`.
2. **Fit** (every body change): rebuild each garment vertex from the *morphed* body triangle frame + stored offset.
3. **Smooth & collide**: a few Laplacian smoothing iterations plus push-out against the body to fix interpenetration; per-asset "tightness" parameter.
4. **Alternative for loose items** (skirts, coats): RBF deformation driven by a sparse set of body control points, avoiding garment "shrink-wrap".
5. **Skin weights** transferred from the body via the same bind data, then smoothed.
6. **Hide-under masks**: body polygons fully covered by a garment get hidden to prevent poke-through.

### 3.5 Expressions & correctives (`oxy-expr`)
- Expression shapes authored on the base face as sparse deltas.
- After heavy face morphing, expression deltas are **transported** by re-expressing them in local per-vertex tangent frames (deformation transfer-lite), so a smile still looks right on a wide face.
- Export as glTF morph targets with stable ARKit-compatible names.

### 3.6 Layered skin materials (`oxy-material`)
- Material = stack of layers (`image | color | procedural noise`) × blend mode × mask × opacity, per channel (albedo, normal, roughness, SSS, AO).
- Composited by a wgpu compute shader into final textures at edit time; baked to plain PBR textures on export.

---

## 4. Assets strategy (the real long pole)

Software is half the problem; a **good base mesh and morph library** is the other half.

1. **Bootstrap** with CC0 data: the MakeHuman base mesh and targets are CC0 (verify the specific release before importing; record in `assets/LICENSES.md`). This gets a working human on day one.
2. **Replace progressively** with an original base mesh designed for games (cleaner edge loops around the face/joints, fewer verts, separated eyes/teeth), with a re-projection tool (`oxy-fit` reused!) that ports existing targets onto the new topology.
3. Morph-authoring pipeline: artists sculpt in Blender → export OBJ/glTF with identical topology → `oxy-cli bake-target` computes sparse deltas.

Captured morphs use the default catalog as a reference and record sparse
body and joint-locator motion before pose and grounding. See
[ADR 0013](adr/0013-captured-morphs.md).

4. Clothing starter kit: a handful of CC0/self-made garments to exercise fitting.

---

## 5. Implementation path (milestones)

Each milestone ends with something demoable and tested.

### M0 — Foundations (week 1) ✅ *started in this repo*
- Cargo workspace, CI (fmt, clippy, test), license, contribution & clean-room policy.
- `oxy-mesh`: mesh type, sparse morph targets, blending, normal recompute.
- `oxy-morph`: unipolar/bipolar/macro slider definitions → target weights.
- `oxy-rig`: skeleton with vertex-anchor joint refit.

### M1 — See a human (weeks 2–3) ✅ *implemented*
- `oxy-io`: OBJ + sparse-target import of the CC0 base mesh & targets, `.oxyb` binary bundle, static glTF (`.glb`) export.
- `oxy-cli` (`oxy`): `import-makehuman`, `info`, `export`.
- `oxy-app`: Bevy window, orbit camera, three-point lighting, egui editor with live sliders driving `oxy-morph` → `oxy-mesh`.
- Asset bootstrap with CC0 base mesh via `tools/fetch-assets.sh`.
- Known M1 limits: body mesh only (no eyes/teeth/eyelashes yet), no UVs/textures, static export.

### M1.5 — OxyBrush bridge ✅ *implemented*
- Native `.oxb` read/write (independent implementation of OxyBrush's documented format).
- Send to OxyBrush Stable or Beta and watch the active document’s transfers: a reshaped body returns as a custom morph slider,
  new pieces return as accessories; drag-and-drop import; morphs persisted in `user/morphs/`.
- Topology correspondence (`oxy_mesh::correspond`) because OxyBrush reorders vertices on load.
- Next: transfer detail above the base resolution (normal/displacement maps, M4), fit accessories
  to body changes (M5), and an optional "Send to OxyCharacter" button on the OxyBrush side.

### M2 — Rigged & exportable (weeks 4–6) ✅ *implemented*
Done: CC0 MakeHuman default skeleton (163 bones) and weights imported; joints
anchored to body vertices and *aux points* (helper vertices the targets move),
so the skeleton refits exactly to every morph (sculpts derive aux motion from
nearby body vertices); bone orientation (+Y along the bone, roll from roll
planes); pose presets with CPU skinning and a skeleton overlay; skinned glTF
with T-pose bind option, blendshapes for sculpted morphs and skinned
accessories. Validated with the Khronos glTF validator, three.js, and
headless imports in Blender 4.0.2 and Godot 4.7.2 (`tools/check-gltf-engines`).
Not yet: Unity/Unreal, a reduced game skeleton
option, corrective shapes, dual-quaternion skinning, interactive posing.

The editor composes bone-local XYZ rotation offsets after the preset rotations
and before facial gaze. Preview skinning uses the resulting hierarchy for the
body and attached pieces. The optional project field stores offsets by bone
name so older project files still load with the original preset. In Pose mode,
viewport picking measures pointer distance to projected bone segments and
rotation rings. A ring drag edits the same offsets as the numeric fields and
commits to history on release. Mirroring reflects the evaluated skeletal
rotations across X=0 in bind space, swaps paired left/right bones, and expresses
the result as offsets over the active preset. It leaves facial gaze separate.

Original plan:
- Joint anchors authored for the base mesh; refit on every slider change.
- Skin weights, skinning in the viewport, a T/A-pose toggle and a few test poses.
- glTF export with skeleton, inverse bind matrices, skin weights, and morph targets.
- Validate exports in Blender, Godot, Unity, and Unreal (glTF importer).

### M3 — Project files & UX (weeks 7–8) ✅ *implemented*
Done: `oxy-project` crate — `.oxyc` JSON projects (changed params only, skin,
pose, export options, embedded sculpted morphs and accessories, base-mesh
fingerprint, version + migration hook, atomic writes, reconcile with warnings);
snapshot undo/redo (one step per finished edit, 200 steps); unsaved-changes
tracking, prompts on New/Open/close, recent files, autosave every 60 s with
crash recovery; keyboard shortcuts. JSON instead of RON: no extra dependency,
equally diff-friendly. Open, Save as, export and `.oxb` import use the system
file dialog when a desktop portal is available, and a typed path otherwise
([ADR 0007](adr/0007-native-file-dialogs.md)).
Not yet: preset saving, slider favourites.

Original plan:
- `oxy-project`: save/load project JSON, topology fingerprints, embedded imported bases and schema versioning.
- Undo/redo command stack; slider search; categories (face → nose → bridge…); symmetry toggle; presets/randomize.

### M4 — Materials (weeks 9–11) ✅ *implemented* (procedural; see ROADMAP and ADR 0006)

Original plan:
- `oxy-material`: layer stack + GPU compositing; skin tone, makeup, tattoo decals with UV projection; eye color/iris; export baking.

### M5 — Clothing & hair ✅ *implemented* (see ROADMAP and [ADR 0009](adr/0009-clothing-and-hair.md))

Original plan:
- `oxy-fit`: bind/fit/smooth/collide; skin-weight transfer; hide-under masks.
- Content browser with thumbnails; asset package format (our own: a folder/zip with `manifest.ron` + glTF).
- Hair as card meshes with an anisotropic shader.

Shipped as a folder + `manifest.json` + OBJ (no zip, no glTF import), a
wardrobe tab without mesh thumbnails, and anisotropy on export only.

### M6 — Face & expressions (weeks 17–20)
- `oxy-expr`: expression set, deformation transport, expression preview sliders, viseme set.
- Optional facial bones; eye/jaw rig.

Shipped without a separate crate: units, presets and visemes live in
`oxy_io::expression`, transport (local Procrustes fit) in
`oxy_mesh::transport`; gaze turns the existing eye bones; the jaw is moved by
the jaw-open unit, not a bone. See [ADR 0012](adr/0012-face-expressions.md).

### M7 — Production export (weeks 21–24)
- LODs (`meshopt` simplification), texture atlasing, engine presets, FBX export, batch `oxy-cli export`.
- Performance pass: GPU morph path for dragged sliders, rayon everywhere else; target < 16 ms per slider update.

### M8+ — Stretch
- Photo-to-head fitting (landmark detection → solve morph weights by least squares).
- Cloth simulation preview (XPBD).
- Scripting/plugin API (Rhai or WASM).
- USD export.

---

## 5a. Editor UI layout

The chrome is the Oxy family theme ([ADR 0008](adr/0008-oxy-family-theme.md)):
dark slate panels and a terracotta accent. The workspace bar exposes the
shelf and inspector toggles. The inspector uses a single scroll area in
short windows, with a collapsible browser above the properties. The
contextual strip stays the same height when a morph is
hovered, with a popover for quick adjustment.

```
┌ OxyCharacter  File Edit Mode Window Viewport Help                         Find command Ctrl+K ┐
├ Morph  Face  Material  Pose  Export                             Undo  Redo  Send  Import  Shelf  Inspector ┤
├ Tool options for the active mode (mirror X, pose, bind pose, material amounts)              ┤
├──┬──────────────────────────────────────────────────────────────┬───────────────────────────┤
│☰ │ Viewport (vignette, grid floor, axis gizmo)                  │ Categories / list         │
│  │        3D character, orbit camera                            │                           │
│  │        hovered slider's region is tinted                     │ Properties · sliders      │
├──┴──────────────────────────────────────────────────────────────┴───────────────────────────┤
│ Shelf: Presets · Skin · Accessories          category list + round thumbnail cards         │
│ Status: verts · tris · height · morphs · FPS          action          Connected · mode     │
└─────────────────────────────────────────────────────────────────────────────────────────────┘
```

Behaviours: hovering or dragging a slider tints the affected region; symmetric
editing links `l-`/`r-` sliders (the X axis; Y and Z are shown disabled);
double-click a slider to reset it; "Modified" filters the list; search covers
labels, ids and categories and switches to Morph. Pose, material and export
options are the other modes. The shelf holds body presets, skin tones and
OxyBrush accessories. Mesh stats and the OxyBrush link are on the status bar;
the base-mesh licence is in Help → About and on the stats tooltip.

## 6. Repository layout (target)

```
OxyCharacter/
├── Cargo.toml              # workspace
├── crates/
│   ├── oxy-mesh/           # mesh + sparse morph blending          (M0)
│   ├── oxy-morph/          # slider model                          (M0)
│   ├── oxy-rig/            # skeleton, joint refit, skinning       (M0/M2)
│   ├── oxy-io/             # OBJ/glTF/FBX                          (M1)
│   ├── oxy-project/        # save format, undo                     (M3)
│   ├── oxy-material/       # layered materials                     (M4)
│   ├── oxy-fit/            # clothing/hair conforming              (M5) ✅
│   │                       # (M6 expressions: oxy-io::expression, oxy-mesh::transport) ✅
│   ├── oxy-cli/            # headless batch tools                  (M1+)
│   └── oxy-app/            # Bevy + egui editor                    (M1)
├── assets/                 # licensed content + LICENSES.md
└── docs/
    ├── PLAN.md
    ├── specs/              # behavioral specs (clean-room)
    └── adr/                # architecture decision records
```

---

## 7. Testing strategy
- **Unit tests** for every algorithm on tiny synthetic meshes (cubes, strips) — no assets needed.
- **Golden tests**: evaluate a known parameter set on the real base mesh and compare vertex hashes / max deviation.
- **Round-trip tests**: export glTF → re-import → compare.
- **Validation**: run the official `gltf-validator` in CI on exported files.
- **Benchmarks** (`criterion`): morph evaluation, refit, and fitting at full resolution.

## 8. Top risks
| Risk | Mitigation |
|---|---|
| Base mesh / morph quality determines perceived quality | Bootstrap with CC0, budget real art time, build the target-baking pipeline early |
| Clothing fitting artifacts | Start with tight-fitting items; add RBF + collision iteratively; per-asset tuning parameters |
| Bevy API churn | Keep Bevy confined to `oxy-app`; pin the version |
| Scope creep | Ship M2 (rigged glTF export) as the first usable release before anything else |
| IP contamination | Clean-room rules in §0, asset license ledger, ADRs |
