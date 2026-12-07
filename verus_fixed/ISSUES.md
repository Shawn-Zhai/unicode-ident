# Issues found while verifying unicode-ident 1.0.27

This is a copy of `../verus/ISSUES.md`, the issues Claude found while
verifying the crate. It was reviewed and extended while amending that
verification against the developer's specification in
`../verus_human_writtent_spec/`.

- Items 1 to 4, and the note on the change detector at the end, are from the
  original. Each was re-checked; see the **Review** line under each.
- Text that was corrected is marked **[Amended]**.
- Items 5 to 8 are new.
- "I" in the original text is Claude. The additions are written impersonally.

Verifying the crate with Verus (see `README.md`) found no functional or
memory-safety bug on 32-bit and 64-bit targets. For every `char`,
`is_xid_start` and `is_xid_continue` return exactly what the developer's
specification (`spec_is_xid_start`, `spec_is_xid_continue`) says. That
specification equals the Unicode 18.0.0 tables of `ucd-generate`
(`tests/tables/tables.rs`); the proof checks this too. Every `get_unchecked`
index is in bounds, and no arithmetic overflows or panics.

The proof did turn up the following issues, most severe first.

## 1. Wrong answers on targets with a 16-bit `usize` (bug)

Both lookups compute the trie and leaf indices from `ch as usize`:

```rust
.get(ch as usize / 8 / CHUNK)
...
let offset = LEAF_START + chunk as usize * CHUNK / 2 + ch as usize / 8 % CHUNK;
```

Where `usize` has 16 bits, as on Rust's `avr-none` and `msp430-none-elf`
targets, `ch as usize` keeps only the low 16 bits of the code point. Every
code point from U+10000 up is then looked up as `ch & 0xFFFF`, except for the
bit within a byte, which uses `ch as u32 % 8`.

What I confirmed on a real target: the crate cross-compiles for
`msp430-none-elf` (`-Zbuild-std=core`), and there a compile-time assertion
`'\u{20000}' as usize == 0` holds (on x86_64 the same assertion fails). The
counts below come from simulating the lookup arithmetic with a 16-bit
`usize`; I did not execute code on such a target. The simulation, compared
against the `ucd-generate` tables:

| property | wrong answers, 32/64-bit `usize` | wrong answers, 16-bit `usize` |
|---|---|---|
| XID_Start | 0 | 741,633 (33,759 false negatives) |
| XID_Continue | 0 | 760,864 (30,168 false negatives) |

For example, U+10000 (LINEAR B SYLLABLE B008 A) and U+20000 (the first CJK
Extension B ideograph) have both properties, but the lookups would return
`false` for them.

The `get_unchecked` stays in bounds on such targets, because the trie entry
comes from the table and `ch as usize / 8 % CHUNK` is below 64. So the bug is
wrong answers, not undefined behavior.

The Verus proof assumes a 32-bit or 64-bit `usize`, as Verus does by default,
so it does not cover these targets (`src/trusted.rs`, item 5). A fix is to
do the division in `u32` before converting. The indices are at most 2175 and
63, so they fit in any `usize`:

```rust
.get((ch as u32 / 8 / CHUNK as u32) as usize)
...
let offset = LEAF_START + chunk as usize * CHUNK / 2 + (ch as u32 / 8 % CHUNK as u32) as usize;
```

The verified copy keeps the original code, since a fix would change behavior
on those targets.

**Review:** Re-checked with an independent simulation. It reproduces both
counts exactly, and gives 0 wrong answers with a 32- or 64-bit `usize`. The
proposed fix, simulated with a 16-bit `usize`, gives 0 wrong answers for both
properties, and every index and offset fits in 16 bits. The target check was
also repeated (with `RUSTC_BOOTSTRAP=1 cargo build -Zbuild-std=core`):
upstream builds for `msp430-none-elf`, and the compile-time assertion
`'\u{20000}' as usize == 0` holds there, while on x86_64 it fails.

## 2. The `unsafe` block's safety rests on an unchecked property of the generated tables

`LEAF.0.get_unchecked(offset)` is in bounds only because every `TRIE_START`
entry `t` satisfies `LEAF_START + 32 * t + 63 < LEAF.len()`, and every
`TRIE_CONTINUE` entry satisfies the same with `LEAF_CONTINUE`. Nothing in the
crate checks this directly. There is no assertion or dedicated test, and the
generator (`generate/src/main.rs`) ensures it only by construction: positions
come from the layout of the chunks it appends to `LEAF`.

For XID_Continue the margin is zero. The largest entry, `0x9A`, gives offset
`3072 + 32 * 154 + 63 = 8063 = LEAF.len() - 1`.

**[Amended]** The original said that a generator change breaking the property
"by a single half-chunk would make the lookups read past `LEAF` without
failing a test". That is true only of optimized builds.

`tests/compare.rs` looks up every `char`, so such a change makes `cargo test`
compute an offset past `LEAF`. In a debug build, the standard library (Rust
1.100.0 here) checks `get_unchecked`'s precondition and aborts:
"unsafe precondition(s) violated: slice::get_unchecked requires that the index
is within the slice". `cargo test --release` compiles that check out. The
message itself says the check "is optional, and cannot be relied on for
safety".

This was tested on a copy of the crate with the last 20 bytes of `LEAF`
removed (they are zeros). XID_Continue lookups for U+1E960..U+1E9FF then read past the
end of the array:

| command | result |
|---|---|
| `cargo test` | aborts in `compare_all_implementations`, with the message above |
| `cargo test --release` | passes: the bytes read past the end are `Align64`'s zero padding |

Upstream's CI runs `cargo test` in debug mode, so it would catch such a
change. `../verus/README.md` told readers to run `cargo test --release`, the
one configuration that misses it. This copy's README asks for both.

The proof checks the property for these tables (`bounds_check` in
`src/proofs.rs`), and would fail for tables that violate it. Re-running the
proof after regenerating the tables keeps the property checked. So would a
test that checks every trie entry, and that test would also work in release
builds.

**Review:** The figures are confirmed. The largest `TRIE_CONTINUE` entry is
`0x9A`, giving offset 8063. The largest `TRIE_START` entry, `0xA1`, gives 5215.

## 3. The trie does not encode ASCII (design note, not a bug)

The generator skips code points below 0x80 when filling the bitmap. The
trie's first leaf chunk therefore holds zeros for U+0000 to U+007F, and only
the `ch.is_ascii()` branch gives correct answers for ASCII. That branch is
required for correctness, not just a fast path. The proof reflects this: the
trie is shown to agree with the tables from U+0080 up, and the ASCII masks
below that.

The documentation does not say so, and its closing sentence ("performing
lookups in this data structure is straight-line code with no need for
branching") could suggest that the branch is optional. Removing it would
make every ASCII letter, digit and `_` non-identifier.

**Review:** Confirmed. None of the 256 ASCII bits (128 per property) is set in
the trie's leaf chunk.

## 4. Documentation inaccuracies (minor)

- `src/lib.rs:218`: "Uncompressed, these would take 140 K to store". One
  bitmap with a bit per code point up to U+10FFFF takes 139,264 bytes, about
  140 K. The two bitmaps that "these" refers to take 278,528 bytes, about
  279 K.
- `src/lib.rs:84`: typo "characater".
- `src/lib.rs:207`: "The following diagram show" should be "shows".

The documentation's other figures match the tables: 137 unique 512-bit
chunks, 126 leaf chunks after compression, and 10,408 bytes of static tables
(checked by `tests/static_size.rs`). So do the comments on `ZERO_*` and
`LEAF_*`: the proof checks that `TRIE_*[ZERO_*]` selects the leaf chunk at
`LEAF_START` or `LEAF_CONTINUE`, and that this chunk is all zeros.

**Review:** Confirmed: the three line numbers, 137 unique chunks (recounted
from the ranges, with or without ASCII), 126 leaf chunks (8,064 / 64), and
10,408 bytes (the two `u128` masks plus the three tables with their alignment
padding).

## 5. (New) Verified callers in other crates could not use the contract

`../verus/` proved

```rust
pub fn is_xid_start(ch: char) -> (result: bool)
    ensures result == spec::is_xid_start(ch),
```

Claude wrote that verification without an external specification, so it
chose its own. `spec::is_xid_start(ch)` is `in_table(xid_start_table()@, ch
as u32)`: membership in the 702 `ucd-generate` ranges. The choice is sound,
and it means exactly what the developer's specification means (see below).
XID_Continue is the same.

The problem is how the contract is stated. The table is
`#[verifier::opaque]`, and both functions live in the private module `spec`.
Verus shows a caller only a function's `ensures`, so a verified caller in
another crate learns `result == spec::is_xid_start(c)` and nothing more. It
cannot reveal the table, or even name it. A small client crate was verified
against each copy, using Verus `--export` and `--import`:

- Against `../verus/`, `assert(is_xid_start('a'))`,
  `assert(!is_xid_start('1'))` and `assert(is_xid_continue('_'))` all fail.
  Naming the specification, `unicode_ident::spec::is_xid_start`, is error
  E0603 (private module).
- Against this copy, the same assertions are proved. The client can also name
  the specification, and prove `spec_is_xid_start(c) ==>
  spec_is_xid_continue(c)`.

Inside the crate this never showed, because Claude's own proofs could reveal
the table. A client-crate test would have caught it; here it came to light
through the comparison with the developer's specification.

A small change to `../verus/` would also have fixed it. With `pub mod spec;`,
Claude's proof still verifies (54 verified), and a client that calls
`reveal(unicode_ident::spec::xid_start_table)` proves the same assertions and
can name the specification. Removing `#[verifier::opaque]` from the tables
instead lets a client prove the assertions without `reveal`. But it still
cannot name the specification, and Claude's `lemma_sorted_step` then exceeds
Verus's resource limit, even at ten times the default.

Neither specification is wrong. Outside Verus, both were evaluated for every
one of the 1,112,064 `char`s, and compared with three other sources: the
crate's actual results, `tests/tables/tables.rs`, and Unicode 18.0.0's
`DerivedCoreProperties.txt` (downloaded from unicode.org). All five agree on
every code point: 158,716 have XID_Start and 162,081 have XID_Continue.

**Fixed in this copy** by adopting the developer's specification, which is
public and transparent: `spec_is_xid_start` is a decision tree that the
solver can evaluate on any character. `src/lib.rs` is the developer's file
plus proof calls, so the functions ensure exactly the developer's
postconditions. `lemma_spec_start` and `lemma_spec_continue` in
`src/proofs.rs` prove that Claude's ranges agree with the decision trees
(`by (compute)`; see `README.md`), so the existing proof carries over. As a
side effect, the ranges are now checked against the developer's
specification rather than trusted.

## 6. (New) `../verus/README.md` cites an approvals file that does not exist

`../verus/README.md` says the differences from upstream are "all reported by
the change detector and explained in
`code_change_detection/approved_changes.json`". That file is not in the
repository: `code_change_detection/` contains only `detect_changes.py`. Run on
`../verus/`, the detector reports all five differences as unreviewed.

The approvals file now exists, at the path the script reads by default:
`code_change_detection/approved_changes.json`. It records the five differences
(imports, the three statics, `Cargo.toml`). Each has an `agent_note`, which
the report shows as the agent's explanation, to be checked. The `reviewer` and
`note` fields are empty: the script never fills in `reviewer`, and counts a
difference as approved only once a person has. The amendment changed no
executable code, so the five differences and their fingerprints are the same
for `../verus/` and this copy.

## 7. (New, note) The developer's specification is correct, but its `tables.rs` cannot support a proof as written

`../verus_human_writtent_spec/` was reviewed as carefully as Claude's work,
and no mistake was found in it:

- Its decision trees match all the sources listed in item 5, for every `char`.
- Its `is_xid_start` and `is_xid_continue` bodies are upstream's, token for
  token, apart from the `assume(false)` placeholder.
- Its table data is byte-identical to `src/tables.rs`.

Two remarks:

- Its `tables.rs` declares the tables as `exec static NAME: T = ...;`. Verus
  does not let a proof see the value of a static declared this way: in a
  three-element test, `assert(S.0[1] == 2)` fails. A proof about the table
  contents needs the `exec static NAME: T ensures ... { ... }` form, which
  `../verus/` introduced and this copy keeps. That form turns each
  initializer into a block expression, with the same value, and the change
  detector reports it.
- It has no `Cargo.toml`, so it can be checked only with
  `verus src/lib.rs --crate-type=lib`. That reports 13 verified, trivially,
  because of the `assume(false)`s.

## 8. (New) The `vstd` dependency keeps the verified copies from replacing upstream

Both verified copies (`../verus/` and this one) depend on `vstd` in normal
builds. The `verus!` macro has to run there too, to erase the ghost code. The
change detector reports this as the `Cargo.toml` difference. The compiled code
is unaffected: its optimized LLVM IR is identical to upstream's. But the
dependency has costs that no test detects:

- **A dependency cycle for users of `proc-macro2` and `syn`.** These two
  crates are unicode-ident's main dependents. vstd's proc macros
  (`verus_builtin_macros`, `verus_state_machines_macros`) depend on
  `proc-macro2`, `syn` and `verus_syn`, and those depend on unicode-ident.
  A project that uses `proc-macro2` and patches unicode-ident to this copy
  fails to build:

  ```text
  error: cyclic package dependency: package `proc-macro2 v1.0.107` depends on itself. Cycle:
  package `proc-macro2 v1.0.107`
      ... which satisfies dependency `proc-macro2 = "^1.0.106"` of package `verus_builtin_macros v0.0.0-2026-11-22-0344`
      ... which satisfies dependency `verus_builtin_macros = "=0.0.0-2026-11-22-0344"` of package `vstd v0.0.0-2026-11-22-0344`
      ... which satisfies dependency `vstd = "=0.0.0-2026-11-22-0344"` of package `unicode-ident v1.0.27 (.../verus_fixed)`
      ... which satisfies dependency `unicode-ident = "^1.0"` of package `proc-macro2 v1.0.107`
  ```

  The same project builds with unicode-ident patched to upstream. The copy
  builds on its own only because the proc macros then use crates.io's
  unicode-ident, which is a different package.
- **The declared minimum Rust version no longer holds.** `Cargo.toml` still
  says `rust-version = "1.71"`. With the lockfile, the added dependencies
  include hashbrown 0.17.2 and indexmap 2.14.2 (through
  `verus_state_machines_macros`), which declare `rust-version = "1.85"`. vstd
  declares no `rust-version`. Building on 1.71 was not tried, since no such
  toolchain is installed here.
- **Fewer targets.** vstd does not build for `msp430-none-elf`, which lacks
  atomics; upstream does (item 1 covers that target). Both build for
  `thumbv7em-none-eabihf`.

Fixing this needs a way to build the annotated source without vstd, which this
verification does not attempt. Until then, the verified copies are evidence
about upstream's code, not replacements for it.

## Not in the crate: the change-detection script crashes on this repository

`python3 code_change_detection/detect_changes.py src/ verus/` reads every file
under `tests/` as UTF-8 text. It stops with a `UnicodeDecodeError` on
upstream's binary `tests/fst/xid_start.fst` before comparing anything. This
does not depend on the verified copy, since the file is read from the
upstream crate. `tools/run_detect_changes.py` runs the script unmodified, but
with text-mode reads that decode invalid UTF-8 losslessly (Python's
`surrogateescape`). Text files decode exactly as before, and identical binary
files still compare equal:

```sh
python3 verus_fixed/tools/run_detect_changes.py code_change_detection/detect_changes.py src verus_fixed
```

**Review:** Confirmed. Run directly, the script raises `UnicodeDecodeError`
on `tests/fst/xid_start.fst`. Through the wrapper it completes, and reports
the five differences of item 6.
