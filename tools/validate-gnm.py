"""Check local v4.0 archives against Google GNM and the exported GLB corners.

Run in the Google GNM NumPy environment. No downloaded inputs or committed
fixtures are needed by normal OxyCharacter builds. See docs/TESTING.md.
"""

import argparse
import json
from pathlib import Path
import struct
import subprocess
import tempfile
from time import perf_counter

import numpy as np
from gnm.shape import gnm_numpy, gnm_udim
from scipy.spatial.transform import Rotation


TILES = ("Skin", "Left eye", "Left cornea", "Right eye", "Right cornea",
         "Teeth and gums", "Tongue")
# The two triangles of each quad, in OxyCharacter's emitted corner order.
CORNERS = [0, 1, 2, 2, 3, 0]


def read_glb(path):
    """Read only the indexed, uncompressed static GLBs produced by oxy."""
    data = path.read_bytes()
    magic, version, total, size, kind = struct.unpack_from("<4sIII4s", data)
    if (magic, version, total, kind) != (b"glTF", 2, len(data), b"JSON"):
        raise ValueError("Invalid GLB header")
    doc = json.loads(data[20:20 + size])
    binary = memoryview(data)[28 + size:]

    def accessor(index):
        a = doc["accessors"][index]
        view = doc["bufferViews"][a["bufferView"]]
        dtype = np.dtype({5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]])
        width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3}[a["type"]]
        offset = view.get("byteOffset", 0) + a.get("byteOffset", 0)
        stride = view.get("byteStride", width * dtype.itemsize)
        return np.ndarray((a["count"], width), dtype, binary, offset,
                          strides=(stride, dtype.itemsize))

    result = {}
    for mesh in doc["meshes"]:
        name = mesh["name"]
        if name in result or name not in TILES:
            raise ValueError(f"Unexpected region {name}")
        primitive, = mesh["primitives"]
        inds = accessor(primitive["indices"]).ravel()
        attrs = primitive["attributes"]
        result[name] = tuple(accessor(attrs[key])[inds] for key in ("POSITION", "TEXCOORD_0"))
    return result


def check(oxy, archive, variant, work):
    model = gnm_numpy.GNM.from_custom_file(str(archive))
    quads = np.asarray(model.quads)
    tiles = gnm_udim.quad_tiles(model)
    uv = gnm_udim.quad_uvs(model).copy()
    uv[..., 0] -= (tiles - 1001)[:, None]
    uv[..., 1] = 1 - uv[..., 1]
    np.testing.assert_array_equal(np.unique(tiles), np.arange(1001, 1008))
    ids = list(map(str, model.identity_names))
    expr = list(map(str, model.expression_names))
    ordinary = [i for i, name in enumerate(ids) if not name.startswith("skel_")]
    cases = {
        "neutral": ({}, {}),
        "single": ({ordinary[0]: 0.5}, {}),
        "negative": ({ordinary[-1]: -0.4}, {}),
        "expression": ({}, {0: 0.35}),
        "mixed": ({ordinary[0]: -0.2, ordinary[-1]: 0.3},
                  {0: 0.15, len(expr) - 1: 0.4}),
    }
    poses = {}
    if variant == "body":
        # The control skeleton has 64 joints. Compare to the same LBS model,
        # without the procedural deformation helpers. SciPy independently
        # converts intrinsic XYZ degrees to Google's axis-angle radians.
        model = model.without_helper_joints()
        poses = {
            "shoulder": {"left_shoulder": (0, 0, 25), "left_arm": (35, 0, 0)},
            "elbow": {"right_elbow": (65, 0, 0)},
            "twist": {"left_arm": (0, 45, 0), "left_elbow": (0, 30, 0)},
            "gaze": {"left_eye": (0, 15, 0), "right_eye": (0, 15, 0)},
            "mirror": {"right_arm": (0, 0, -40), "left_arm": (0, 0, 40)},
            "hand": {"left_hand_index_1": (45, -12, 18), "left_hand": (0, 20, 10)},
            "leg": {"hips": (0, 10, 0), "right_leg": (-30, 0, 0), "right_knee": (55, 0, 0)},
        }
        bones = [i for i, name in enumerate(ids) if name.startswith("skel_")]
        scale = np.linalg.norm(np.asarray(model.skeletal_pca_mapping)[:, 0])
        cases["skeletal"] = ({bones[0]: float(scale / 2)}, {})

        for label in poses:
            cases[label] = ({bones[0]: float(scale / 2), ordinary[0]: -0.3}, {0: 0.2})

    for label, (identity, expression) in cases.items():
        output = work / f"{variant}-{label}.glb"
        args = [str(oxy), "gnm", "export", str(archive), str(output), "--report"]
        i = np.zeros(len(ids), dtype=np.float32)
        e = np.zeros(len(expr), dtype=np.float32)
        for index, value in identity.items():
            args.extend(["--identity", f"{ids[index]}={value}"])
            i[index] = value
        for index, value in expression.items():
            args.extend(["--expression", f"{expr[index]}={value}"])
            e[index] = value
        if variant == "body":
            rotations = np.zeros((model.num_joints, 3), dtype=np.float32)
            for name, angles in poses.get(label, {}).items():
                args.extend(["--rotate", name + "=" + ",".join(map(str, angles))])
                rotations[list(model.joint_names).index(name)] = Rotation.from_euler(
                    "XYZ", angles, degrees=True).as_rotvec()
        start = perf_counter()
        report = json.loads(subprocess.check_output(args))
        elapsed = perf_counter() - start
        actual = read_glb(output)
        if set(actual) != set(TILES):
            raise ValueError(f"Missing exported regions for {variant}")
        positions = np.array(model.vertex_positions_bind_pose(i, e), copy=True)
        floor = positions if variant == "body" else np.asarray(model.template_vertex_positions)
        offset = float(floor[:, 1].min())
        if variant == "body":
            translation = np.zeros(3, dtype=np.float32)
            positions = model(identity=i, expression=e, rotations=rotations, translation=translation)
            joints = model.get_posed_joint_transforms(i, rotations, translation)[:, :3, 3].copy()
            joints[:, 1] -= offset
            measured = np.array([report["joints"][name] for name in model.joint_names])
            np.testing.assert_allclose(measured, joints, rtol=0, atol=1e-5, equal_nan=False)
            print(f"joints {np.abs(joints - measured).max():.3g} m, "
                  f"four-weight loss {report['four_weight_error_m']:.3g} m", end=" | ")
        positions[:, 1] -= offset
        errors = []
        for tile, name in enumerate(TILES, 1001):
            mask = tiles == tile
            expected = positions[quads[mask][:, CORNERS].reshape(-1)]
            tex = uv[mask][:, CORNERS].reshape(-1, 2)
            pos, coords = actual[name]
            np.testing.assert_allclose(pos, expected, rtol=0, atol=1e-5, equal_nan=False)
            np.testing.assert_allclose(coords, tex, rtol=0, atol=1e-6, equal_nan=False)
            errors.append(float(np.abs(expected - pos).max()))
        print(f"{variant} {label} max error {max(errors):.3g} m, CLI {elapsed:.3f} s")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("oxy", type=Path)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--body-only", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="oxy-gnm-") as work:
        variants = ("body",) if args.body_only else ("head", "openxr_head", "body")
        for variant in variants:
            archive = args.directory / f"gnm_{variant}.npz"
            check(args.oxy.resolve(), archive, variant, Path(work))


if __name__ == "__main__":
    main()
