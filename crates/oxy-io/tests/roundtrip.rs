//! Cross-checks our writers against independent readers / real data.

use glam::Vec3;
use oxy_io::gltf::{write_glb, ExportMesh};

#[test]
fn glb_parses_with_gltf_crate() {
    let positions = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z];
    let normals = [Vec3::Y; 4];
    let indices = [0, 1, 2, 0, 2, 3];
    let mut bytes = Vec::new();
    let mesh = ExportMesh {
        name: "quad",
        positions: &positions,
        normals: &normals,
        indices: &indices,
        base_color: [0.8, 0.6, 0.5, 1.0],
        colors: None,
        ..Default::default()
    };
    write_glb(&mesh, &mut bytes).unwrap();

    let (doc, buffers, _) = gltf::import_slice(&bytes).expect("valid glb");
    let prim = doc.meshes().next().unwrap().primitives().next().unwrap();
    let reader = prim.reader(|b| Some(&buffers[b.index()]));
    let read: Vec<[f32; 3]> = reader.read_positions().unwrap().collect();
    assert_eq!(read, positions.map(|p| p.to_array()));
    let idx: Vec<u32> = reader.read_indices().unwrap().into_u32().collect();
    assert_eq!(idx, indices);
}

/// Runs against the real CC0 data when `OXY_MAKEHUMAN_DATA` points at a
/// MakeHuman `data` directory (see `tools/fetch-assets.sh`); skipped otherwise.
#[test]
fn imports_makehuman_data_if_available() {
    let Some(dir) = std::env::var_os("OXY_MAKEHUMAN_DATA") else {
        eprintln!("OXY_MAKEHUMAN_DATA not set; skipping");
        return;
    };
    let asset = oxy_io::makehuman::import(dir.as_ref()).unwrap();
    let cat = &asset.catalog;
    assert!(asset.mesh.base.vertex_count() > 10_000);
    assert!(cat.params.len() > 200);

    // UVs: a render mesh with seams, consistent with the base, UVs inside the unit square.
    let r = asset.render.as_ref().expect("render mesh with UVs");
    assert!(r.matches(&asset.mesh.base));
    assert!(
        r.vertex_count() > asset.mesh.base.vertex_count(),
        "seams split some vertices"
    );
    assert!(
        r.uvs.iter().flatten().all(|c| (-1e-4..=1.0001).contains(c)),
        "UVs in [0,1]"
    );

    // Neutral body is roughly human-sized; "tall" is taller than "short".
    let height = |h: f32| {
        let mut p = cat.defaults();
        p.insert("height".into(), h);
        let (w, missing) = oxy_morph::resolve(&asset.mesh, &cat.evaluate(&p));
        assert!(missing.is_empty(), "{missing:?}");
        let (lo, hi) = oxy_io::makehuman::bounds(&asset.mesh.evaluate(&w));
        hi.y - lo.y
    };
    let (short, neutral, tall) = (height(-1.0), height(0.0), height(1.0));
    assert!((1.4..2.0).contains(&neutral), "neutral height {neutral}");
    assert!(short < neutral && neutral < tall);

    // Every slider resolves to loaded targets, and mirrors exist.
    for p in &cat.params {
        for t in cat.targets_for(&p.id) {
            assert!(asset.mesh.target_index(t).is_some(), "{} -> {t}", p.id);
        }
        if let Some(m) = &p.mirror {
            assert!(cat.param(m).is_some(), "mirror {m} of {}", p.id);
        }
    }
}

#[test]
fn capture_reproduces_makehuman_shape_and_rig_if_available() {
    let Some(dir) = std::env::var_os("OXY_MAKEHUMAN_DATA") else {
        eprintln!("OXY_MAKEHUMAN_DATA not set; skipping");
        return;
    };
    let mut asset = oxy_io::makehuman::import(dir.as_ref()).unwrap();
    let sculpt = asset.add_custom_morph(&oxy_io::oxybrush::CustomMorph {
        id: "sculpt".into(),
        label: "Sculpt".into(),
        indices: vec![0],
        deltas: vec![Vec3::Y * 0.02],
        captured: None,
    });
    let mut params = asset.catalog.defaults();
    let defaults = asset.evaluate_full(&params);
    params.insert("height".into(), -0.7);
    params.insert("muscle".into(), 0.8);
    params.insert(sculpt.clone(), 0.4);
    let source = asset.evaluate_full(&params);
    assert_ne!(defaults.body, source.body);
    assert_ne!(defaults.joints, source.joints);
    let capture = asset
        .capture_shape(&params, "mix".into(), "Mix".into())
        .unwrap();
    assert!(!capture.captured.as_ref().unwrap().aux_indices.is_empty());
    asset.remove_param(&sculpt);
    let id = asset.add_custom_morph(&capture);
    let mut replay = asset.catalog.defaults();
    assert_eq!(asset.evaluate_full(&replay).body, defaults.body);
    replay.insert(id, 1.0);
    let replay = asset.evaluate_full(&replay);
    for (actual, expected) in [
        (&replay.body, &source.body),
        (&replay.aux, &source.aux),
        (&replay.joints, &source.joints),
    ] {
        assert_eq!(actual.len(), expected.len());
        for (a, b) in actual.iter().zip(expected) {
            assert!((a - b).length() < 1e-6, "{a} vs {b}");
        }
    }
}

#[test]
fn multi_mesh_glb_with_colors_parses() {
    let p = [Vec3::ZERO, Vec3::X, Vec3::Y];
    let n = [Vec3::Z; 3];
    let c = [[1.0, 0.0, 0.0, 1.0]; 3];
    let body = ExportMesh {
        name: "body",
        positions: &p,
        normals: &n,
        indices: &[0, 1, 2],
        base_color: [1.0; 4],
        colors: None,
        ..Default::default()
    };
    let hat = ExportMesh {
        name: "hat",
        positions: &p,
        normals: &n,
        indices: &[0, 2, 1],
        base_color: [1.0; 4],
        colors: Some(&c),
        ..Default::default()
    };
    let mut bytes = Vec::new();
    oxy_io::gltf::write_glb_scene(&[body, hat], None, &[], &mut bytes).unwrap();
    let (doc, buffers, _) = gltf::import_slice(&bytes).expect("valid glb");
    assert_eq!(doc.nodes().count(), 2);
    let hat = doc.meshes().nth(1).unwrap().primitives().next().unwrap();
    let colors: Vec<[f32; 4]> = hat
        .reader(|b| Some(&buffers[b.index()]))
        .read_colors(0)
        .unwrap()
        .into_rgba_f32()
        .collect();
    assert_eq!(colors, c);
}

/// Skeleton checks on the real CC0 data (skipped without `OXY_MAKEHUMAN_DATA`).
#[test]
fn makehuman_rig_refits_to_morphs_if_available() {
    let Some(dir) = std::env::var_os("OXY_MAKEHUMAN_DATA") else {
        eprintln!("OXY_MAKEHUMAN_DATA not set; skipping");
        return;
    };
    let asset = oxy_io::makehuman::import(dir.as_ref()).unwrap();
    let rig = asset.rig.as_ref().expect("default skeleton imported");
    rig.validate(asset.mesh.base.vertex_count(), asset.mesh.aux.len())
        .unwrap();
    assert!(rig.bones.len() > 100, "{} bones", rig.bones.len());
    for inf in &rig.skin {
        let s: f32 = inf.weights.iter().sum();
        assert!((s - 1.0).abs() < 1e-4, "every body vertex is weighted");
    }

    let head = rig.bone_index("head").unwrap();
    let knee = rig.bone_index("lowerleg01.L").unwrap();
    let eval = |h: f32| {
        let mut p = asset.catalog.defaults();
        p.insert("height".into(), h);
        asset.evaluate_full(&p)
    };
    let (short, tall) = (eval(-1.0), eval(1.0));
    let head_y = |e: &oxy_io::Evaluated| e.joints[rig.bones[head].head].y;
    assert!(
        head_y(&tall) > head_y(&short) + 0.1,
        "head joint rises with height"
    );

    // Joints stay inside the body's bounding box, and the knee is at roughly knee height.
    let (lo, hi) = oxy_io::makehuman::bounds(&tall.body);
    for j in &tall.joints {
        assert!(
            j.cmpge(lo - 0.02).all() && j.cmple(hi + 0.02).all(),
            "joint {j:?} outside body"
        );
    }
    let knee_h = tall.joints[rig.bones[knee].head].y / (hi.y - lo.y);
    assert!((0.2..0.35).contains(&knee_h), "knee at {knee_h} of height");

    // Bind pose with identity local rotations reproduces the mesh exactly.
    let bind = rig.bind_matrices(&tall.joints);
    let posed = rig.pose_matrices(&bind, &vec![oxy_io::glam::Quat::IDENTITY; rig.bones.len()]);
    let normals = asset.mesh.base.compute_normals(&tall.body);
    let (skinned, _) = rig.skin_points(&tall.body, &normals, &bind, &posed);
    let err = skinned
        .iter()
        .zip(&tall.body)
        .map(|(a, b)| a.distance(*b))
        .fold(0.0f32, f32::max);
    assert!(err < 1e-4, "bind-pose skinning error {err}");
}

#[test]
fn starter_shoulders_lift_with_the_arm_if_available() {
    use oxy_rig::pose::{follow_arm_elevation, preset, solve};
    let Some(dir) = std::env::var_os("OXY_MAKEHUMAN_DATA") else {
        return;
    };
    let asset = oxy_io::makehuman::import(dir.as_ref()).unwrap();
    let rig = asset.rig.as_ref().unwrap();
    let ev = asset.evaluate_full(&asset.catalog.defaults());
    let bind = rig.bind_matrices(&ev.joints);
    let neck = rig.bone_index("neck01").unwrap();
    for (name, lifted_sides) in [("T-pose", &["L", "R"][..]), ("Wave", &["R"][..])] {
        let mut local = solve(rig, &bind, preset(name).unwrap());
        let raw = rig.pose_matrices(&bind, &local);
        follow_arm_elevation(rig, &bind, &mut local, |_| false);
        let posed = rig.pose_matrices(&bind, &local);
        for side in ["L", "R"] {
            let arm = rig.bone_index(&format!("upperarm01.{side}")).unwrap();
            let lift = posed[arm].w_axis.y - raw[arm].w_axis.y;
            if lifted_sides.contains(&side) {
                assert!(lift > 0.01, "{name} {side}: shoulder lift was {lift}");
            } else {
                assert!(lift.abs() < 1e-5, "{name} {side}: lowered shoulder moved");
            }
            assert!(raw[arm].y_axis.abs_diff_eq(posed[arm].y_axis, 1e-5));
        }
        assert!(posed[neck].abs_diff_eq(raw[neck], 1e-5));

        let normals = asset.mesh.base.compute_normals(&ev.body);
        let (body, _) = rig.skin_points(&ev.body, &normals, &bind, &posed);
        assert!(body.iter().all(|p| p.is_finite()));
        if name == "T-pose" {
            let head = rig.bone_index("head").unwrap();
            let head_y = bind[head].w_axis.y;
            for side in ["L", "R"] {
                let clavicle = rig.bone_index(&format!("clavicle.{side}")).unwrap();
                let arm = rig.bone_index(&format!("upperarm01.{side}")).unwrap();
                let inner = bind[clavicle].w_axis;
                let shoulder = bind[arm].w_axis;
                let span = shoulder.x - inner.x;
                let mut sampled = 0;
                for [a, b, c] in asset.mesh.base.triangles() {
                    for (i, j) in [(a, b), (b, c), (c, a)] {
                        let (i, j) = (i as usize, j as usize);
                        let mid = (ev.body[i] + ev.body[j]) * 0.5;
                        let lateral = (mid.x - inner.x) / span;
                        if !(0.32..0.9).contains(&lateral)
                            || !(shoulder.y - 0.025..head_y - 0.025).contains(&mid.y)
                        {
                            continue;
                        }
                        let rest_length = ev.body[i].distance(ev.body[j]);
                        if rest_length < 0.001 {
                            continue;
                        }
                        sampled += 1;
                        let stretch = body[i].distance(body[j]) / rest_length;
                        assert!(
                            (0.65..1.55).contains(&stretch),
                            "{side} neckline edge {i}-{j} changed by a factor of {stretch}"
                        );
                    }
                }
                assert!(sampled > 100, "missing neckline coverage on {side}");
            }
        }
    }
}

/// Rigged export of the real character re-read with the `gltf` crate:
/// joint hierarchy × inverse bind = identity, weights normalised, T-pose arms
/// horizontal. Skipped without `OXY_MAKEHUMAN_DATA`.
#[test]
fn rigged_export_is_consistent_if_available() {
    use oxy_io::export::{character_glb, BindPose, ExportOptions};
    use oxy_io::glam::{Mat4, Quat, Vec3 as V};
    let Some(dir) = std::env::var_os("OXY_MAKEHUMAN_DATA") else {
        eprintln!("OXY_MAKEHUMAN_DATA not set; skipping");
        return;
    };
    let asset = oxy_io::makehuman::import(dir.as_ref()).unwrap();
    for pose in [BindPose::Rest, BindPose::TPose] {
        let mut bytes = Vec::new();
        let opts = ExportOptions {
            bind_pose: pose,
            ..Default::default()
        };
        character_glb(
            &asset,
            &asset.catalog.defaults(),
            &[],
            &Default::default(),
            &opts,
            &[],
            &[],
            &mut bytes,
        )
        .unwrap();
        let (doc, buffers, _) = gltf::import_slice(&bytes).expect("valid glb");
        let skin = doc.skins().next().expect("skin");
        let joints: Vec<_> = skin.joints().collect();
        assert_eq!(joints.len(), asset.rig.as_ref().unwrap().bones.len());

        // World transforms from the node hierarchy.
        let mut world = std::collections::HashMap::new();
        fn walk(n: gltf::Node, parent: Mat4, world: &mut std::collections::HashMap<usize, Mat4>) {
            let (t, r, s) = n.transform().decomposed();
            let m = parent
                * Mat4::from_scale_rotation_translation(
                    V::from(s),
                    Quat::from_array(r),
                    V::from(t),
                );
            world.insert(n.index(), m);
            for c in n.children() {
                walk(c, m, world);
            }
        }
        for n in doc.scenes().next().unwrap().nodes() {
            walk(n, Mat4::IDENTITY, &mut world);
        }
        let ibm: Vec<Mat4> = skin
            .reader(|b| Some(&buffers[b.index()]))
            .read_inverse_bind_matrices()
            .unwrap()
            .map(|m| Mat4::from_cols_array_2d(&m))
            .collect();
        for (j, ib) in joints.iter().zip(&ibm) {
            let err = (world[&j.index()] * *ib - Mat4::IDENTITY)
                .to_cols_array()
                .iter()
                .fold(0.0f32, |a, b| a.max(b.abs()));
            assert!(
                err < 1e-4,
                "{pose:?}: joint {:?} bind × IBM off by {err}",
                j.name()
            );
        }

        let prim = doc.meshes().next().unwrap().primitives().next().unwrap();
        // Textured body with UVs and tangents; eyes and four embedded images.
        assert!(
            prim.get(&gltf::Semantic::TexCoords(0)).is_some()
                && prim.get(&gltf::Semantic::Tangents).is_some()
        );
        assert!(prim
            .material()
            .pbr_metallic_roughness()
            .base_color_texture()
            .is_some());
        assert_eq!(doc.images().count(), 4);
        assert!(doc.meshes().any(|m| m.name() == Some("eye.L")));
        let r = prim.reader(|b| Some(&buffers[b.index()]));
        for w in r.read_weights(0).unwrap().into_f32() {
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        }
        if pose == BindPose::TPose {
            // Left wrist roughly level with the left shoulder.
            let name = |n: &str| {
                joints
                    .iter()
                    .find(|j| j.name() == Some(n))
                    .map(|j| world[&j.index()].w_axis.truncate())
                    .unwrap()
            };
            let (sh, wr) = (name("upperarm01.L"), name("wrist.L"));
            assert!(
                (wr.y - sh.y).abs() < 0.03 && wr.x > sh.x + 0.4,
                "T-pose arm: shoulder {sh:?} wrist {wr:?}"
            );
        }
    }
}

/// Skin bake and eyes on the real character (skipped without data).
/// Set `OXY_DUMP_DIR` to also write the textures as PNGs for inspection.
#[test]
fn skin_bake_and_eyes_if_available() {
    let Some(dir) = std::env::var_os("OXY_MAKEHUMAN_DATA") else {
        eprintln!("OXY_MAKEHUMAN_DATA not set; skipping");
        return;
    };
    use oxy_io::material::{eyes, iris, png_bytes, MaterialParams, SkinBaker};
    let asset = oxy_io::makehuman::import(dir.as_ref()).unwrap();
    let t0 = std::time::Instant::now();
    let baker = SkinBaker::new(&asset, 1024).expect("UVs");
    let t1 = t0.elapsed();
    let p = MaterialParams::default();
    let t = baker.bake([0.62, 0.40, 0.29], &p.skin);
    eprintln!(
        "rasterize {t1:.1?}, bake {:.1?}, coverage {:.2}",
        t0.elapsed() - t1,
        baker.map.coverage()
    );
    assert!(
        baker.map.coverage() > 0.3,
        "UV layout covers a good part of the texture"
    );
    // The lips region exists and differs from plain skin.
    assert!(baker.attrs.regions[oxy_material::skin::LIPS]
        .iter()
        .any(|&w| w > 0.6));
    assert_eq!(t.albedo.rgba.len(), 1024 * 1024 * 4);

    let ev = asset.evaluate_full(&asset.catalog.defaults());
    let e = eyes(&asset, &ev, &p.eyes);
    assert_eq!(e.len(), 2);
    let (lo, hi) = oxy_io::makehuman::bounds(&e[0].mesh.positions);
    let c = (lo + hi) * 0.5;
    assert!(
        c.y > 1.45 && c.y < 1.75 && c.x > 0.0,
        "left eye at eye height on the left: {c:?}"
    );
    assert!(
        (hi - lo).x > 0.015 && (hi - lo).x < 0.035,
        "eyeball size {:?}",
        hi - lo
    );

    if let Some(out) = std::env::var_os("OXY_DUMP_DIR") {
        let out = std::path::PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        for (name, img) in [
            ("albedo", &t.albedo),
            ("normal", &t.normal),
            ("orm", &t.orm),
        ] {
            std::fs::write(
                out.join(format!("skin_{name}.png")),
                png_bytes(img).unwrap(),
            )
            .unwrap();
        }
        std::fs::write(out.join("iris.png"), png_bytes(&iris(&p.eyes)).unwrap()).unwrap();
    }
}

/// Built-in clothes bind to the real body, follow a shape change, hide covered
/// skin, and export as skinned meshes. Skipped without `OXY_MAKEHUMAN_DATA`.
#[test]
fn clothing_fits_and_exports_if_available() {
    use oxy_fit::{author_builtins, fit, occlusion, CoverMesh, FitSettings};
    const TEE: &str = "tee";
    const PANTS: &str = "pants";
    use oxy_io::export::{character_glb, ExportOptions, WornMesh};
    let Some(dir) = std::env::var_os("OXY_MAKEHUMAN_DATA") else {
        eprintln!("OXY_MAKEHUMAN_DATA not set; skipping");
        return;
    };
    let asset = oxy_io::makehuman::import(dir.as_ref()).unwrap();
    let base = asset.evaluate_full(&asset.catalog.defaults());
    let names = asset
        .rig
        .as_ref()
        .map(|r| r.bones.iter().map(|b| b.name.clone()).collect::<Vec<_>>());
    let skin = asset.rig.as_ref().map(|r| r.skin.as_slice());
    let items = author_builtins(&base.body, &asset.mesh.base.indices, skin, names.as_deref());
    let tee = items.iter().find(|g| g.id == TEE).expect("t-shirt");
    let pants = items.iter().find(|g| g.id == PANTS).expect("trousers");
    assert!(items.iter().any(|g| g.id == "skirt"));
    assert!(items.iter().any(|g| g.id == "hair"), "hair cards");
    assert!(
        tee.mesh.positions.len() > 400,
        "shirt {:?}",
        tee.mesh.positions.len()
    );
    assert!(pants.mesh.positions.len() > 400);
    let settings = FitSettings {
        smooth_steps: 0,
        margin: 0.0,
        ..tee.settings.clone()
    };
    let same = fit(
        &base.body,
        &asset.mesh.base.indices,
        &[],
        &tee.mesh,
        &tee.binding,
        &settings,
    );
    let err = same
        .iter()
        .zip(&tee.mesh.positions)
        .map(|(a, b)| a.distance(*b))
        .fold(0.0f32, f32::max);
    assert!(
        err < 2e-3,
        "shirt does not round-trip on the base body ({err})"
    );
    let tall: Vec<_> = base
        .body
        .iter()
        .map(|p| oxy_io::glam::Vec3::new(p.x, p.y * 1.15, p.z))
        .collect();
    let lifted = fit(
        &tall,
        &asset.mesh.base.indices,
        &[],
        &tee.mesh,
        &tee.binding,
        &settings,
    );
    let rise = lifted
        .iter()
        .zip(&tee.mesh.positions)
        .map(|(a, b)| a.y - b.y)
        .fold(0.0f32, f32::max);
    assert!(rise > 0.05, "shirt should rise with the body, {rise}");

    // The shirt covers a real patch of the torso.
    let shirt_idx = tee.mesh.flat_indices();
    let shirt_n = oxy_mesh::Mesh::new(tee.mesh.positions.clone(), shirt_idx.clone())
        .unwrap()
        .compute_normals(&tee.mesh.positions);
    let body_n = asset.mesh.base.compute_normals(&base.body);
    let (hidden, _) = occlusion(
        &base.body,
        &body_n,
        &asset.mesh.base.indices,
        &[CoverMesh {
            positions: &tee.mesh.positions,
            indices: &shirt_idx,
            normals: &shirt_n,
            layer: tee.settings.layer,
            hide_body: true,
            cover: tee.settings.cover,
        }],
    );
    assert!(
        hidden.len() > 200,
        "shirt should hide a patch of skin, got {}",
        hidden.len()
    );
    let mut worn = Vec::new();
    for id in [TEE, "hair"] {
        let g = items.iter().find(|g| g.id == id).unwrap();
        worn.push(WornMesh {
            name: g.name.to_string(),
            positions: g.mesh.positions.clone(),
            indices: g.mesh.flat_indices(),
            uvs: g.mesh.uvs.clone(),
            skin: Some(g.skin.clone()),
            base_color: [g.color[0], g.color[1], g.color[2], 1.0],
            hair: g.kind == oxy_fit::ItemKind::Hair,
            double_sided: true,
        });
    }
    let mut bytes = Vec::new();
    let opts = ExportOptions {
        texture_size: 64,
        ..Default::default()
    };
    character_glb(
        &asset,
        &asset.catalog.defaults(),
        &[],
        &Default::default(),
        &opts,
        &worn,
        &hidden,
        &mut bytes,
    )
    .unwrap();
    let (doc, buffers, _) = gltf::import_slice(&bytes).unwrap();
    assert!(doc.meshes().any(|m| m.name() == Some("T-shirt")));
    let hair = doc
        .meshes()
        .find(|m| m.name() == Some("Hair"))
        .expect("hair mesh");
    let mat = hair.primitives().next().unwrap().material();
    assert_eq!(mat.alpha_mode(), gltf::material::AlphaMode::Mask);
    assert!(mat.double_sided());
    let shirt = doc.meshes().find(|m| m.name() == Some("T-shirt")).unwrap();
    let prim = shirt.primitives().next().unwrap();
    let reader = prim.reader(|b| Some(&buffers[b.index()]));
    for w in reader.read_weights(0).unwrap().into_f32() {
        assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-3);
    }
    let body = doc.meshes().find(|m| m.name() == Some("body")).unwrap();
    let body_tris = body.primitives().next().unwrap().indices().unwrap().count() / 3;
    assert!(body_tris + 3 <= asset.mesh.base.indices.len() / 3);
}

/// Expression units import from the CC0 data, carry over to a reshaped face,
/// and export as named sparse blendshapes. Skipped without `OXY_MAKEHUMAN_DATA`.
#[test]
fn expressions_transport_and_export_if_available() {
    use oxy_io::export::{character_glb, BindPose, ExportOptions};
    use oxy_io::expression::{self, Expression, FaceShapes};
    let Some(dir) = std::env::var_os("OXY_MAKEHUMAN_DATA") else {
        eprintln!("OXY_MAKEHUMAN_DATA not set; skipping");
        return;
    };
    let asset = oxy_io::makehuman::import(dir.as_ref()).unwrap();
    let base = asset.evaluate_full(&asset.catalog.defaults());
    let face = FaceShapes::new(&asset, &base.body);
    assert_eq!(face.available().count(), expression::UNITS.len());
    // Expressions are not catalog sliders.
    assert!(asset
        .catalog
        .params
        .iter()
        .all(|p| !p.id.starts_with(expression::PREFIX)));

    // Jaw open lowers the chin by centimetres. On the unmorphed base the
    // transport is the identity; on the default shape it stays close.
    let open = Expression::from_mix(&expression::Mix {
        id: "t",
        label: "t",
        units: &[("mouth-open", 1.0)],
    });
    let mut body = base.body.clone();
    face.apply_expression(&open, &mut body);
    let drop = body
        .iter()
        .zip(&base.body)
        .map(|(a, b)| a.y - b.y)
        .fold(0.0f32, f32::min);
    assert!(drop < -0.015, "chin should drop, {drop}");
    let t = &asset.mesh.targets[asset.mesh.target_index("expr/mouth-open").unwrap()];
    let n = base.body.len();
    let raw = FaceShapes::new(&asset, &asset.mesh.base.positions).dense(n, [("mouth-open", 1.0)]);
    let shaped = face.dense(n, [("mouth-open", 1.0)]);
    let mut rel = Vec::new();
    for (&i, &d) in t.indices.iter().zip(&t.deltas) {
        assert!(raw[i as usize].distance(d) < 1e-5, "identity transport");
        if d.length() > 1e-3 {
            rel.push(shaped[i as usize].distance(d) / d.length());
        }
    }
    rel.sort_by(f32::total_cmp);
    assert!(
        rel[rel.len() / 2] < 0.3,
        "median change {}",
        rel[rel.len() / 2]
    );

    // On a much larger head the unit is scaled with the local surface.
    let mut big = asset.catalog.defaults();
    let head = asset
        .catalog
        .params
        .iter()
        .find(|p| p.id.contains("head-scale-vert") || p.id.contains("head-scale-depth"))
        .map(|p| p.id.clone());
    if let Some(head) = head {
        big.insert(head, 1.0);
    }
    big.insert("height".into(), 1.0);
    let tall = asset.evaluate_full(&big);
    let tall_face = FaceShapes::new(&asset, &tall.body);
    let len = |f: &FaceShapes| -> f32 {
        f.dense(n, [("mouth-open", 1.0)])
            .iter()
            .map(|d| d.length())
            .sum()
    };
    let ratio = len(&tall_face) / len(&face);
    assert!((0.8..1.6).contains(&ratio), "transport scale {ratio}");

    // Export: neutral base + one named target per unit, preset and viseme.
    let mut opts = ExportOptions {
        textures: false,
        bind_pose: BindPose::TPose,
        ..Default::default()
    };
    opts.expression = Expression::from_mix(expression::preset("smile").unwrap());
    let mut bytes = Vec::new();
    let stats = character_glb(
        &asset,
        &asset.catalog.defaults(),
        &[],
        &Default::default(),
        &opts,
        &[],
        &[],
        &mut bytes,
    )
    .unwrap();
    let mixes = expression::PRESETS.len()
        + expression::VISEMES
            .iter()
            .filter(|m| !m.units.is_empty())
            .count();
    assert_eq!(stats.blendshapes, expression::UNITS.len() + mixes);
    let (doc, buffers, _) = gltf::import_slice(&bytes).expect("valid glb");
    let mesh = doc.meshes().find(|m| m.name() == Some("body")).unwrap();
    let json: serde_json::Value =
        serde_json::from_slice(&gltf::Glb::from_slice(&bytes).unwrap().json).unwrap();
    let names: Vec<String> = json["meshes"][mesh.index()]["extras"]["targetNames"]
        .as_array()
        .cloned()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    let corner = names
        .iter()
        .position(|n| n == "expr.mouth-corner-puller")
        .unwrap();
    assert!(names.iter().any(|n| n == "face.smile"));
    assert!(names.iter().any(|n| n == "viseme.oh"));
    let weights = mesh.weights().unwrap();
    assert!((weights[corner] - 0.8).abs() < 1e-6);
    let prim = mesh.primitives().next().unwrap();
    let targets: Vec<_> = prim.morph_targets().collect();
    assert_eq!(targets.len(), names.len());
    let acc = targets[corner].positions().unwrap();
    assert!(acc.sparse().is_some(), "unit targets are sparse");
    // The gltf crate reads sparse accessors: the moved vertices are there.
    let reader = prim.reader(|b| Some(&buffers[b.index()]));
    let moved = reader
        .read_morph_targets()
        .nth(corner)
        .unwrap()
        .0
        .unwrap()
        .filter(|d| d.iter().any(|c| c.abs() > 1e-6))
        .count();
    assert!(moved > 300, "only {moved} vertices move");
}

/// A maintainer-supplied native avatar stays outside the checkout and CI.
#[test]
fn native_body_roundtrips_when_the_private_fixture_is_available() {
    let Some(source) = std::env::var_os("OXY_CC_AVATAR_TEST") else {
        return;
    };
    let out = std::env::temp_dir().join(format!("oxy-native-body-{}.oxyb", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let (vertices, triangles) =
        oxy_io::cc_native::extract_body_bundle(std::path::Path::new(&source), &out).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    std::fs::remove_file(out).unwrap();
    let asset = oxy_io::bundle::read(bytes.as_slice()).unwrap();
    assert_eq!(asset.mesh.base.vertex_count(), vertices);
    assert_eq!(asset.mesh.base.triangles().count(), triangles);
    assert!(vertices > 0 && triangles > 0);
    assert!(asset.rig.is_none());
}

#[test]
fn native_body_skin_poses_when_the_private_fixture_is_available() {
    let Some(source) = std::env::var_os("OXY_CC_AVATAR_TEST") else {
        return;
    };
    let asset = oxy_io::cc_native::read_rigged_body(std::path::Path::new(&source)).unwrap();
    let mut bundle = Vec::new();
    oxy_io::bundle::write(&asset, &mut bundle).unwrap();
    let asset = oxy_io::bundle::read(bundle.as_slice()).unwrap();
    let rig = asset.rig.as_ref().unwrap();
    let positions = &asset.mesh.base.positions;
    let normals = asset.mesh.base.compute_normals(positions);
    let bind = rig.bind_matrices(&rig.joint_positions(positions, &asset.mesh.aux));
    let mut rotations = vec![glam::Quat::IDENTITY; rig.bones.len()];

    let rest = rig.pose_matrices(&bind, &rotations);
    let (unchanged, _) = rig.skin_points(positions, &normals, &bind, &rest);
    assert!(unchanged
        .iter()
        .zip(positions)
        .all(|(a, b)| a.distance(*b) < 1e-5));

    let arm = rig.bone_index("CC_Base_L_Upperarm").unwrap();
    rig.turn_world(
        &bind,
        &mut rotations,
        arm,
        glam::Quat::from_rotation_z(0.45),
    );
    let posed = rig.pose_matrices(&bind, &rotations);
    let (moved, _) = rig.skin_points(positions, &normals, &bind, &posed);
    let displacement = |name| {
        let i = rig.bone_index(name).unwrap();
        bind[i].w_axis.distance(posed[i].w_axis)
    };
    assert!(displacement("CC_Base_L_Hand") > 0.10);
    assert!(displacement("CC_Base_Head") < 1e-5);
    assert!(displacement("CC_Base_R_Hand") < 1e-5);
    let left_arm_moved = positions
        .iter()
        .zip(&moved)
        .filter(|(before, after)| {
            before.x > 0.45 && before.y > 0.9 && before.distance(**after) > 0.06
        })
        .count();
    assert!(left_arm_moved > 250, "{left_arm_moved} arm vertices moved");

    let mirrored = oxy_rig::pose::mirror(rig, &bind, &rotations);
    let mirrored_pose = rig.pose_matrices(&bind, &mirrored);
    let mirrored_displacement = |name| {
        let i = rig.bone_index(name).unwrap();
        bind[i].w_axis.distance(mirrored_pose[i].w_axis)
    };
    assert!(mirrored_displacement("CC_Base_R_Hand") > 0.10);
    assert!(mirrored_displacement("CC_Base_L_Hand") < 1e-5);
    assert!(mirrored_displacement("CC_Base_Head") < 1e-5);
}
#[test]
fn glb_carries_preview_gaze_with_or_without_the_skeleton() {
    use glam::{Mat4, Quat};
    use oxy_io::export::{character_glb, BindPose, ExportOptions};
    use oxy_io::CharacterAsset;
    use oxy_rig::{Bone, Influence, Joint, Rig};

    let body = oxy_mesh::Mesh::new(vec![Vec3::ZERO, Vec3::X, Vec3::Y], vec![0, 1, 2]).unwrap();
    let left = Vec3::new(0.05, 1.0, 0.2);
    let right = Vec3::new(-0.05, 1.0, 0.2);
    let aux = vec![
        Vec3::ZERO,
        Vec3::Y,
        left,
        left + Vec3::Z,
        right,
        right + Vec3::Z,
    ];
    let bones = [("root", None), ("eye.L", Some(0)), ("eye.R", Some(0))];
    let rig = Rig {
        name: "Test rig".into(),
        joints: (0..aux.len())
            .map(|i| Joint {
                name: format!("point{i}"),
                anchor: vec![(i as u32 + 3, 1.0)],
            })
            .collect(),
        bones: bones
            .iter()
            .enumerate()
            .map(|(i, &(name, parent))| Bone {
                name: name.into(),
                parent,
                head: 2 * i,
                tail: 2 * i + 1,
                roll_plane: None,
            })
            .collect(),
        skin: vec![Influence::from_pairs(vec![(0, 1.0)]); 3],
        ..Default::default()
    };
    let asset = CharacterAsset {
        meta: Default::default(),
        mesh: oxy_mesh::MorphableMesh {
            base: body,
            aux,
            targets: vec![],
        },
        catalog: Default::default(),
        rig: Some(rig),
        render: None,
    };
    let encode = |skeleton, bind_pose, gaze| {
        let mut bytes = Vec::new();
        let mut opts = ExportOptions {
            skeleton,
            bind_pose,
            textures: false,
            ..Default::default()
        };
        opts.expression.gaze = gaze;
        character_glb(
            &asset,
            &Default::default(),
            &[],
            &Default::default(),
            &opts,
            &[],
            &[],
            &mut bytes,
        )
        .unwrap();
        gltf::import_slice(&bytes).expect("valid GLB")
    };
    let turn =
        Quat::from_rotation_y(25.0_f32.to_radians()) * Quat::from_rotation_x(10.0_f32.to_radians());
    let gaze = [25.0, -10.0];
    for bind_pose in [BindPose::Rest, BindPose::TPose] {
        let (rest_doc, rest_buffers, _) = encode(true, bind_pose, [0.0; 2]);
        let (doc, buffers, _) = encode(true, bind_pose, gaze);
        let skin = doc.skins().next().unwrap();
        let inverse = |skin: gltf::Skin<'_>, data: &[gltf::buffer::Data]| {
            skin.reader(|b| Some(&data[b.index()]))
                .read_inverse_bind_matrices()
                .unwrap()
                .map(|m| Mat4::from_cols_array_2d(&m))
                .collect::<Vec<_>>()
        };
        let binds = inverse(skin.clone(), &buffers);
        assert_eq!(
            binds,
            inverse(rest_doc.skins().next().unwrap(), &rest_buffers)
        );
        let joints: Vec<_> = skin.joints().collect();
        let transform =
            |node: &gltf::Node<'_>| Mat4::from_cols_array_2d(&node.transform().matrix());
        let root = transform(&joints[0]);
        assert!((root * binds[0]).abs_diff_eq(Mat4::IDENTITY, 1e-5));
        for (i, head) in [(1, left), (2, right)] {
            let pose = root * transform(&joints[i]) * binds[i];
            assert!(pose.transform_point3(head).abs_diff_eq(head, 1e-5));
            assert!(pose
                .transform_vector3(Vec3::Z)
                .abs_diff_eq(turn * Vec3::Z, 1e-5));
        }
    }

    let (rest_doc, rest_buffers, _) = encode(false, BindPose::Rest, [0.0; 2]);
    let (doc, buffers, _) = encode(false, BindPose::Rest, gaze);
    assert_eq!(doc.skins().count(), 0);
    let positions = |doc: &gltf::Document, data: &[gltf::buffer::Data], name: &str| {
        let eye = doc.meshes().find(|m| m.name() == Some(name)).unwrap();
        eye.primitives()
            .next()
            .unwrap()
            .reader(|b| Some(&data[b.index()]))
            .read_positions()
            .unwrap()
            .map(Vec3::from_array)
            .collect::<Vec<_>>()
    };
    for (name, head) in [("eye.L", left), ("eye.R", right)] {
        let posed = positions(&doc, &buffers, name);
        let rest = positions(&rest_doc, &rest_buffers, name);
        assert_ne!(posed, rest);
        for (p, r) in posed.into_iter().zip(rest) {
            assert!(p.abs_diff_eq(head + turn * (r - head), 1e-5));
        }
    }
}

#[test]
fn current_pose_matches_a_baked_pose_and_keeps_the_shaped_rest_bind() {
    use glam::Mat4;
    use oxy_io::export::{character_glb, BindPose, CurrentPose, ExportOptions, WornMesh};
    use oxy_io::oxybrush::{Accessory, CustomMorph};
    use oxy_rig::{pose, Bone, Influence, Joint, Rig};

    let skin = vec![Influence::from_pairs(vec![(0, 1.0)]); 3];
    let bone = "upperarm01.R";
    let mut asset = oxy_io::CharacterAsset {
        meta: Default::default(),
        mesh: oxy_mesh::MorphableMesh {
            base: oxy_mesh::Mesh::new(vec![Vec3::ZERO, Vec3::Y, Vec3::X], vec![0, 1, 2]).unwrap(),
            aux: vec![],
            targets: vec![],
        },
        catalog: Default::default(),
        rig: Some(Rig {
            bones: vec![Bone {
                name: bone.into(),
                parent: None,
                head: 0,
                tail: 1,
                roll_plane: None,
            }],
            joints: [("head", 0), ("tail", 1)]
                .into_iter()
                .map(|(name, vertex)| Joint {
                    name: name.into(),
                    anchor: vec![(vertex, 1.0)],
                })
                .collect(),
            skin: skin.clone(),
            ..Default::default()
        }),
        render: None,
    };
    let sculpt = asset.add_custom_morph(&CustomMorph {
        id: "arm-shape".into(),
        label: "Arm shape".into(),
        indices: vec![0, 1],
        deltas: vec![Vec3::NEG_Y * 0.2, Vec3::new(0.1, 0.2, 0.0)],
        captured: None,
    });
    let mut params = asset.catalog.defaults();
    params.insert(sculpt, 0.75);
    let garment = WornMesh {
        name: "garment".into(),
        positions: vec![Vec3::Z, Vec3::Y + Vec3::Z, Vec3::X + Vec3::Z],
        indices: vec![0, 1, 2],
        uvs: vec![],
        skin: Some(skin),
        base_color: [0.5; 4],
        hair: false,
        double_sided: false,
    };
    let prop = Accessory {
        name: "prop".into(),
        positions: vec![Vec3::X * 3.0, Vec3::X * 4.0, Vec3::X * 3.0 + Vec3::Y],
        triangles: vec![[0, 1, 2]],
        color: vec![],
    };
    let current = CurrentPose {
        preset: pose::PRESETS.iter().position(|p| p.name == "Wave").unwrap(),
        offsets: [(bone.to_owned(), [0.0, 30.0, 18.0])].into(),
    };
    let shape = asset.evaluate_full(&params);
    let rig = asset.rig.as_ref().unwrap();
    let bind = rig.bind_matrices(&shape.joints);
    let preset = &pose::PRESETS[current.preset];
    let local = pose::solve_with_offsets(rig, &bind, preset, &current.offsets);
    let expected = rig.pose_matrices(&bind, &local)[0];
    assert!(!expected.abs_diff_eq(bind[0], 1e-4));
    assert!(!expected.abs_diff_eq(
        rig.pose_matrices(&bind, &pose::solve(rig, &bind, preset))[0],
        1e-4
    ));
    let export = |skeleton| {
        let opts = ExportOptions {
            skeleton,
            bind_pose: BindPose::TPose,
            use_current_pose: true,
            current_pose: current.clone(),
            textures: false,
            eyes: false,
            blendshapes: true,
            ..Default::default()
        };
        let mut bytes = Vec::new();
        character_glb(
            &asset,
            &params,
            std::slice::from_ref(&prop),
            &Default::default(),
            &opts,
            std::slice::from_ref(&garment),
            &[],
            &mut bytes,
        )
        .unwrap();
        gltf::import_slice(&bytes).expect("valid GLB")
    };
    let (doc, buffers, _) = export(true);
    let (baked, baked_buffers, _) = export(false);
    let skin = doc.skins().next().unwrap();
    let inverse = skin
        .reader(|b| Some(&buffers[b.index()]))
        .read_inverse_bind_matrices()
        .unwrap()
        .next()
        .unwrap();
    let inverse = Mat4::from_cols_array_2d(&inverse);
    assert!((bind[0] * inverse).abs_diff_eq(Mat4::IDENTITY, 1e-5));
    let joint = skin.joints().next().unwrap();
    let initial = Mat4::from_cols_array_2d(&joint.transform().matrix());
    assert!(initial.abs_diff_eq(expected, 1e-5));
    assert_eq!(baked.skins().count(), 0);
    assert!(doc
        .nodes()
        .find(|n| n.name() == Some("prop"))
        .unwrap()
        .skin()
        .is_none());

    let positions = |doc: &gltf::Document, buffers: &[gltf::buffer::Data], name: &str| {
        let mesh = doc.meshes().find(|m| m.name() == Some(name)).unwrap();
        let prim = mesh.primitives().next().unwrap();
        let reader = prim.reader(|b| Some(&buffers[b.index()]));
        let mut points: Vec<_> = reader
            .read_positions()
            .unwrap()
            .map(Vec3::from_array)
            .collect();
        if let Some(weights) = mesh.weights() {
            for ((deltas, _, _), &weight) in reader.read_morph_targets().zip(weights) {
                for (point, delta) in points.iter_mut().zip(deltas.unwrap()) {
                    *point += Vec3::from_array(delta) * weight;
                }
            }
        }
        points
    };
    let deform = expected * bind[0].inverse();
    for (name, posed, rest) in [
        ("body", deform, &shape.body),
        ("garment", deform, &garment.positions),
        ("prop", Mat4::IDENTITY, &prop.positions),
    ] {
        let transform = if name == "prop" {
            Mat4::IDENTITY
        } else {
            initial * inverse
        };
        let skinned = positions(&doc, &buffers, name);
        let static_mesh = positions(&baked, &baked_buffers, name);
        assert_eq!(skinned.len(), rest.len());
        assert_eq!(static_mesh.len(), rest.len());
        for ((skinned, baked), &rest) in skinned.iter().zip(&static_mesh).zip(rest) {
            let wanted = posed.transform_point3(rest);
            assert!(
                transform
                    .transform_point3(*skinned)
                    .abs_diff_eq(wanted, 1e-5),
                "{name}"
            );
            assert!(baked.abs_diff_eq(wanted, 1e-5), "{name}");
        }
    }
}
