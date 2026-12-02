# 0021 — Export the current pose with a rest bind

## Decision

Add **Current pose** alongside **Rest** and **T-pose** in the Export workspace.
Share the preset, joint offsets, clavicle follow and gaze evaluation with the
viewport. Use the shaped character's rest bind for rigged exports and write
the pose as the joints' initial transforms. For a static GLB, bake the same
deformation into the body, its blendshapes, eyes and fitted meshes.

Save the export preference as an optional project field. Compute the pose
from the project's existing pose and joint edits at export time.

## Consequences

The initial pose can be adjusted after importing a rigged GLB. A dedicated
T-pose bind stays available for workflows that need arms-out bind geometry.
Static exports can capture the pose without a skeleton.
