# 0015 — Adapt documented Character Creator Python calls

## Decision

Keep the OxyCharacter plugin host and Python SDK from ADR 0011. Add an
explicit compatibility mode in the same runner. It supplies a small,
independently implemented `RLPy` module that forwards supported queries to
the host SDK. Scripts can run unchanged when they use this subset.

Keep the adapter out of normal OxyCharacter plugin runs. The adapter
implements calls using public API descriptions and OxyCharacter data.
Plugin folders are already unpacked and the user chooses when to run them.

## Consequences

The adapter can grow operation by operation as scripts need it. This work
covers Python source and uses the existing stdio trust model. Compiled
plugins and native document decoding need separate interoperability work.
