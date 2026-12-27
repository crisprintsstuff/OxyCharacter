# 0022 — An optional GNM Shape workspace for OxyCharacter

**Proposed · 2026-12-27 · Implementation and release plan**
Reviewed [OxyCharacter v0.0.3-alpha](https://github.com/crisprintsstuff/OxyCharacter/tree/fd26a7dde8c7f058206a8aa2a0e675cf121f4c70) and [Google GNM](https://github.com/google/GNM/tree/69a73d4e70c0daacdb2af9e71cc8e52260868781). This document records the original plan. The current [behavior spec](../specs/gnm.md) covers the first implementation.

**Implementation notes.** The initial PR uses a bounded in-memory archive to hash the exact parsed bytes. It streams displacement rows on a cancellable loader thread. Slider evaluation runs synchronously, so no stale preview can be committed. Measure large-model drag cost before introducing worker scheduling. The project version fixes the model contract to v4.0, the digest identifies the channel schema, and tiled UVs and placement are stored in the evaluated bundle. Only original synthetic inputs are used in automated tests by default. The remaining checks below are release gates.

## Decision to make

Give artists a complete standalone path through **Window → GNM workspace → Choose model → Shape → Save project → Export GLB**. They can work without OxyBrush installed. Keep the existing starter, five workspaces and package downloads intact. The user requested a disable switch in OxyCharacter. **Off on first launch** is the recommended default for the alpha.

Treat a GNM model as its own character base. A head remains a standalone head. Use Body for a connected head, hands and torso. Never attach the head to the starter by matching vertex numbers. Existing sliders, skin weights, morph libraries and fitted garments rely on a particular topology.

**First release target** — open local v4.0 archives, shape identity and expression, undo, save, reopen with or without the archive and export a static GLB. Label Body as preview. Ship the switch and recovery behavior with the feature. Rigging, editable GLB channels, wardrobe fitting, OxyBrush round trips and image prediction have separate acceptance tests. Keep the M7 production export work independent.

## What the artist sees

| Event | Required behavior |
|---|---|
| Off, including a fresh install | Keep the Window checkbox available. Hide the GNM tab, mode command and file actions. No archive scans, dialogs, model allocation, downloads or GNM workers. |
| Enable | Show the workspace immediately. Keep the current character intact. Choosing a file follows the existing unsaved-changes prompt. Cancel, bad input or failed loading leaves the current document and history intact. |
| Open successfully | Start an untitled character in GNM mode. Frame the head or body using its bounds. Show variant, version and file status. Provide searchable Identity and Expression lists, edited-only filtering, numeric entry, individual reset and Reset all. |
| Adjust | Preview the latest request. Commit one undo step per drag or reset. Never save or export geometry for an earlier slider position. |
| Disable during work | If an edit is pending, offer Finish edit, Discard pending edit or Cancel. Invalidate queued work, ignore late results and release model memory. Retain the committed mesh, coefficients, undo history and dirty flag. Land on Export for a GNM character, Morph for the starter or the last valid mode for another base. |
| Open a saved GNM project while off or missing its source | Display the committed mesh immediately, allow Save As and static export, preserve all control data. Show an unobtrusive explanation and explicit enable/relink action. Never enable silently. |
| Re-enable or move the archive | Let the artist locate it. Verify its SHA-256, version, variant, ordered channels and topology, then reconstruct the saved result before allowing edits. A mismatch leaves the snapshot intact. Offer opening a different character separately. |
| File → New | Restore the startup base and its normal tools. Keep the user's workspace preference. |

The switch is a local UI preference, independent of project contents and OxyBrush settings. Explicit headless commands operate on files supplied by the caller. A hidden workspace must never reopen through a stale menu event, plugin command or recent-file action.

## Evidence and design constraints

### What to reuse from OxyBrush Beta

Reviewed [issue #461](https://github.com/crisprintsstuff/OxyBrush-Beta/issues/461), [RFC 0090](https://github.com/crisprintsstuff/OxyBrush-Beta/blob/70cb115355513b37dbe6a6df5cae964ed0fcfb18/docs/rfcs/0090-gnm-shape.md) and the three patches. Treat their verification results as reference data. They have not been reproduced in OxyCharacter.

| Beta change at review | Carry forward | OxyCharacter difference |
|---|---|---|
| [#462](https://github.com/crisprintsstuff/OxyBrush-Beta/pull/462), merged | Bounded local ZIP/NPY reader, seven regions, authored diagonals, synthetic two-card test | Preserve metres and source order. Skip sculpt scene fitting and welding. Build a seamed render mesh. |
| [#463](https://github.com/crisprintsstuff/OxyBrush-Beta/pull/463), merged | Stream basis rows, retain nonzero vectors, apply skeletal ranges, coalesce worker requests | Keep controls editable in the character document after applying. Use one evaluator for preview, persistence and export. |
| [#464](https://github.com/crisprintsstuff/OxyBrush-Beta/pull/464), open at review, head bc3678f | Standalone geometry, digest-based relinking, protect sculpted or dependent geometry | Own the recipe in .oxyc. No requirement for its proposed GNMR section or Beta build. The PR reports a reconstructed final commit and outstanding menu verification. |

Follow ADRs 0001 and 0004. Keep this implementation in OxyCharacter's headless crates and keep the bridge file-based. Do not link the sibling workspace or import its editor, mesh types, history or Python environment.

### Scope of the source files

| [Google v4.0](https://huggingface.co/google/gnm-v4/tree/main/v4_0) | Vertices | Quads | Identity / expression | Practical use |
|---|---:|---:|---:|---|
| Head | 17,821 | 17,662 | 253 / 383 | Standalone face exploration |
| OpenXR Head | 17,821 | 17,662 | 126 / 68 | First end-to-end example, named actions such as jaw drop |
| Body preview | 37,105 | 37,000 | 352 / 383 | Whole character in neutral A-pose |

[Head](https://github.com/google/GNM/blob/main/gnm/shape/README_HEAD.md) and [Body](https://github.com/google/GNM/blob/main/gnm/shape/README_BODY.md) share the full expression ordering. Their identity spaces differ. Matching topology alone also cannot distinguish both Head models. Preserve each file's names and order. Never invent anatomical meanings for numbered components. The model provides geometry and UVs. Skin images, clothes and hair need separate work. [Prediction](https://github.com/google/GNM/blob/main/gnm/prediction/README.md) introduces image handling, fitting and additional checkpoints. Leave it for the roadmap's photo-fitting discussion.

### Findings in the current implementation

| Area | Current behavior and consequence |
|---|---|
| Startup and UI | `oxy-app/src/main.rs` resolves the startup bundle through `oxy-io/src/locate.rs`. `ui.rs::RightMode::ALL` feeds the mode menu, wide tabs, compact dropdown and macOS menu. `commands.rs` has its own list. `shell.rs` selects Pose for embedded bases. A tab-only switch would leave other entry points and route an unrigged head to Pose. |
| Evaluation | `oxy-io/src/lib.rs::CharacterAsset` holds a morphable mesh, catalog, optional rig and render mesh. `evaluate_full` grounds the result. `oxy-morph::Slider` clamps unipolar and bipolar weights. `expression.rs::FaceShapes` transports known starter units. Neither mapping represents raw signed GNM coefficients. |
| Display and export | `scene.rs::update_character` applies expression, pose and eyes before gathering render vertices. `look.rs` treats a render mesh as a skin-bake candidate. `export.rs::character_glb` builds body and eye parts separately. GNM includes eyes and mouth geometry and seven UV tiles. Rendering through the current defaults risks overlapping textures or duplicate anatomy. |
| Persistence | `oxy-project/src/lib.rs` writes external v1 or embedded v2. `migrate` couples the embedded check to VERSION. `document.rs::load_project_contents` restores the home base for external projects. `reconcile` removes unknown parameters and incompatible morphs. The triangle fingerprint identifies connectivity only. A recipe requires its own validated load path. |
| Interchange | `oxy-io/src/oxybrush.rs::Link` records params, ground offset and vertex count. `oxb.rs` carries a subset of the sculpt format. A matching vertex count cannot reconstruct an arbitrary GNM reference or preserve a recipe. |

## Implementation sequence

Each numbered item should be independently reviewable. Paths below are relative to `crates/` unless otherwise indicated. Land steps 1–5 together before exposing the feature in a release.

### 1. Establish the import contract and a headless proof

- Add `docs/specs/gnm.md` from the behavior table. Resolve the asset policy in the ADR review. [Google's model card](https://huggingface.co/google/gnm-v4) declares Apache-2.0. CONTRIBUTING, CLEAN_ROOM and the ledger restrict project assets to original, CC0 or CC-BY. Document user-selected external inputs separately, including test use, attribution and derived project/export guidance. Get maintainer agreement before using original archives as fixtures or distributing any derived examples. Ship no models. Keep only original synthetic inputs in CI and record them in the ledger.
- Add `oxy-io/src/gnm/{mod,archive,template}.rs`, a narrowly configured ZIP dependency and `oxy gnm info <file.npz>` in `oxy-cli`. Report variant, version, counts, region coverage and available controls. No auto-download, Python, object arrays, pickle or archive extraction. Validate content independently of filename.
- Accept only the known v4.0 layouts. Start with Beta's 128 MiB compressed file limit, 65,536 vertices/quads, 128 group rows, 40,000 adjustable vertices and 384 channels per basis. Bound ZIP members, decompressed bytes, allocations and header sizes. Check overflow, duplicate entries/names, dtype, byte order, row order, lengths, finite values, unique region and valid indices. Return actionable errors.
- Read version, variant, template_vertex_positions, quads, quad_uvs, vertex_groups and vertex_group_names. Keep source order, split each quad on 0–2 and preserve open boundaries. Store region per quad and corner UVs. Derive tiles 1001–1007 from skin, left and right eye interior/exterior, teeth/gums and tongue. Check against Google's triangulated UDIM output. Convert V once for glTF convention. Use `RenderMesh::from_corners`, `matches` and `gather`. Keep axes and unit conversion explicit and validate left/right and winding.

**Exit** — synthetic valid and malformed fixtures in CI. Optional local tests verify the table's counts, 298 open boundary edges per head, 188 for Body, and zero mismatched position/UV corners across the three variants after accounting for triangle order. A bad optional basis may allow a clearly labeled neutral-only import.

### 2. Evaluate the shape once for all consumers

- Add `gnm/shape.rs` for immutable channel metadata and sparse rows. Read identity_names, expression_names, vertex_identity_basis and expression_basis in bounded rows. Accumulate template plus weighted identity and expression displacements in source order from neutral on each evaluation. Never accumulate slider changes on the last preview. Keep the model in an immutable shared allocation outside snapshots.
- Use −3 to +3 for ordinary components, 0 to 1 for OpenXR expressions and ±3 times the corresponding column norm of skeletal_pca_mapping for Body skel_* channels. Reject non-finite input and invalid ranges. Resolve by variant, channel family and exact source name. Avoid passing these values through the starter slider clamps or face transport.
- Return an ungrounded evaluated mesh and one documented placement transform. Ground Body once using its neutral/identity foot reference and center the head camera independently. Use the same transform for preview, save and GLB. Avoid a moving head when the jaw opens. Separate expression from identity so later rig refits use the identity shape.
- Add `oxy gnm export <file.npz> <out.glb>` with repeatable `--identity name=value` and `--expression name=value` for reproducible tests. Start with OpenXR Head, then run the same path for Head and Body.

**Exit** — compare zero, single, mixed, negative and reset cases against independent NumPy evaluation on local archives. Proposed maximum absolute per-coordinate error is 0.00001 m before placement. Beta #463 reports at most 1.19 × 10⁻⁷ m on its five-control samples. Measure load time, peak memory, drag latency and save size on Body before optimizing.

### 3. Make save, recovery and disable safe before wiring the tab

- Add a distinct project kind for GNM. Write **.oxyc v3 only for GNM** so older readers reject it safely. Keep v1 external and v2 embedded writers and readers. Replace the current VERSION equality shortcut with explicit per-version validation. Use the existing .oxyb v3 codec for an evaluated, unrigged, basis-free embedded snapshot with render UVs. Store region metadata and recipe alongside it in the project. No .oxyb layout change required for this design.
- Recipe v1 contains model version, variant, SHA-256 of the actual archive, channel schema fingerprint, topology, non-default named weights separated by family and placement. Store no model path, ZIP, basis rows or machine-specific cache. Validate the embedded snapshot and recipe before replacing the current document. Keep unknown recipe data intact in recovery or restrict to a separate recovery copy. Reject damaged geometry without disturbing the open character.
- In `oxy-app/src/document.rs` generalize the avatar worker, `replace_base`, home restoration and `finish_open` around a base kind. Extend `DocState`, equality, `content_key`, snapshot/cache, restore, dirty tracking, `build_project`, load, Save As and autosave. Share committed positions per undo step with a memory budget. Serialize the snapshot for the committed revision only. Undo/redo must still work after the source is released.
- Resolve the GNM kind before starter reconciliation in editor, recovery and CLI plugin open. Keep the baked snapshot as the active geometry when disabled, with its recipe untouched. On relink compare reconstructed positions to the saved snapshot before enabling editing. Replace positions from the neutral model, never add the recipe twice. Mismatches or dependent sculpt edits require a separate copy. Save atomically. File → New restores the original bundle.

**Exit** — round-trip old projects, new projects, missing and renamed archives, wrong file with the same topology, offline reopen/save/relink, unsaved changes, recovery, undo after disabling and failed loads. Older readers fail clearly on v3. Verify project size stays independent of the basis payload.

### 4. Wire the optional workspace into every entry point

- Add a small preferences file under `oxy_io::locate::user_dir_from_env`, honoring OXY_USER_DIR and portable installs. Use serde defaults and atomic writes. Missing/corrupt settings default to off with a diagnostic for malformed data. Changing visibility must never dirty a project. Keep preferences outside the replaceable Editor base.
- Add `RightMode::Gnm` and one filtered workspace list and action guard. Use them in `shell.rs` for width calculation, both mode selectors, options, panels and menus, in `commands.rs` for palette discovery and dispatch, and in `native_menu.rs` for Snapshot, rebuild and event handling. Include **Window → GNM workspace** even while off. Use a base-kind-aware fallback instead of forcing Pose for every embedded base.
- Add `gnm_ui.rs` and a dedicated NPZ chooser through `file_dialog.rs`. Keep macOS dialogs on the main thread. Support typed paths and Flatpak document portal access. Construct the model off-thread only on explicit choice. Retain the old character until validation succeeds. Show progress and cancellation.
- Key worker responses by document, model and revision. Keep at most one evaluation running and one latest request queued. Discard stale results on new/open/disable. Prevent saving, exporting or committing stale geometry. Cancel at row boundaries and release the model after cancellation. Test disabled startup without any file access to model directories.
- Gate incompatible commands across UI and plugin host. Initially offer GNM editing, navigation, project operations and static export on this base. Suppress starter randomization, presets, eye spheres, pose, expression transport, wardrobe, captured morphs and sculpt return until supported. Preserve the existing plugin API for normal projects. Document unsupported operations explicitly.

**Exit** — inspect screenshots at normal and narrow widths, exercise the macOS menu, palette, typed and native dialogs, restart persistence, repeated toggles, toggling mid-load or mid-drag and switching between starter, imported avatar and GNM. Opening a project never turns the switch on.

### 5. Verify static export and package the first alpha

Use a dedicated static geometry path in `oxy-io/src/export.rs` through `gltf::write_glb_scene`. Gather the committed positions and recomputed normals using the seam map. Split regions into parts with local UVs and distinct material slots for single-tile consumers. Preserve the source tile mapping in .oxyc. Use simple materials and check eye visibility through the outer surface. In `look.rs` and `scene.rs`, skip the starter skin rasterizer and generated eyeballs for this base, including on base switches. Ensure the viewport and GLB agree. Label export **Static mesh**. No skeleton or editable blendshapes in this release.

**Exit** — verify counts, scale, handedness, jaw movement, no duplicate eyes, mouth regions and UV orientation. Compare exported positions with the visible committed mesh after remapping seams. Require Khronos validator zero errors and zero warnings, inspect three.js renders, run the Blender/Godot checks with a static geometry expectation and retain existing rigged starter tests. Include export after deleting the local archive and disabling the workspace.

### Follow-up work with separate release gates

1. **Rigged Body.** Start with Google's `without_helper_joints()` 64-joint LBS reference. Reconstruct identity-dependent rest joints, eye centers and bone-aligned frames. Map to `oxy-rig` aux anchors and explicit bind orientations where needed. Do not derive native joint locations from surface motion alone. Quantify errors from `Influence::from_pairs` retaining four weights. Compare rest, shoulder, elbow, twist, gaze and mirrored poses to the same reference. Keep 88-joint swing-twist fidelity as a separate target. Follow ADR 0021 for shaped rest inverse binds, current pose and static baking. Require vertex and joint error reports and engine validation before enabling rig controls.
2. **Face, clothing and materials.** Start editable expression export with explicitly selected OpenXR channels. Validate neutral plus deltas against the baked result and cap output size. Map starter presets only after validating semantics. Author or rebind clothes against Body skin alone, test clipping and occlusion, and keep derived bindings scoped to the correct base. Add tile-aware materials before enabling skin painting or baking.
3. **Optional sculpt bridge.** Extend the .oxylink.json sidecar with a version, model identity, topology, placement and an exact sent-shape reference recoverable without the NPZ. Keep .oxb interoperable with Stable and Beta. Verify VMAP/connectivity, subtract the sent reference and store returned deltas as a separate layer. Preserve the original recipe. Reordered geometry should round-trip, remeshed returns should only become separate accessories/copies. Test with the workspace disabled and prevent changes to hidden controls. No dependency on #464.
4. **Automation and fitting.** Add capability discovery and additive methods to the shared plugin dispatcher, Python SDK and PLUGINS guide if requested. Address photo fitting in its own proposal with local checkpoint, consent, data retention and platform requirements.

## Release runbook

**Verified baseline.** The Git tag [v0.0.3-alpha](https://github.com/crisprintsstuff/OxyCharacter/releases/tag/v0.0.3-alpha) resolves to the reviewed main commit. GitHub lists it as a published prerelease on 2026-12-10 UTC with seven assets. The release notes and changelog use the preparation date 2026-12-09. The roadmap's release gap still describes v0.0.2-alpha as prepared. Correct it in the next docs update. The PLAN's parameter-only description also needs the embedded-base exception from ADR 0019. Its milestone outline predates the completed M6.

**For each implementation PR** use a feature branch, signed-off commits, the repository PR template, current ROADMAP date/status, CHANGELOG Unreleased, tests and source log. Update README, PLAN, TESTING, the spec, ADR and ledger with relevant behavior. Keep this proposal marked proposed until accepted. Do not rewrite historical release notes.

1. **CI and evidence.** Run the existing Linux formatting, Clippy and workspace tests and macOS locked editor check. Add synthetic NPZ, project migration and UI switch tests to ordinary CI. Use an isolated OXY_USER_DIR. Keep real-data tests opt-in and report skips. Suggested additional commands after implementation follow.

   ```sh
   cargo fmt --all --check &&
   cargo clippy --workspace --all-targets -- -D warnings &&
   cargo test --workspace
   cargo check --locked -p oxy-app --all-targets
   OXY_MAKEHUMAN_DATA=assets/cache/makehuman/makehuman/data cargo test --workspace --release
   OXY_GNM_DIR=/path/to/v4_0 cargo test --workspace --release gnm_ -- --ignored --nocapture
   ```

2. **Prepare a release PR.** Use the next available version (candidate v0.0.4-alpha). Bump the workspace and lockfile. Date the changelog and restore an empty Unreleased section. Update ROADMAP, README package references, INSTALL.txt where needed, Flatpak AppStream development entry (e.g. 0.0.4~alpha) and exact `docs/release-notes/<tag>.md` with hero screenshot, install steps, switch, official model link, static limitations, relinking and older-reader warning. Use original synthetic imagery until derived example rights are settled.
3. **Dry-run Release on that branch.** [release.yml](../../.github/workflows/release.yml) builds the pinned CC0 starter once using `tools/release/makehuman.rev` and `tools/fetch-assets.sh`. Keep the pin and download policy unchanged. Build locked editor and CLI binaries, then run package.sh and verify.sh. Add an assertion excluding NPZ/model payloads and test a synthetic file from outside the package. Manual runs upload Actions artifacts only. Check the tag and notes explicitly in preflight because the workflow enforces those checks only on a release event.
4. **Check all six outputs.** Windows portable ZIP and Inno Setup EXE must retain GUI/console subsystems, install and uninstall checks. Verify both architectures of the universal macOS DMG and the chooser on a desktop. Preserve optional Developer ID signing and notarization, otherwise document ad-hoc signing. Keep Linux tar.gz/AppImage glibc ≤2.39 and Xvfb smoke tests. Flatpak is built from the verified tarball. Check portal-based open/relink and sandbox data persistence without expanding permissions. Retain packaged `oxy info makehuman.oxyb` from another directory and test the starter with GNM off.
5. **Publish only after review.** A maintainer merges to main and publishes a prerelease at the matching v-prefixed tag on that commit. Tag push alone does not run Release. Verify the six files plus SHA256SUMS.txt and the tagged notes after the checksums job attaches them. Confirm the source tag points at main manually. The workflow checks version equality without checking branch ancestry.
6. **Recovery.** If a regression appears, users can turn off GNM and retain the snapshot. For a severe fault, ship a patch disabling new imports while retaining the v3 reader and safe Save As. Keep previous installers available for v1/v2 users. Warn that downgrading cannot open v3. Never silently convert v3 to a starter project.

## Review coverage and limits

Reviewed the 48 tracked Markdown files at the baseline, including the root guides and templates, source and asset policies, PLAN, ROADMAP, PLUGINS, TESTING, all 21 existing ADRs, specs, three release notes, SDK and validation guides. Cross-checked the affected Rust paths, both Actions workflows, install instructions, release scripts and Flatpak metadata. ADRs 0001–0007 govern core, topology, bridge, rig, materials and dialogs. ADRs 0008–0015 cover shell, fitting, packages, plugins, expressions and saved edits. ADRs 0016–0021 cover imported bases, pose tools and export.

The original planning review was a source and release review. No model archives were downloaded, no application or package was built, and no device, engine or real-model test was run for this proposal. All exit checks above are implementation requirements or proposed thresholds, not measured OxyCharacter results.
