# Testing OxyCharacter

What to run, and how to check the things unit tests can't see. Agents: also
read [AGENTS.md](../AGENTS.md).

## 1. Always

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Unit tests use tiny synthetic meshes and need no assets.

## 2. Real data

```bash
tools/fetch-assets.sh        # sparse checkout of CC0 MakeHuman data → assets/generated/makehuman.oxyb
OXY_MAKEHUMAN_DATA=assets/cache/makehuman/makehuman/data cargo test --workspace --release
```

The gated tests in `crates/oxy-io/tests/roundtrip.rs` check the importer
(sensible heights, every slider resolves, mirrors exist), the rig (validates,
joints inside the body, refits with height, identity pose = rest mesh) and the
rigged export (re-read with the `gltf` crate: world bind × inverse bind =
identity, weights sum to 1, T-pose arms level) and expressions (34 units,
jaw open lowers the chin, transport is the identity on the base shape and
stays close on the default one, named sparse blendshapes in the export). Without the variable they
print "skipping" and pass.

## 3. Headless editor screenshots

```bash
Xvfb :99 -screen 0 1920x1080x24 &        # once
export DISPLAY=:99 VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
export OXY_USER_DIR=$(mktemp -d)         # keep runs out of ./user
cargo build --release -p oxy-app
B=./target/release/oxycharacter
$B --screenshot full.png --frames 40
$B --select Head/Nose --hover nose/nose-scale-horiz-decr-incr --head --screenshot nose.png
$B --pose-tab --pose wave --skeleton --screenshot pose.png
$B --export-tab --pose wave --screenshot export.png
$B --wardrobe-tab --wear tee,pants,hair --screenshot wardrobe.png
$B --pose wave --wear tee,pants,hair --screenshot wardrobe-pose.png
$B --face-tab --head --expression surprise --gaze 20,5 --screenshot face.png --frames 60
$B --set gender=0.1 --save-as $OXY_USER_DIR/p.oxyc --screenshot a.png
$B --open $OXY_USER_DIR/p.oxyc --set age=0.8 --close --screenshot prompt.png   # unsaved-changes prompt
$B --dialog open --screenshot dialog.png --frames 40   # typed-path fallback (does not open a portal dialog)
```

`--frames N` takes the screenshot after N frames, then exits. **Look at the
image** after any UI or rendering change. Software rendering runs at ~10 FPS.

An installed binary does not use the working directory for the character
bundle. It looks beside the executable, then in a macOS app's `Resources` and
an AppImage's `usr/share/oxycharacter`, and only then at
`assets/generated/makehuman.oxyb`. A checkout (this repo, recognised by
`crates/oxy-app/Cargo.toml` and `tools/fetch-assets.sh`) still stores user
files in `./user`. Anywhere else, user files follow the platform data
directory unless a `portable` file sits next to the executable or
`OXY_USER_DIR` is set. See [ADR 0010](adr/0010-release-packages.md).

## 4. Exported glTF

```bash
cargo run --release -p oxy-cli -- export assets/generated/makehuman.oxyb /tmp/rest.glb
cargo run --release -p oxy-cli -- export assets/generated/makehuman.oxyb /tmp/tpose.glb --tpose
cargo run --release -p oxy-cli -- wardrobe assets/generated/makehuman.oxyb
cargo run --release -p oxy-cli -- export assets/generated/makehuman.oxyb /tmp/dressed.glb --wear tee,pants,hair --texture-size 256
cargo run --release -p oxy-cli -- export assets/generated/makehuman.oxyb /tmp/face.glb --tpose --expression smile --no-textures
cargo run --release -p oxy-cli -- export assets/generated/makehuman.oxyb /tmp/gaze.glb --gaze 20,5
cargo run --release -p oxy-cli -- export assets/generated/makehuman.oxyb /tmp/wave.glb --pose Wave --wear tee
cargo run --release -p oxy-cli -- export assets/generated/makehuman.oxyb /tmp/wave-static.glb --pose Wave --wear tee --no-skeleton
cd tools/validate-gltf && npm install
node validate.mjs /tmp/rest.glb /tmp/tpose.glb /tmp/face.glb /tmp/gaze.glb /tmp/wave.glb /tmp/wave-static.glb  # must be 0 errors, 0 warnings
cp /tmp/rest.glb . && node threejs-shot.cjs "rest.glb,rest.glb:bend" /tmp/three.png
```

The three.js render is an independent engine check: `:bend` rotates bones in
three.js, so a correct skin deforms smoothly. three.js strips `.` from node
names (`upperarm01.L` → `upperarm01L`).

Blender and Godot, headless, on the same kind of file (static, rigged rest,
T-pose, blendshape, textured, skinned accessory):

```bash
tools/check-gltf-engines/check.sh /tmp/oxy-gltf-engines
# Blender is required (`blender` or $BLENDER). Godot 4 is used when `godot` or $GODOT exists.
```

The script exports with `oxy` (including `--accessory hat.obj` and a one-vertex
custom morph), then checks bind-pose skinning, a posed arm, shape keys and
textures. It does not replace the Khronos validator or the three.js shot.

Unity and Unreal are still manual and have not been run.

## 4b. Plugins

```bash
cargo test -p oxy-plugin              # protocol, dispatcher, and real Python plugins (skipped without python3)
B=assets/generated/makehuman.oxyb
cargo run --release -p oxy-cli -- plugin $B examples/plugins/body_report.py
cargo run --release -p oxy-cli -- plugin $B examples/plugins/crowd_export.py -- /tmp/crowd 3
(cd tools/validate-gltf && node validate.mjs /tmp/crowd/*.glb)
./target/release/oxycharacter --head --run-plugin examples/plugins/pointed_ears.py --screenshot ears.png --frames 60
```

## 5. OxyBrush round trip

Build OxyBrush's CLI (`cargo build --release -p oxy-cli` in the OxyBrush repo,
binary `oxybrush-cli`), then:

```bash
oxy send-oxybrush assets/generated/makehuman.oxyb /tmp/c.oxb gender=1
oxybrush-cli info /tmp/c.oxb
oxybrush-cli convert /tmp/c.oxb /tmp/c2.oxb && cp /tmp/c.oxb.oxylink.json /tmp/c2.oxb.oxylink.json
oxy import-oxybrush assets/generated/makehuman.oxyb /tmp/c2.oxb       # → "body, unchanged"
```

For a real sculpt, drive OxyBrush's headless MCP server
(`oxybrush-cli mcp FILE.oxb`, LSP-style `Content-Length` framing over stdio):
`initialize`, then `tools/call` with `select_brush {"name":"draw"}`,
`set_brush {"size":6,"strength":0.35}`, `stroke {"space":"world","points":[[x,y,z],…]}`
(nose tip ≈ `[0, 1.58, 0.168]` m on the default body), optionally
`import {"path":"cap.obj"}`, then `save {"path":…}`. Importing the result
should report one MORPH and one ACCESSORY. Note that MCP `subdivide` is
destructive (not subdivision levels), so such a body comes back as an accessory
— that is correct behaviour.

In the desktop editor, choose **File → Send to OxyBrush Beta**. Sculpt the
body or add a piece in Beta, then choose **File → Send back to OxyCharacter**.
Check that the Character import dialog offers the sculpt as a morph and
the added piece as an accessory. Apply the return and verify the Custom
morph and Accessories shelf. For a scripted watch test, use
`--send-oxybrush-beta --frames 260 --screenshot …` to create the link
without launching the app, then save to the sent file from another process.

## 6. Release packages

`.github/workflows/release.yml` builds and attaches the archives after a
maintainer publishes a GitHub Release. A manual run uploads the packages to
Actions for verification. The Linux job extracts the tar.gz
and the AppImage and runs `oxy info` from another directory, then launches the
editor under Xvfb for a screenshot. A separate job builds and installs the Flatpak
from the verified Linux archive and runs `flatpak run --command=oxy
io.github.crisprintsstuff.OxyCharacter info makehuman.oxyb`. The Windows job checks that the editor
uses the Windows GUI subsystem and that `oxy.exe` keeps the console subsystem
in both packages. It also silent-installs, checks the shortcuts, runs
`oxy info`, and uninstalls. The macOS job
mounts the disk image, checks both architectures, and runs `oxy info` from
`Contents/MacOS`. That is not a substitute for opening the GUI on a Windows
or macOS desktop.

## 7. Reporting

In PRs and summaries, list which of the above you ran. Don't claim results for
steps you didn't run (real GPU, other OSes, other engines).

## 8. Optional GNM workspace

Run `cargo test --workspace gnm_` for synthetic archives, signed weights,
tiled geometry, project compatibility, workspace visibility and relinking.
For local original files named gnm_head.npz, gnm_openxr_head.npz and
gnm_body.npz, run the opt-in check below. Leave model files outside the repo.

```sh
export OXY_GNM_DIR=/path/to/v4_0
cargo test --release --locked -p oxy-io --test gnm -- --ignored --nocapture
```

Check the printed load times and median and 95th percentile timings for
101 evaluations. These exclude rendering. Measure peak resident memory
separately with `/usr/bin/time -v` on Linux for an individual CLI export.
Record CPU, build profile, archive and viewport frame rate during dragging.

For parity, use a development environment with NumPy, SciPy and the
[Google GNM Shape package](https://github.com/google/GNM/tree/69a73d4e70c0daacdb2af9e71cc8e52260868781/gnm/shape)
installed. The script reads only the specified local models. Run from
the repository root.

```sh
cargo build --release --locked -p oxy-cli
python tools/validate-gnm.py target/release/oxy "$OXY_GNM_DIR"
```

This compares the indexed corners of each exported GLB to Google's bind
pose and quad UDIM results after grounding and conversion to tile-local UVs.
It covers neutral, positive, negative, expression, mixed and Body skeletal
cases. Maximum coordinate error must be at most 0.00001 m, UV error at most
0.000001. Temporary exports are discarded. Record failures per variant.
Do not infer original-model parity from synthetic CI tests.

To test only the approved Body archive, run the following with the same
environment. These commands never fetch weights.

```sh
cargo test --release --locked -p oxy-io --test gnm gnm_original_body -- --ignored --nocapture
python tools/validate-gnm.py target/release/oxy "$OXY_GNM_DIR" --body-only
```

Body uses Google's `without_helper_joints()` as its reference. Compare 64
joint positions and every exported corner for rest, shoulder, elbow, twist,
gaze, mirrored arms, hand and leg poses. SciPy converts XYZ degrees to
rotation vectors. Each position component must agree within 0.00001 m.
Report the maximum additional Euclidean error if limited to four weights.
The Rust timing loop includes a bent elbow on Body.

In a scratch profile, enable the workspace and open a local Body.
Use `--gnm-rotate right_elbow=60,0,0 --pose-tab --skeleton` with the
editor's `--open` and screenshot flags for a scripted inspection. Verify
rotations survive shape edits, undo, saving v4, disabling and relinking.
Reset pose and check the next save is v3. Validate the baked GLB as in §4.

### Editable GNM export

With Node dependencies from §4 and a fresh scratch directory, compare
a rigged Body against three static references. Keep the unselected
expression constant. The first comparison checks the current pose and
default weight. The other two reset the skeleton and change the weight.

```bash
oxy_bin="$PWD/target/release/oxy"
check_dir="$PWD/tools/validate-gltf"
cd "$(mktemp -d)"
body_export() {
  "$oxy_bin" gnm export "$OXY_GNM_DIR/gnm_body.npz" "$1.glb" \
    --identity skel_spine_1=0.01 --expression left_eye_region_001=-0.4 "${@:2}"
}
pose=(--rotate right_elbow=60,0,0 --rotate left_arm=0,0,35 --rotate left_eye=10,0,0)
body_export rig "${pose[@]}" --rigged --blendshape left_eye_region_000 --expression left_eye_region_000=0.65
body_export baked "${pose[@]}" --expression left_eye_region_000=0.65
body_export rest
body_export changed --expression left_eye_region_000=-0.75
node "$check_dir/validate.mjs" *.glb
node "$check_dir/gnm.mjs" rig.glb baked.glb left_eye_region_000 rest.glb changed.glb -0.75
```

Require zero validator errors and warnings and a maximum vertex distance
under 0.00001 m in three.js for this case. Inspect the 64 joints and seven
skinned parts in Blender. On Head, repeat with a signed expression and no
rig. For OpenXR Head, use `--openxr`, check 68 targets per mesh and change
a weight within 0–1. In Godot compare the imported defaults to the generated
mesh instances. Check that disabling the workspace clears export choices
and that a saved snapshot still exports with no skin or targets.

#### Original Head verification

The 2026-12-27 Linux checks used the [recorded v4.0 archives](../assets/LICENSES.md)
and the Google reference revision above. For each Head, all five static
cases passed with a maximum coordinate error below 0.00000003 m. All
seven regions passed the UV tolerance. The following additional checks
ran locally outside ordinary CI.

- Export all 383 Head expressions in batches of up to 68 and the 68 OpenXR
  Head channels together. For each region, expand sparse position deltas,
  gather by the exported triangle indices and compare against the source
  expression basis in the same quad corner order as `validate-gnm.py`.
  Names, order and deltas matched exactly for all 105,972 corners per channel.
- Compare the editable mesh with a static export at the initial weights,
  after zeroing the selected weights and after changing one weight. Include
  a negative signed Head weight and an unselected expression. The largest
  three.js vertex distance was below 0.00000004 m. Blender 4.3.2 preserved
  the initial weights across all regions. The Khronos validator reported
  zero errors and warnings. The [Godot import caveat](specs/gnm.md#export-a-rig-or-facial-blendshapes)
  also applied to both original models.

### Workspace checks

Save a named preset, vary one group, apply the preset and undo. Try
loading it with another variant linked. Check that clay preview is absent
from exports and that both frame commands centre a standalone head.

Use a fresh OXY_USER_DIR. Check that GNM is absent from the mode menu,
palette and tabs. Toggle it via Window, choose a model, edit both lists,
undo, redo, save and disable. Restart with the archive moved. Check that
the GLB from the saved mesh matches the visible edit. Re-enable and try an
unrelated archive before relinking the renamed one. Verify Reset shape, New,
cancelling file selection and switching between starter and imported bases.
Inspect screenshots at both compact and full widths and validate a new GLB
as in §4. Also inspect the macOS menu and Flatpak portal on those platforms.
