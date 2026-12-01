# 0019 — Open native avatars as editable projects

## Decision

File → Open recognizes a supported `.ccAvatar` and runs the existing
rigged body reader off the UI thread. The current character remains in
place until the import is validated. Switch the active mesh and rig as
one document change and start the imported document in Pose.

A saved project embeds the imported body's original OxyCharacter bundle
and records edits separately. It can reopen after the native source
moves. Standard projects keep their external base reference. Projects
with embedded bases use version 2 so older builds reject them instead
of opening the embedded edits on a different body.

## Consequences

Save As and autosave preserve the imported mesh and rig alongside the
pose. File → New returns to the starting base character.
