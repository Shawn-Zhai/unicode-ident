# unicode-ident 1.0.27, formally verified with Verus

This directory is a copy of the `unicode-ident` crate, annotated so that
[Verus](https://github.com/verus-lang/verus) (0.2026.11.22.1ce6a59) checks the
following, with no `assume`, `admit`, axiom or external body. It also verifies
under `--no-cheating`.

- **Functional correctness.** For every `ch: char`, `is_xid_start(ch)` equals
  `spec::is_xid_start(ch)`, and `is_xid_continue(ch)` equals
  `spec::is_xid_continue(ch)`. The specification (`src/spec.rs`) says that a
  character has the property iff its code point lies in one of the ranges
  that `ucd-generate` produced for Unicode 18.0.0. These are the same ranges
  that `tests/compare.rs` compares the crate against at run time, copied
  verbatim from `tests/tables/tables.rs`.
- **Memory safety.** The index passed to `LEAF.0.get_unchecked` is always in
  bounds.
- **No panics or overflow.** All arithmetic, shifts and indexing are checked.
  Verus assumes a 32- or 64-bit `usize`; see `ISSUES.md` for 16-bit targets.

What the proof relies on without checking is listed in `src/trusted.rs`. It
amounts to Verus itself, vstd's specifications of the few standard-library
functions called, and the `ucd-generate` data that defines the
specification. The crate adds no trusted code of its own. Problems found in
the original source are in `ISSUES.md`.

## Running it

From this directory:

```sh
verus src/lib.rs --crate-type=lib    # about 10 s: "54 verified, 0 errors"
cargo verus verify                   # the same, through cargo-verus
cargo test --release                 # upstream's tests, run against this copy
```

From the repository root, the change detector (see `ISSUES.md` for why it
needs the wrapper):

```sh
python3 verus/tools/run_detect_changes.py code_change_detection/detect_changes.py src/ verus/
```

## What changed relative to `src/`

After Verus erases the ghost code, as a normal build does, the crate is the
original one except for the following, all reported by the change detector
and explained in `code_change_detection/approved_changes.json`:

- `is_xid_start` and `is_xid_continue` are token-for-token unchanged. Their
  specifications and proof steps are ghost code.
- The three static tables are initialized with `= { Align8([...]) };` instead
  of `= Align8([...]);`. Verus requires a static that it reasons about to be
  written as `exec static NAME: T ensures ... { body }`, which erases to a
  block. The value, type and data are identical. Each table's data is written
  once, in a `macro_rules!` that the static and its ghost copy (`spec_*`) both
  expand, so the `ensures NAME.0 == spec_name()` is checked syntactically.
- New imports of `vstd::prelude::*` (for the `verus!` macro), and three
  ghost-only modules (`spec`, `proofs`, `trusted`) that are empty in a normal
  build.
- `Cargo.toml`: a dependency on `vstd`, a standalone `[workspace]` (upstream's
  workspace members are not copied), and `[package.metadata.verus]`. The
  `vstd` dependency is used only for the `verus!` macro. It is built without
  default features, so the crate stays `no_std` (it builds for
  `thumbv7em-none-eabihf`). vstd does not build for 16-bit targets without
  atomics such as `msp430-none-elf`, though upstream does; upstream gives
  wrong answers on such targets anyway (`ISSUES.md`, item 1).

`tests/` and `benches/` are unchanged copies.

## How the proof works

Above ASCII the lookups read one bit out of a compressed bitmap: a trie whose
leaves are 512-bit chunks, overlapped at half-chunk boundaries in `LEAF`. The
proof (`src/proofs.rs`) does not reason about that compression symbolically.
Instead:

1. **A checker, run on the actual tables.** `check` walks the 2,304 trie
   chunks of both properties with a cursor into the range table. A chunk that
   no range meets must map to the all-zero leaf chunk, and one covered by a
   single range to the all-ones leaf chunk. Every other chunk (167 in all) is
   compared bit by bit with the ranges that meet it. Verus's interpreter
   evaluates the checker, together with the other facts the proof needs (the
   ranges are sorted and disjoint, every trie entry's leaf chunk lies within
   `LEAF`, the ASCII masks match the ranges below 128), in one
   `by (compute_only)` assertion per property (`lemma_computed_*`).
2. **Soundness of the checker.** `lemma_check` proves by induction that if
   the checker accepts, every code point from 128 up to the end of the trie
   agrees with the ranges. `lemma_tail` covers the code points beyond the
   trie, where the lookups fall back to the all-zero chunk.
3. **Connecting to the code.** Each static's `ensures` equates its contents
   with an opaque ghost copy. The lookup functions call `lemma_lookup_*` and
   `lemma_ascii_*`, which say that the offset they compute is in bounds and
   that the bit they read is the specification's answer.

The proof was mutation-tested. Changing a bit of `LEAF`, an entry of
`TRIE_START`, `LEAF_CONTINUE`, `ZERO_CONTINUE`, a bit of `ASCII_START`, the
`% 8` or `/ 2` in a lookup, or one range of the specification makes it fail.

## Files

| file | contents |
|---|---|
| `src/lib.rs` | the lookups, with their specifications and proof steps |
| `src/tables.rs` | the tables (generated by `tools/gen_tables.py` from `../src/tables.rs`) |
| `src/spec.rs` | the specification (generated by `tools/gen_spec.py` from `tests/tables/tables.rs`) |
| `src/proofs.rs` | the proof |
| `src/trusted.rs` | the trusted base (documentation only, no code) |
| `ISSUES.md` | issues found in the original source |
| `tools/` | the two generators, and the change-detector wrapper |
