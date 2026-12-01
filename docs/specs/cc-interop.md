# Character Creator interoperability

## Python scripts

The Plugins window offers **Character Creator Python** for an existing
`.py` script or an unpacked plugin folder containing `main.py`. Running a
folder calls its `initialize_plugin()` entry point. Running a script follows
normal Python script execution. Each run uses the existing plugin subprocess
and log.

The first adapter supports selecting and finding the active avatar, reading
its name and traversing its skeleton. Scripts see the OxyCharacter avatar and
bone names. Calls outside the supported surface fail with the call name so
the missing operation is clear.

## Native character files

The native import target is a single user-authored `.ccAvatar` as editable
mesh geometry. `.ccProject` comes after we can identify and validate the
avatar data it contains. Skeletons, materials, morphs and pose data need
their own verified records.

Run `oxy inspect-cc file.ccAvatar` to record the size, the first 64 bytes and
whether the file begins with a ZIP, gzip or Zstandard signature. The probe
provides format evidence. Full character decoding still requires verified samples.

Use a minimal self-authored native file, record the saving version and
compare with an independent OBJ or FBX export of the same character. Start
with the smallest unprotected sample. Use a second file saved after changing
one known value to verify record boundaries and meaning. Keep source files
outside this repository. Any eventual decoder needs synthetic fixtures and
explicit behavior for unsupported sections and versions.

Public format descriptions identify extensions and content types. They
provide a reference for what to validate. The current OxyCharacter importer
requires actual mesh buffers and an appropriate base or rig before it can
open a new character.

### Embedded sculpt extraction

The supplied avatar uses the `_RLZeus` container with version field `3`.
One observed surface cache has a length-prefixed UTF-16LE
`GoZMesh_Import_Material` label before the following adjacent arrays. All
counts and indices are little-endian unsigned 32-bit values.

| Field | Observed layout |
|---|---|
| Local points | Vertex count and that many float32 XYZ triples in centimetres |
| Normals | Zero, vertex count plus one, flag 1, then one unit float32 XYZ normal per vertex |
| Render index maps | Five zero words, map length, flag 1 and map entries. A second flag 1 and map of the same length follow. Entries reference local points. |
| Triangles | Three zero words, face count, flag 1, then three local vertex indices per face |

The corresponding sample contains 276,000 points and 528,000 triangles.
`oxy extract-cc-sculpt avatar.ccAvatar sculpt.oxyb` validates the complete
sequence and writes one unrigged mesh in metres. A conflicting or incomplete
candidate is an error. Input is limited to 512 MiB during this experimental
phase. Open the result with `oxycharacter --bundle sculpt.oxyb`.

The avatar's standard body is stored separately. The fixture stays local.

### Static body extraction

The version-3 sample has a separate body cache with 14,164 points and
28,092 triangles. Its normal-count field equals its position count and two
zero words precede the render index maps. The count and padding distinguish
this layout from the embedded sculpt layout above.

In the observed named body node, the render index count starts 179 bytes
after the length-prefixed `CC_Base_Body` name and is preceded by byte 1.
The first render index map turns the entire render index table into the
cached triangle list in the same order. The reader requires this match.
The body uses Z-up centimetres. Extraction rotates it to Y-up metres and
preserves triangle winding.

Run `oxy extract-cc-body avatar.ccAvatar body.oxyb` and open the result with
`oxycharacter --bundle body.oxyb`. The bundle contains one static body mesh.

### Rigged body extraction

`oxy extract-cc-rig avatar.ccAvatar rigged.oxyb` uses the same verified
body cache and looks up its skin record by the render object's ID.
The skin record contains two counted matrix tables, a flagged weight table
in base vertex order, and a matching palette of bone object IDs. The
observed second matrix table is identity. The reader checks the object
references, matrix layout, weight sums, and vertex count before using it.
Bone records give the hierarchy through child object IDs.

The first matrix table supplies the weighted bones' transforms in the
body cache's pose. Retain the necessary unweighted ancestors so selecting
an upper arm or another control also moves its descendants. For an ancestor
without a saved transform, reconstruct its pivot from a coincident or
nearby relative using the adjacent named reference transform table. The
supported root comes from that same table. Use the saved body as the
bundle's rest shape, with rigid bone frames and up to four weights per
vertex, renormalized when needed. This makes the pose editable in
OxyCharacter and exportable as a skinned glTF.

The command rejects unrecognized or ambiguous records. The static body
and sculpt commands remain available. Morphs, materials, clothing,
animation, and full project state are beyond this layout.

### Opening a native avatar in the editor

Choose **File → Open…** and select a supported `.ccAvatar`. The editor
decodes the rigged body in the background and opens it in **Pose** when
ready. You can also launch with `oxycharacter --open avatar.ccAvatar`.
Use **Save as…** to create an `.oxyc` project with the body and rig
embedded, or **Export glTF** to use the rig in another app.
