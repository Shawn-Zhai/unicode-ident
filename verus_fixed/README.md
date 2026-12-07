# unicode-ident 1.0.27, formally verified with Verus (amended)

This directory amends the verified copy in `../verus/`. That copy proved the
crate correct against a specification of its own, the `ucd-generate` range
tables in a private module. This copy proves the crate against the
specification the developer wrote in `../verus_human_writtent_spec/`. The
executable code is the same in both copies. Why the change was needed, and
the other corrections, are in `ISSUES.md` (items 2, 5 and 6). Item 8 is a
limitation that both copies share: they cannot replace upstream in a project
that uses `proc-macro2` or `syn`.

Verus (0.2026.11.22.1ce6a59) checks the following, with no `assume`, `admit`,
axiom or external body. It also verifies under `--no-cheating`.

- **Functional correctness, against the developer's specification.** For
  every `ch: char`, `is_xid_start(ch) == spec_is_xid_start(ch)` and
  `is_xid_continue(ch) == spec_is_xid_continue(ch)`. These are the
  postconditions of `../verus_human_writtent_spec/src/lib.rs`, word for word.
  The two spec functions are that file's decision trees over the code point,
  copied verbatim. They are `pub open`, so verified callers can name them and
  evaluate them.
- **Memory safety.** The index passed to `LEAF.0.get_unchecked` is always in
  bounds.
- **No panics or overflow.** All arithmetic, shifts and indexing are checked.
  Verus assumes a 32- or 64-bit `usize`; see `ISSUES.md` for 16-bit targets.

What the proof relies on without checking is listed in `src/trusted.rs`. It
amounts to Verus itself, vstd's specifications of the few standard-library
functions called, and the specification. The `ucd-generate` ranges that
`../verus/` trusted are now checked against the specification, so they are
no longer trusted.

## Running it

From this directory:

```sh
verus src/lib.rs --crate-type=lib    # about 17 s: "56 verified, 0 errors"
cargo verus verify                   # the same, through cargo-verus
cargo test                           # upstream's tests, run against this copy
cargo test --release                 # the same, optimized
```

Run `cargo test` in debug mode as well as `--release`. Only debug builds check
`get_unchecked`'s precondition at run time (`ISSUES.md`, item 2).

To compare `src/lib.rs` with the developer's specification, run this from the
repository root. The only differences are the three ghost module declarations
and the proof blocks that replace `assume(false)`:

```sh
diff verus_human_writtent_spec/src/lib.rs verus_fixed/src/lib.rs
```

To run the change detector, also from the repository root (`ISSUES.md`
explains why it needs the wrapper):

```sh
python3 verus_fixed/tools/run_detect_changes.py code_change_detection/detect_changes.py src verus_fixed
```

It reports five differences, with the same fingerprints as for `../verus/`, in
`code_change_detection/changes_report.md`. Each entry of
`code_change_detection/approved_changes.json` has an `agent_note`, which the
report shows as the agent's explanation, to be checked. The `reviewer` and
`note` fields are left for the reviewer. The script counts a difference as
approved only once a person fills in `reviewer`.

## What changed relative to `src/`

After Verus erases the ghost code, as a normal build does, the crate is the
original one except for the following, all reported by the change detector:

- `is_xid_start` and `is_xid_continue` are token-for-token unchanged. Their
  specifications (`spec_is_xid_start`, `spec_is_xid_continue`) and proof steps
  are ghost code.
- The three static tables are initialized with `= { Align8([...]) };` instead
  of `= Align8([...]);`. Verus lets a proof see a static's contents only if
  the static is written as `exec static NAME: T ensures ... { body }`, which
  erases to a block. The form that `../verus_human_writtent_spec/src/tables.rs`
  uses, `exec static NAME: T = ...;`, hides the value: in a three-element
  test, `assert(S.0[1] == 2)` fails. The value, type and data are identical.
  Each table's data is written once, in a `macro_rules!` that the static and
  its ghost copy (`spec_*`) both expand, so `ensures NAME.0 == spec_name()`
  holds by construction.
- New imports of `vstd::prelude::*` (for the `verus!` macro), and three
  ghost-only modules (`spec`, `proofs`, `trusted`) that are empty in a normal
  build.
- `Cargo.toml`: a dependency on `vstd`, a standalone `[workspace]` (upstream's
  workspace members are not copied), and `[package.metadata.verus]`. The
  `vstd` dependency is used only for the `verus!` macro. It is built without
  default features, so the crate stays `no_std` (it builds for
  `thumbv7em-none-eabihf`). vstd does not build for 16-bit targets without
  atomics such as `msp430-none-elf`, though upstream does. Upstream gives
  wrong answers on such targets anyway (`ISSUES.md`, item 1). The dependency
  has two costs that no test detects. The copy cannot replace upstream in a
  project that uses `proc-macro2` or `syn`: Cargo reports a dependency cycle.
  And the dependency tree needs Rust 1.85, above the declared
  `rust-version = "1.71"` (`ISSUES.md`, item 8).

`tests/` and `benches/` are unchanged copies.

## What changed relative to `../verus/`

- `src/lib.rs` is now `../verus_human_writtent_spec/src/lib.rs` plus proof
  code. It defines `spec_is_xid_start` and `spec_is_xid_continue`, and the two
  functions ensure them instead of `spec::is_xid_start` and
  `spec::is_xid_continue`. The proof calls are the same as in `../verus/`.
- `src/proofs.rs`: new `lemma_spec_start` and `lemma_spec_continue`, which
  prove that the ranges agree with the decision trees. The four lemmas that
  `lib.rs` calls now conclude the developer's specification. Nothing else in
  the proof changed.
- `src/spec.rs`, `src/trusted.rs`, `tools/`: documentation only. `spec.rs` is
  regenerated by `tools/gen_spec.py`, and its ranges are byte-identical.
- `ISSUES.md` corrects item 2 and adds items 5 to 8. The change detector's
  approvals file, `code_change_detection/approved_changes.json`, is new.

The executable code is identical. The change detector's fingerprints for the
five differences are the same for both copies.

## How the proof works

Above ASCII the lookups read one bit out of a compressed bitmap: a trie whose
leaves are 512-bit chunks, overlapped at half-chunk boundaries in `LEAF`. The
proof (`src/proofs.rs`) goes through the `ucd-generate` ranges in `src/spec.rs`,
which sit between the tables and the specification:

1. **The tables agree with the ranges: a checker, run on the actual tables.**
   `check` walks the 2,304 trie chunks of both properties with a cursor into
   the range table. A chunk that no range meets must map to the all-zero leaf
   chunk, and one covered by a single range to the all-ones leaf chunk. Every
   other chunk (167 in all) is compared bit by bit with the ranges that meet
   it. Verus's interpreter evaluates the checker, together with the other
   facts the proof needs, in one `by (compute_only)` assertion per property
   (`lemma_computed_*`). Those facts are: the ranges are sorted and disjoint,
   every trie entry's leaf chunk lies within `LEAF`, and the ASCII masks match
   the ranges below 128.
2. **Soundness of the checker.** `lemma_check` proves by induction that if
   the checker accepts, every code point from 128 up to the end of the trie
   agrees with the ranges. `lemma_tail` covers the code points beyond the
   trie, where the lookups fall back to the all-zero chunk.
3. **The ranges agree with the specification.** `lemma_spec_start` and
   `lemma_spec_continue` take a symbolic `ch`. In a `by (compute)` assertion,
   the interpreter unfolds membership in the 702 (821) ranges into a
   disjunction of interval tests. `by (compute)`, unlike `by (compute_only)`,
   passes what it cannot evaluate on to the solver. The solver then proves
   the disjunction equivalent to the decision tree of `spec_is_xid_start`
   (`spec_is_xid_continue`). This step adds about 6 seconds to the run.
4. **Connecting to the code.** Each static's `ensures` equates its contents
   with an opaque ghost copy. The lookup functions call `lemma_lookup_*` and
   `lemma_ascii_*`. These lemmas say that the offset the function computes is
   in bounds, and that the bit it reads is the specification's answer.

The proof was mutation-tested. Each of the following makes it fail:

- In `../verus/`: changing a bit of `LEAF`, an entry of `TRIE_START`,
  `LEAF_CONTINUE`, `ZERO_CONTINUE`, a bit of `ASCII_START`, the `% 8` or `/ 2`
  in a lookup, or one range of `spec.rs`.
- Rechecked here: shrinking an XID_Start range of the specification, moving an
  XID_Continue code point, growing its last range, moving a decision-tree
  threshold, changing an entry of `TRIE_START`, or `% 8` to `% 7` in
  `is_xid_start`.

## Files

| file | contents |
|---|---|
| `src/lib.rs` | the specification (`spec_is_xid_start`, `spec_is_xid_continue`), the lookups, and their proof steps |
| `src/tables.rs` | the tables (generated by `tools/gen_tables.py` from `../src/tables.rs`) |
| `src/spec.rs` | the proof's reference ranges (generated by `tools/gen_spec.py` from `tests/tables/tables.rs`) |
| `src/proofs.rs` | the proof |
| `src/trusted.rs` | the trusted base (documentation only, no code) |
| `ISSUES.md` | issues found in the original source and in `../verus/` |
| `tools/` | the two generators, and the change-detector wrapper |
