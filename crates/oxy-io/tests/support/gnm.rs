//! Original synthetic two-region model. No downloaded fixtures or Python.

use std::{fs::File, io::Write, path::Path};
use zip::{write::SimpleFileOptions, ZipWriter};

fn array(zip: &mut ZipWriter<File>, name: &str, dtype: &str, shape: &str, bytes: &[u8]) {
    zip.start_file(format!("{name}.npy"), SimpleFileOptions::default())
        .unwrap();
    let header = format!("{{'descr': '{dtype}', 'fortran_order': False, 'shape': ({shape}), }}");
    zip.write_all(b"\x93NUMPY\x01\0\x76\0").unwrap();
    writeln!(zip, "{header:<117}").unwrap();
    zip.write_all(bytes).unwrap();
}

fn strings(names: &[&str], len: usize) -> Vec<u8> {
    names
        .iter()
        .flat_map(|s| s.chars().chain(std::iter::repeat('\0')).take(len))
        .flat_map(|c| (c as u32).to_le_bytes())
        .collect()
}
fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

pub fn model(path: &Path, damage: &str) {
    variant_model(path, "openxr_head", damage)
}

pub fn variant_model(path: &Path, variant: &str, damage: &str) {
    let mut z = ZipWriter::new(File::create(path).unwrap());
    array(&mut z, "version", "<U3", "", &strings(&["4.0"], 3));
    array(&mut z, "variant", "<U11", "", &strings(&[variant], 11));
    let mut points = vec![];
    for y in [0., 2.] {
        points.extend([0., y, 0., 1., y, 0., 1., y + 1., 0., 0., y + 1., 0.]);
    }
    array(
        &mut z,
        "template_vertex_positions",
        "<f4",
        "8, 3",
        &floats(&points),
    );
    let mut q: Vec<_> = (0i32..8).flat_map(i32::to_le_bytes).collect();
    if damage == "index" {
        q[0] = 8;
    }
    array(&mut z, "quads", "<i4", "2, 4", &q);
    array(
        &mut z,
        "quad_uvs",
        "<f4",
        "2, 4, 2",
        &floats(&[0., 0., 0.75, 0., 1., 1., 0., 0.75].repeat(2)),
    );
    let names = [
        "skin",
        "left_eye",
        "right_eye",
        "eye_interiors",
        "eye_exteriors",
        "upper_teeth_and_gums",
        "lower_teeth_and_gums",
        "tongue",
    ];
    array(
        &mut z,
        "vertex_group_names",
        "<U32",
        "8,",
        &strings(&names, 32),
    );
    let mut mask = [0.; 64];
    mask[..4].fill(1.);
    mask[60..].fill(1.);
    if damage == "ambiguous" {
        mask[4..8].fill(1.);
    }
    array(&mut z, "vertex_groups", "<f4", "8, 8", &floats(&mask));
    let count = if variant == "body" {
        let names: Vec<_> = (0..61).map(|i| format!("skel_{i}")).collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        array(
            &mut z,
            "identity_names",
            "<U24",
            "61,",
            &strings(&names, 24),
        );
        let mut map = vec![0.; 61 * 61];
        for i in 0..61 {
            map[i * 62] = 0.125;
        }
        map[61] = 0.125;
        array(
            &mut z,
            "skeletal_pca_mapping",
            "<f4",
            "61, 61",
            &floats(&map),
        );
        61
    } else {
        array(
            &mut z,
            "identity_names",
            "<U9",
            "1,",
            &strings(&["face_000"], 9),
        );
        1
    };
    let width = if variant == "openxr_head" { 22 } else { 21 };
    array(
        &mut z,
        "expression_names",
        &format!("<U{width}"),
        "3,",
        &strings(&["jaw_drop", "blink", "smile"], width),
    );
    let mut basis = vec![0.; 24 * count];
    basis[0] = 0.125;
    array(
        &mut z,
        "vertex_identity_basis",
        "<f4",
        &format!("{count}, 8, 3"),
        &floats(&basis),
    );
    basis.resize(3 * 24, 0.);
    basis[24 + 3] = 0.125;
    basis[48] = 0.5;
    basis[0] = if damage == "basis" { f32::NAN } else { 0.25 };
    array(
        &mut z,
        "expression_basis",
        "<f4",
        "3, 8, 3",
        &floats(&basis),
    );
    if variant == "body" && damage != "no_rig" {
        body_controls(&mut z, damage);
    }
    z.finish().unwrap();
}

fn body_controls(z: &mut ZipWriter<File>, damage: &str) {
    array(
        z,
        "rotation_frame",
        "<U12",
        "",
        &strings(&["bone_aligned"], 12),
    );
    let mut labels: Vec<_> = (0..64).map(|i| format!("control_{i}")).collect();
    labels[0] = "hips".into();
    labels[1] = "left_elbow".into();
    labels[3] = "left_eye".into();
    if damage == "duplicate" {
        labels[8] = "hips".into();
    }
    let names: Vec<_> = labels.iter().map(String::as_str).collect();
    array(z, "joint_names", "<U19", "64,", &strings(&names, 19));
    let mut parents = [0i32; 64];
    parents[0] = -1;
    parents[2] = if damage == "parent" { 2 } else { 1 };
    array(
        z,
        "joint_parent_indices",
        "<i4",
        "64,",
        &parents
            .into_iter()
            .flat_map(i32::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let mut joints = [0.; 64 * 3];
    joints[6] = 1.;
    array(
        z,
        "template_joint_positions",
        "<f4",
        "64, 3",
        &floats(&joints),
    );
    let mut deltas = vec![0.; 61 * 64 * 3];
    deltas[3] = 0.5;
    deltas[9] = 0.25;
    array(
        z,
        "joint_identity_basis",
        "<f4",
        "61, 64, 3",
        &floats(&deltas),
    );
    let mut frames = [1., 0., 0., 0., 1., 0., 0., 0., 1.].repeat(64);
    // Local X at control_6 points down world Y.
    frames[54..63].copy_from_slice(&[0., 1., 0., -1., 0., 0., 0., 0., 1.]);
    if damage == "rotation" {
        frames[0] = -1.;
    }
    array(
        z,
        "bone_aligned_template_joint_orientations",
        "<f4",
        "64, 3, 3",
        &floats(&frames),
    );
    let mut weights = [0.; 64 * 8];
    weights[..8].fill(1.);
    weights[1] = 0.;
    weights[9] = 1.;
    weights[2] = 0.21;
    weights[10] = 0.16;
    for j in [3, 4, 5] {
        weights[j * 8 + 2] = 0.21;
    }
    weights[3] = 0.;
    weights[6 * 8 + 3] = 1.;
    if damage == "weight" {
        weights[0] = 0.;
    }
    array(z, "skinning_weights", "<f4", "64, 8", &floats(&weights));
}
