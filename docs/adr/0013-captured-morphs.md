# 0013 — Captured morphs use the default character as their reference

## Decision

Capture the difference between the current and default catalog evaluations in
unposed, ungrounded space. Store sparse body and joint-locator deltas in one
custom morph. Keep the new slider at zero so the existing sliders still
control the current character.

A captured `.target` stores its topology fingerprint and joint-locator
deltas in a comment header. The same optional metadata travels with the
morph when a project embeds it. Older sculpted morphs continue to derive
their joint-locator deltas from body motion.

## Consequences

A captured morph can reproduce the source shape and its fitted skeleton
from a default character without the original sliders or custom morph
library entries. Its deltas are additive when mixed with other sliders.
