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
fn gnm_original_archives() {
    let dir = PathBuf::from(std::env::var_os("OXY_GNM_DIR").expect("set OXY_GNM_DIR"));
    for (name, vertices, quads, ids, expr) in [
        ("head", 17821, 17662, 253, 383),
        ("openxr_head", 17821, 17662, 126, 68),
        ("body", 37105, 37000, 352, 383),
    ] {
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
        let mut times = Vec::new();
        for i in 0..101 {
            let weight = i as f32 / 100.;
            recipe.expression.insert(expression.name.clone(), weight);
            let start = std::time::Instant::now();
            let positions = shape.placed(&recipe).unwrap();
            times.push(start.elapsed());
            assert!(positions.iter().all(|p| p.is_finite()));
        }
        times.sort();
        let (median, p95) = (times[50], times[95]);
        eprintln!("{name} load {load:?}, evaluate median {median:?}, p95 {p95:?}");
        assert_eq!(shape.evaluate(&shape.neutral()).unwrap(), mesh.positions);
    }
}
