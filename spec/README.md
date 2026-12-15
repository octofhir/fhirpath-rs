# FHIRPath ballot snapshot

This directory mirrors the six Markdown pages and the ANTLR grammar from
[HL7/FHIRPath, 20 November 2026](https://github.com/HL7/FHIRPath/tree/0e05192d78266c6f4cf1dee7bd27414cf8143133/input).
The ballot is a draft. See [implementation notes](ballot-2026-11.md) for the
engine's compatibility choices.

The original `input/pages/index.md` is stored as [fhirpath-2026.md](fhirpath-2026.md).
The other sources retain their filenames. Numbered files contain excerpts from
the main text (§1) and [appendices](appendices.md) (§2). Section numbers can
change when upstream headings move.

From the repository root, run `python3 spec/snapshot.py` to verify the seven
Git blob hashes and all generated sections offline. Use
`python3 spec/snapshot.py --refresh` to download the pinned revision and
rebuild the numbered files. This replaces local edits to the mirrored files
and removes obsolete numbered sections. To advance the snapshot, update
`REVISION` and `BLOBS` together from the same upstream Git tree, refresh,
verify, and review the resulting diff.
