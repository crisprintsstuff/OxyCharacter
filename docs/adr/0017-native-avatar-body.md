# 0017 — Identify the native body by matching its two index tables

## Decision

Read the named body's render triangle table and verify it against the
body cache's local triangle table through the render vertex map. Use the
cached body positions to create a static bundle. Convert the Z-up
centimetre coordinates with a rotation and uniform scale.

## Consequences

An unrelated surface or damaged index table cannot select the body cache
solely by having the expected counts. The body and embedded sculpts retain
separate extraction commands. Rig and material import have their own
verification requirements.
