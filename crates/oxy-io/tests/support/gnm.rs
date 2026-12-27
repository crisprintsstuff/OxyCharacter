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
        "1,",
        &strings(&["jaw_drop"], width),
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
    basis.truncate(24);
    basis[0] = if damage == "basis" { f32::NAN } else { 0.25 };
    array(
        &mut z,
        "expression_basis",
        "<f4",
        "1, 8, 3",
        &floats(&basis),
    );
    z.finish().unwrap();
}
