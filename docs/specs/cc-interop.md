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
provides format evidence. Mesh decoding still requires verified samples.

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
