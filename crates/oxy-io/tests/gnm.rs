#[path = "support/gnm.rs"]
mod fixture;
use fixture::model;
use oxy_io::gnm::{self, Shape};
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("oxy-gnm-{}-{name}", std::process::id()))
}

#[test]
fn gnm_shape_preserves_source_order_and_exports_separate_uv_tiles() {
    let path = tmp("valid.npz");
    model(&path, "");
    let shape = Shape::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let mut asset = shape.template().clone();
    assert_eq!(
        asset.mesh.base.indices,
        [0, 1, 2, 2, 3, 0, 4, 5, 6, 6, 7, 4]
    );
    let render = asset.render.as_ref().unwrap();
    assert!(render.matches(&asset.mesh.base));
    assert_eq!(render.uvs[4], [6., 1.]);
    let mut recipe = shape.neutral();
    recipe.identity.insert("face_000".into(), -2.);
    recipe.expression.insert("jaw_drop".into(), 0.5);
    let edited = shape.evaluate(&recipe).unwrap();
    assert_eq!(edited[0].x, -0.125);
    assert_eq!(edited[1..], asset.mesh.base.positions[1..]);
    assert_eq!(
        shape.evaluate(&shape.neutral()).unwrap(),
        asset.mesh.base.positions
    );
    recipe.expression.insert("jaw_drop".into(), -0.1);
    assert!(shape.evaluate(&recipe).is_err());
    recipe = shape.neutral();
    recipe.sha256[0] ^= 1;
    assert!(shape.evaluate(&recipe).is_err());
    asset.mesh.base.positions = edited;
    let out = tmp("test.glb");
    gnm::export(&asset, &out).unwrap();
    assert!(gnm::export(&asset, &out).is_err());
    let glb = gltf::Gltf::open(&out).unwrap();
    assert_eq!(glb.meshes().count(), 2);
    assert_eq!(glb.skins().count(), 0);
    std::fs::remove_file(out).unwrap();
}

#[test]
fn gnm_rejects_bad_geometry_and_separates_optional_bases() {
    let path = tmp("bad.npz");
    for damage in ["index", "ambiguous", "basis"] {
        model(&path, damage);
        assert_eq!(gnm::template(&path).is_ok(), damage == "basis");
        assert!(Shape::read(&path).is_err());
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn gnm_standard_expressions_are_signed_and_body_uses_skeletal_column_scales() {
    for variant in ["body", "head"] {
        let path = tmp(variant);
        fixture::variant_model(&path, variant, "");
        let shape = Shape::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let mut recipe = shape.neutral();
        recipe.expression.insert("jaw_drop".into(), -1.);
        assert_eq!(shape.evaluate(&recipe).unwrap()[0].x, -0.25);
        if variant == "body" {
            recipe.identity.insert("skel_0".into(), 0.5);
            assert_eq!(shape.evaluate(&recipe).unwrap()[0].x, -0.1875);
            recipe.identity.insert("skel_1".into(), 0.5);
            assert!(shape.evaluate(&recipe).is_err());
        }
    }
}

#[test]
#[ignore = "requires local GNM v4.0 archives in OXY_GNM_DIR"]
fn gnm_original_heads() {
    let dir = PathBuf::from(std::env::var_os("OXY_GNM_DIR").expect("set OXY_GNM_DIR"));
    for (name, vertices, quads, ids, expr) in [
        ("head", 17821, 17662, 253, 383),
        ("openxr_head", 17821, 17662, 126, 68),
    ] {
        check_original(&dir, name, vertices, quads, ids, expr);
    }
}

#[test]
#[ignore = "requires local gnm_body.npz in OXY_GNM_DIR"]
fn gnm_original_body() {
    let dir = PathBuf::from(std::env::var_os("OXY_GNM_DIR").expect("set OXY_GNM_DIR"));
    check_original(&dir, "body", 37105, 37000, 352, 383);
}

fn check_original(
    dir: &std::path::Path,
    name: &str,
    vertices: usize,
    quads: usize,
    ids: usize,
    expr: usize,
) {
    let start = std::time::Instant::now();
    let shape = Shape::read(&dir.join(format!("gnm_{name}.npz"))).unwrap();
    let load = start.elapsed();
    let mesh = &shape.template().mesh.base;
    assert_eq!(
        (mesh.vertex_count(), mesh.indices.len() / 6),
        (vertices, quads)
    );
    assert_eq!(shape.identity_count(), ids);
    assert_eq!(shape.channels().len(), ids + expr);
    assert_eq!(shape.evaluate(&shape.neutral()).unwrap(), mesh.positions);

    let mut edges = std::collections::HashMap::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    let open = edges.values().filter(|&&count| count == 1).count();
    assert_eq!(open, if name == "body" { 188 } else { 298 });

    let mut recipe = shape.neutral();
    for channel in shape.channels().iter().take(8) {
        let value = channel.range.start() * 0.1;
        recipe.identity.insert(channel.name.clone(), value);
    }
    let expression = &shape.channels()[ids];
    let mut pose = gnm::BodyPose::new();
    if name == "body" {
        assert_eq!(shape.bones().len(), 64);
        gnm::add_rotation(&mut pose, "left_elbow=60,0,0").unwrap();
    }
    let mut times = Vec::new();
    for i in 0..101 {
        let weight = i as f32 / 100.;
        recipe.expression.insert(expression.name.clone(), weight);
        let start = std::time::Instant::now();
        let positions = shape.posed(&recipe, &pose).unwrap().positions;
        times.push(start.elapsed());
        assert!(positions.iter().all(|p| p.is_finite()));
    }
    times.sort();
    let (median, p95) = (times[50], times[95]);
    eprintln!("{name} load {load:?}, evaluate median {median:?}, p95 {p95:?}");
    assert_eq!(shape.evaluate(&shape.neutral()).unwrap(), mesh.positions);

    let options = gnm::ExportOptions {
        rigged: name == "body",
        blendshapes: shape
            .expressions()
            .iter()
            .take(gnm::MAX_BLENDSHAPES)
            .map(|c| c.name.clone())
            .collect(),
    };
    let output = tmp(&format!("original-{name}.glb"));
    shape
        .export_editable(&recipe, &pose, &options, &output)
        .unwrap();
    let bytes = std::fs::read(&output).unwrap();
    std::fs::remove_file(output).unwrap();
    let glb = gltf::Gltf::from_slice(&bytes).unwrap();
    assert_eq!(glb.skins().count(), usize::from(options.rigged));
    for mesh in glb.meshes() {
        let weights = mesh.weights().unwrap();
        assert_eq!(weights.len(), gnm::MAX_BLENDSHAPES);
        assert_eq!(weights[0], 1.);
        assert_eq!(
            mesh.primitives().next().unwrap().morph_targets().count(),
            weights.len()
        );
    }
}

#[test]
fn gnm_body_refits_anchors_and_preserves_all_skin_weights() {
    use oxy_io::glam::Vec3;
    let path = tmp("body-controls");
    fixture::variant_model(&path, "body", "");
    let shape = Shape::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let mut recipe = shape.neutral();
    let mut pose = gnm::BodyPose::new();
    let rest = shape.posed(&recipe, &pose).unwrap();
    assert_eq!(rest.positions, shape.placed(&recipe).unwrap());
    assert_eq!(rest.joints.len(), 64);
    gnm::add_rotation(&mut pose, "left_elbow=0,0,90").unwrap();
    let bent = shape.posed(&recipe, &pose).unwrap();
    assert!(bent.joints[2].abs_diff_eq(Vec3::Y, 1e-5));
    assert!(bent.positions[1].abs_diff_eq(Vec3::Y, 1e-5));
    assert!(bent.positions[2].abs_diff_eq(Vec3::new(0.68, 1., 0.), 1e-5));
    assert!((bent.four_weight_error - 0.32).abs() < 1e-5);
    pose.clear();
    gnm::add_rotation(&mut pose, "control_6=0,90,0").unwrap();
    assert!(shape.posed(&recipe, &pose).unwrap().positions[3].abs_diff_eq(Vec3::Z, 1e-5));
    pose.clear();
    recipe.identity.insert("skel_0".into(), 0.25);
    let shaped = shape.posed(&recipe, &pose).unwrap();
    assert_eq!(shaped.joints[1], Vec3::X * 0.125);
    assert_eq!(shaped.joints[3], Vec3::X * 0.0625);
    recipe.expression.insert("jaw_drop".into(), 0.4);
    assert_eq!(shape.posed(&recipe, &pose).unwrap().joints, shaped.joints);
    assert!(gnm::add_rotation(&mut pose, "hips=NaN,0,0").is_err());
    assert!(gnm::add_rotation(&mut pose, "hips=0,0,181").is_err());
    gnm::add_rotation(&mut pose, "unknown=0,0,0").unwrap();
    assert!(shape.posed(&recipe, &pose).is_err());
}

#[test]
fn gnm_invalid_control_arrays_fail_and_missing_rig_still_allows_shaping() {
    let path = tmp("body-rig-invalid");
    for fault in ["duplicate", "parent", "rotation", "weight"] {
        fixture::variant_model(&path, "body", fault);
        assert!(Shape::read(&path).is_err(), "{fault}");
    }
    for variant in ["body", "head", "openxr_head"] {
        fixture::variant_model(&path, variant, "no_rig");
        let shape = Shape::read(&path).unwrap();
        assert!(shape.bones().is_empty());
        let pose = [("hips".into(), [10., 0., 0.])].into();
        assert!(shape.posed(&shape.neutral(), &pose).is_err());
        assert!(shape.posed(&shape.neutral(), &Default::default()).is_ok());
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn gnm_selected_expressions_keep_source_order_defaults_and_unselected_edits() {
    let input = tmp("native-head.npz");
    model(&input, "");
    let shape = Shape::read(&input).unwrap();
    std::fs::remove_file(input).unwrap();
    let mut recipe = shape.neutral();
    recipe.identity.insert("face_000".into(), -1.);
    recipe.expression.insert("jaw_drop".into(), 0.5);
    recipe.expression.insert("smile".into(), 0.75);
    let options = gnm::ExportOptions {
        blendshapes: ["blink".into(), "jaw_drop".into()].into(),
        rigged: false,
    };
    let out = tmp("native-head.glb");
    let export = || shape.export_editable(&recipe, &Default::default(), &options, &out);
    export().unwrap();
    assert!(export().is_err());
    let bytes = std::fs::read(&out).unwrap();
    std::fs::remove_file(out).unwrap();
    let glb = gltf::Gltf::from_slice(&bytes).unwrap();
    let raw = gltf::Glb::from_slice(&bytes).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&raw.json).unwrap();
    assert_eq!(glb.skins().count(), 0);
    let expected = shape.placed(&recipe).unwrap();
    for mesh in glb.meshes() {
        assert_eq!(
            json["meshes"][mesh.index()]["extras"]["targetNames"],
            serde_json::json!(["jaw_drop", "blink"])
        );
        assert_eq!(mesh.weights().unwrap(), &[0.5, 0.]);
        let primitive = mesh.primitives().next().unwrap();
        let reader = primitive.reader(|_| glb.blob.as_deref());
        let deltas: Vec<_> = reader
            .read_morph_targets()
            .map(|(d, _, _)| d.unwrap().collect::<Vec<_>>())
            .collect();
        assert_eq!(deltas.len(), 2);
        for (v, p) in reader.read_positions().unwrap().enumerate() {
            let index = mesh.index() * 4 + v;
            assert_eq!(p[0] + 0.5 * deltas[0][v][0], expected[index].x);
            assert_eq!(deltas[1][v][0], if index == 1 { 0.125 } else { 0. });
            if index == 0 {
                assert_eq!(p[0], 0.25);
                assert_eq!(deltas[0][0][0], 0.25);
            }
        }
    }
}

#[test]
fn gnm_rigged_body_has_shaped_inverse_binds_and_initial_pose() {
    let input = tmp("native-body.npz");
    fixture::variant_model(&input, "body", "");
    let shape = Shape::read(&input).unwrap();
    std::fs::remove_file(input).unwrap();
    let mut recipe = shape.neutral();
    recipe.identity.insert("skel_0".into(), 0.25);
    recipe.expression.insert("jaw_drop".into(), -1.25);
    let pose = [("left_elbow".into(), [0., 0., 90.])].into();
    let mut options = gnm::ExportOptions {
        blendshapes: ["jaw_drop".into()].into(),
        rigged: false,
    };
    let out = tmp("native-body.glb");
    assert!(shape
        .export_editable(&recipe, &pose, &options, &out)
        .is_err());
    assert!(!out.exists());
    options.rigged = true;
    shape
        .export_editable(&recipe, &pose, &options, &out)
        .unwrap();
    let glb = gltf::Gltf::open(&out).unwrap();
    std::fs::remove_file(out).unwrap();
    let skin = glb.skins().next().unwrap();
    assert_eq!(skin.joints().count(), 64);
    let elbow = skin.joints().nth(1).unwrap();
    assert_eq!(elbow.name(), Some("left_elbow"));
    let (t, q, _) = elbow.transform().decomposed();
    assert_eq!(t, [0.125, 0., 0.]);
    assert!((q[2] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
    let bind = skin
        .reader(|_| glb.blob.as_deref())
        .read_inverse_bind_matrices()
        .unwrap()
        .nth(1)
        .unwrap();
    assert_eq!(bind[3], [-0.125, 0., 0., 1.]);
    for mesh in glb.meshes() {
        assert_eq!(mesh.weights().unwrap(), &[-1.25]);
        let primitive = mesh.primitives().next().unwrap();
        let reader = primitive.reader(|_| glb.blob.as_deref());
        let joints = reader.read_joints(0).unwrap().into_u16().nth(1).unwrap();
        assert_eq!(joints[0], u16::from(mesh.index() == 0));
        assert_eq!(
            reader.read_weights(0).unwrap().into_f32().nth(1).unwrap(),
            [1., 0., 0., 0.]
        );
        if mesh.index() == 0 {
            assert_eq!(
                reader.read_positions().unwrap().nth(1).unwrap(),
                [1., 0., 0.]
            );
        }
    }
}

#[test]
fn gnm_invalid_editable_requests_create_no_output() {
    let input = tmp("invalid-options.npz");
    model(&input, "");
    let shape = Shape::read(&input).unwrap();
    std::fs::remove_file(input).unwrap();
    let out = tmp("invalid-options.glb");
    let mut options = gnm::ExportOptions::default();
    let export = |opts: &gnm::ExportOptions| {
        shape.export_editable(&shape.neutral(), &Default::default(), opts, &out)
    };
    assert!(export(&options).is_err());
    options.rigged = true;
    assert!(export(&options).is_err());
    options.rigged = false;
    options.blendshapes.insert("face_000".into());
    assert!(export(&options).is_err());
    options.blendshapes = (0..=gnm::MAX_BLENDSHAPES)
        .map(|i| format!("expr_{i}"))
        .collect();
    assert!(export(&options).unwrap_err().to_string().contains("68"));
    assert!(!out.exists());
}
