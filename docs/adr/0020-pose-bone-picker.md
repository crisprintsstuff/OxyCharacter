# 0020 — Search joints and mirror imported poses

## Decision

Give the Pose bone picker a keyboard-focused name filter. Display readable
labels for imported bones and keep the source identifiers for lookup,
pose storage, and export.

Extend the existing bind-frame rotation reflection to the explicit
left/right prefixes on supported imported avatars. Resolve partners by
name so unpaired side bones retain their rotations.

## Consequences

Built-in and imported poses share the same selection and mirror controls.
The same joint can be found by its display label or its original identifier.
