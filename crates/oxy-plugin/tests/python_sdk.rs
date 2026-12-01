//! Runs real Python plugins against the SDK in `python/` (skipped without Python).

use std::path::PathBuf;

use oxy_io::glam::Vec3;
use oxy_io::{AssetMeta, CharacterAsset};
use oxy_mesh::{Mesh, MorphTarget, MorphableMesh};
use oxy_plugin::api::SimpleHost;
use oxy_plugin::runner::{python_available, run_blocking, spawn};

fn host() -> SimpleHost<'static> {
    let base = Mesh::new(
        vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z],
        vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    )
    .unwrap();
    let catalog = oxy_morph::Catalog {
        params: vec![oxy_morph::ParamDef {
            id: "nose".into(),
            label: "Nose".into(),
            group: vec!["Head".into(), "Nose".into()],
            min: 0.0,
            max: 1.0,
            default: 0.0,
            mirror: None,
            ends: None,
        }],
        sliders: vec![oxy_morph::Slider::Unipolar {
            id: "nose".into(),
            target: "nose".into(),
        }],
        layers: vec![],
    };
    SimpleHost::new(CharacterAsset {
        meta: AssetMeta {
            name: "tetra".into(),
            ..Default::default()
        },
        mesh: MorphableMesh {
            base,
            targets: vec![MorphTarget::new("nose", vec![3], vec![Vec3::Z])],
            aux: vec![],
        },
        catalog,
        rig: None,
        render: None,
    })
}

fn sdk() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../python")
}

fn script(name: &str, body: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oxy-plugin-py-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

#[test]
fn python_plugin_round_trip() {
    if !python_available() {
        eprintln!("python not available; skipping");
        return;
    }
    let path = script(
        "roundtrip.py",
        r#"
import oxycharacter, sys
app = oxycharacter.attach()
print("hello from print")          # must not corrupt the protocol
assert app.info["api_version"] == 1 and app.info["host"] == "cli"
app.set_params(nose=0.75)
assert app.get("nose") == {"nose": 0.75}
try:
    app.set_params(bogus=1)
    raise SystemExit("expected an error")
except oxycharacter.PluginError as e:
    assert e.code == -32602, e.code
m = app.measure()
assert abs(m["depth"] - 1.75) < 1e-5, m
app.set_material(eyes={"iris": [0.1, 0.2, 0.3]})
sid = app.add_morph("Lift", indices=[1], deltas=[[0, 0.5, 0]], value=0.5)
e = app.set_expression(preset="smile", units={"mouth-open": 0.25}, gaze=(10, 2))
assert e["units"]["mouth-open"] == 0.25 and e["gaze"] == [10, 2], e
assert app.expression() == e
app.notify(f"made {sid} with args {sys.argv[1:]}")
"#,
    );
    let mut h = host();
    let child = spawn(&path, Some(&sdk()), &["one".into(), "two".into()]).unwrap();
    let mut log = Vec::new();
    let done = run_blocking(child, &mut h, |l| log.push(l.to_owned())).unwrap();
    assert!(done.status.success(), "plugin failed: {log:?}");
    assert!(log.iter().any(|l| l == "hello from print"), "{log:?}");
    assert_eq!(h.params["nose"], 0.75);
    assert_eq!(h.material.eyes.iris, [0.1, 0.2, 0.3]);
    assert_eq!(h.params["custom/lift"], 0.5);
    assert_eq!(h.expression.get("mouth-open"), 0.25);
    assert_eq!(h.expression.gaze, [10.0, 2.0]);
    assert_eq!(h.notes, vec!["made custom/lift with args ['one', 'two']"]);
}

#[test]
fn failing_plugin_reports_status_and_traceback() {
    if !python_available() {
        return;
    }
    let path = script(
        "boom.py",
        "import oxycharacter\noxycharacter.attach()\nraise RuntimeError('boom')\n",
    );
    let mut h = host();
    let mut log = Vec::new();
    let done = run_blocking(spawn(&path, Some(&sdk()), &[]).unwrap(), &mut h, |l| {
        log.push(l.to_owned())
    })
    .unwrap();
    assert!(!done.status.success());
    assert!(
        log.iter().any(|l| l.contains("RuntimeError: boom")),
        "{log:?}"
    );
}

#[test]
fn character_creator_python_uses_actual_avatar_and_skeleton_data() {
    use oxy_plugin::runner::{spawn_with_mode, ScriptMode};

    if !python_available() {
        return;
    }
    let path = script(
        "avatar_report.py",
        r#"
import RLPy
import sys
assert sys.argv[1:] == ["report"]
avatar, = RLPy.RScene.GetAvatars()
assert isinstance(avatar, RLPy.RIAvatar)
assert RLPy.RScene.GetSelectedObjects() == [avatar]
assert RLPy.RScene.FindObject(RLPy.EObjectType_Avatar, "tetra") is avatar
assert avatar.GetName() == "tetra"
assert RLPy.RScene.GetAvatars(RLPy.EAvatarType_Standard) == []
skeleton = avatar.GetSkeletonComponent()
root = skeleton.GetRootBone()
assert root.GetName() == "pelvis" and root.GetParent() is None
child, = root.GetChildren()
assert child.GetParent() is root and child.GetChildren() is None
assert [x.GetName() for x in skeleton.GetMotionBones()] == ["pelvis", "spine"]
print("reported tetra skeleton")
"#,
    );
    let mut h = host();
    h.asset.rig = Some(oxy_rig::Rig {
        joints: ["base", "middle", "top"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| oxy_rig::Joint {
                name: name.into(),
                anchor: vec![(i as u32, 1.0)],
            })
            .collect(),
        bones: vec![
            oxy_rig::Bone {
                name: "pelvis".into(),
                parent: None,
                head: 0,
                tail: 1,
                roll_plane: None,
            },
            oxy_rig::Bone {
                name: "spine".into(),
                parent: Some(0),
                head: 1,
                tail: 2,
                roll_plane: None,
            },
        ],
        ..Default::default()
    });
    let child = spawn_with_mode(
        &path,
        Some(&sdk()),
        &["report".into()],
        ScriptMode::CharacterCreator,
    )
    .unwrap();
    let mut log = Vec::new();
    let done = run_blocking(child, &mut h, |line| log.push(line.to_owned())).unwrap();
    assert!(done.status.success(), "{log:?}");
    assert_eq!(done.calls, 2);
    assert!(log.iter().any(|line| line == "reported tetra skeleton"));
}

#[test]
fn runs_unpacked_plugin_entry_and_reports_unsupported_calls() {
    use oxy_plugin::runner::{spawn_with_mode, ScriptMode};
    if !python_available() {
        return;
    }
    let parent = std::env::temp_dir().join(format!("oxy-cc-package-{}", std::process::id()));
    std::fs::create_dir_all(&parent).unwrap();
    std::fs::write(parent.join("support.py"), "TITLE = 'plugin initialized'\n").unwrap();
    std::fs::write(
        parent.join("main.py"),
        r#"
import RLPy
from .support import TITLE
from support import TITLE as loose_import
rl_plugin_info = {"ap": "Character Creator", "ap_version": "5.0"}
def initialize_plugin():
    assert TITLE == loose_import
    print(TITLE)
    RLPy.RUi
"#,
    )
    .unwrap();
    let child = spawn_with_mode(&parent, Some(&sdk()), &[], ScriptMode::CharacterCreator).unwrap();
    let mut log = Vec::new();
    let done = run_blocking(child, &mut host(), |line| log.push(line.to_owned())).unwrap();
    assert!(!done.status.success(), "{log:?}");
    assert!(
        log.iter().any(|line| line == "plugin initialized"),
        "{log:?}"
    );
    assert!(
        log.iter()
            .any(|line| line.contains("RLPy.RUi is unavailable")),
        "{log:?}"
    );

    let error = spawn_with_mode(
        &parent.join("native.dll"),
        Some(&sdk()),
        &[],
        ScriptMode::CharacterCreator,
    )
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    std::fs::remove_dir_all(parent).unwrap();
}
