# Issues found while verifying unicode-ident 1.0.27

Verifying the crate with Verus (see `README.md`) found no functional or
memory-safety bug on 32-bit and 64-bit targets. For every `char`,
`is_xid_start` and `is_xid_continue` return exactly what the Unicode 18.0.0
tables of `ucd-generate` (`tests/tables/tables.rs`) say. Every
`get_unchecked` index is in bounds, and no arithmetic overflows or panics.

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

## 2. The `unsafe` block's safety rests on an unchecked property of the generated tables

`LEAF.0.get_unchecked(offset)` is in bounds only because every `TRIE_START`
entry `t` satisfies `LEAF_START + 32 * t + 63 < LEAF.len()`, and every
`TRIE_CONTINUE` entry satisfies the same with `LEAF_CONTINUE`. Nothing in the
crate checks this. There is no assertion or test, and the generator
(`generate/src/main.rs`) ensures it only by construction: positions come from
the layout of the chunks it appends to `LEAF`.

For XID_Continue the margin is zero. The largest entry, `0x9A`, gives offset
`3072 + 32 * 154 + 63 = 8063 = LEAF.len() - 1`. Any change to the generator
that broke the property by a single half-chunk would make the lookups read
past `LEAF` without failing a test. The proof now checks the property for
these tables (`bounds_check` in `src/proofs.rs`), and would fail for tables
that violate it. Re-running the proof after regenerating the tables, or
adding a test that checks every trie entry, would keep it checked.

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
python3 verus/tools/run_detect_changes.py code_change_detection/detect_changes.py src/ verus/
```
