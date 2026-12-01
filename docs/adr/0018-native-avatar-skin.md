# 0018 — Bind native avatar weights to the saved body shape

## Decision

Match skin data to the verified named body by object ID and look up the
palette's bone names and parents through the file's child references.
Reuse the body cache's vertex order and the skin palette's saved transforms.
Reconstruct the pivots of unweighted ancestors using the nearby reference
table and a related bone with a saved transform.

## Consequences

A rigged bundle opens in the saved body shape. OxyCharacter's existing rig
supports editing that pose and exporting skin to glTF. The importer
converts the saved axes to rigid frames and keeps up to four influences.
The static extractor remains available for unsupported skin layouts.
