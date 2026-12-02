# 0014 — Share poses independently of projects

## Decision

Save each named pose as a versioned JSON `.oxypose` in the user `poses/`
folder. Store the built-in starting pose and named local rotation offsets,
using the same representation as an OxyCharacter project. Match the rig by
the bone hierarchy and the named joints that define the bind frames. A
matched rig can solve the same pose on a different body shape.

Writing a new preset publishes a complete file with an exclusive destination.
A duplicate name leaves the existing preset available. Applying a preset
copies its contents into the document’s pose state. The project format
stays unchanged.

## Consequences

A preset describes one pose for compatible rigs. Character proportions and
other document properties stay editable independently. The Export workspace
can also capture the applied pose. See [ADR 0021](0021-current-pose-export.md).
