# 0016 — Recover a verified avatar surface as a static bundle

## Decision

The first native reader accepts one observed embedded sculpt layout in a
version-3 avatar. It validates the adjacent vertex, normal, index-map and
triangle records together. It saves the recovered surface as a mesh-only
bundle for the existing editor and export workflows.

The reader keeps the original mesh topology and converts centimetres to
metres. Additional native layouts need independent fixtures and validation.

## Consequences

The embedded sculpt can be inspected as geometry without Character Creator.
The rigged body and project import stay separate work because the file stores
them in other records.
