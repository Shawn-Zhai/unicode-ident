# Spec amendment summary: unicode-ident 1.0.27

This note explains how Claude's Verus verification of `unicode-ident` was
amended against a specification written by a developer, and what that
human-written specification added. Three versions of the crate are involved:

| folder | contents |
|---|---|
| `verus/` | Claude's verification: proofs, and a specification of Claude's choosing |
| `verus_human_writtent_spec/` | the developer's specification of the two public functions, with `assume(false)` in place of proofs |
| `verus_fixed/` | Claude's verification, amended to prove the developer's specification |

## In short

Claude wrote its verification without any external reference, so it had to
choose its own specification: the `ucd-generate` range tables. That is
expected, not a flaw, and its proof was sound. Its specification also means
exactly what the developer's means, since the two agree on every character.

The amendment makes `is_xid_start` and `is_xid_continue` prove the
developer's postconditions, word for word. No executable code changed, and
callers are promised nothing logically new.

The meaningful contribution of the human-written spec is that verified code
in other crates can now use the contract. Any crate could always call the two
functions. But under Claude's contract, a verified caller could not prove
anything about the result, not even that `'a'` is XID_Start. Under the
developer's contract, it can.

## The amendment

Claude's contract (`verus/`):

```rust
pub fn is_xid_start(ch: char) -> (result: bool)
    ensures
        result == spec::is_xid_start(ch),

// in src/spec.rs, a private module:
pub open spec fn is_xid_start(ch: char) -> bool {
    in_table(xid_start_table()@, ch as u32)  // some range of the table contains ch
}
#[verifier::opaque]
pub open spec fn xid_start_table() -> [(u32, u32); 702] { /* ranges from tests/tables/tables.rs */ }
```

The developer's contract, which `verus_fixed/` now proves:

```rust
/// Membership in Unicode 18.0 XID_Start, independent of trie compression.
pub open spec fn spec_is_xid_start(ch: char) -> bool {
    let cp = (ch as u32) as int;
    if cp < 0xD7B0 { /* ... a decision tree over the code point ... */ } else { /* ... */ }
}

pub fn is_xid_start(ch: char) -> (result: bool)
    ensures result == spec_is_xid_start(ch),
```

`is_xid_continue` changed in the same way. In `spec_diff.py`'s terms:

| change | size |
|---|---|
| `ensures` clauses replaced | 2 |
| developer's spec functions added, verbatim | 2 functions, 1,756 lines |
| new bridge lemmas (developer's spec = Claude's ranges) | 2 |
| existing lemmas re-targeted to the developer's spec | 4, with one `ensures` line and one call each |
| executable code | 0 lines |
| verification | 54 → 56 verified, 0 errors; about 6 s longer |

## What the human-written spec contributed: a contract callers can use

When verified code calls a function, Verus does not look at the function's
body. All the caller learns about the result is the function's `ensures`
clause. So a contract is only as useful as what a caller can prove from it.

Under Claude's contract, a caller learns `result == spec::is_xid_start(c)`, and
cannot get any further:

- **The table is hidden.** `spec::is_xid_start` is defined through
  `xid_start_table`, which is `#[verifier::opaque]`: the solver does not know
  its contents unless the code calls `reveal(xid_start_table)`.
- **The caller cannot reveal it, or even name it.** Both functions live in
  the private module `spec`, so naming them from another crate is Rust error
  E0603.

Inside unicode-ident this never showed, because Claude's own proofs could
reveal the table. Under the developer's contract, a caller learns
`result == spec_is_xid_start(c)`. That function is public and transparent, so
the caller can name it, and the solver can evaluate its decision tree on any
character.

A verified client crate (Verus `--export` / `--import`) shows the difference:

| in a client crate | against `verus/` | against `verus_fixed/` |
|---|---|---|
| `assert(is_xid_start('a'))` | fails | proved |
| `assert(!is_xid_start('1'))` | fails | proved |
| `assert(is_xid_continue('_'))` | fails | proved |
| name the spec in an assertion | error E0603: `module spec is private` | `unicode_ident::spec_is_xid_start(c)` |
| `spec_is_xid_start(c) ==> spec_is_xid_continue(c)` | cannot be stated | proved |

For a real caller, suppose a verified lexer must prove that a token starting
with a digit is never an identifier. That needs `!is_xid_start(d)` for every
digit `d`, which is provable only under the developer's contract. The lexer
can also state its own contract in the developer's terms, for example
`ensures r ==> unicode_ident::spec_is_xid_start(first)`.

A client-crate test of Claude's own could have revealed this. Here it came to
light through the comparison with the developer's spec, which also shows what
a usable contract looks like: public, and written so that the solver can
evaluate it.

The developer's spec is not the only fix. With `pub mod spec;` in `verus/`,
Claude's proof still verifies (54 verified), and a client that calls
`reveal(unicode_ident::spec::xid_start_table)` proves the same assertions and
can name the spec. Removing `#[verifier::opaque]` from the tables instead lets
a client prove the assertions without `reveal`. But it still cannot name the
spec, since the module is still private, and Claude's `lemma_sorted_step` then
exceeds Verus's resource limit, even at ten times the default.

## Other effects, of little consequence here

- **The proof now establishes the developer's exact text,** which a reviewer
  can confirm with a `diff`. Since the two specifications are equivalent, this
  changes nothing in substance.
- **The trusted specification changed.** The proof used to trust the
  `ucd-generate` ranges to be the Unicode properties. It now trusts the
  developer's decision trees, and checks the ranges against them (the bridge
  lemmas `lemma_spec_start` and `lemma_spec_continue`). This would catch a
  mistake that one formulation makes and the other does not. Mutation tests
  confirm the check works: changing one code point on either side makes
  verification fail. But neither side had such a mistake, and both may well
  derive from the same Unicode data.

## What it did not show

- **No disagreement in meaning.** Both specs agree on all 1,112,064 `char`s.
  They also agree with the crate's actual output, and with Unicode 18.0.0's
  `DerivedCoreProperties.txt` (158,716 XID_Start and 162,081 XID_Continue code
  points). Logically, the new `ensures` clauses promise nothing new, since
  they are equivalent to the old ones. `amendment_notes.json` labels them
  `gap` because of what callers outside the crate can now prove, not because
  anything new is true.
- **No mistakes in the developer's spec, but it could not be proved as
  written.** Its `tables.rs` declares the tables as `exec static NAME: T =
  ...;`, and Verus does not let a proof see the value of a static declared
  that way. The proof needed Claude's rewrite of the tables (`exec static ...
  ensures ...`) and Claude's trie checker. The developer's spec supplied the
  target, and Claude's work supplied the proof.
- **`compare_specs.py` says little either way.** It proves `verus_fixed/`
  equivalent to the developer's spec, but only because the text is identical.
  For `verus/` it reports every obligation unproved. That is because nothing
  relates the two formulations, not because they differ.

## How to check

From the repository root:

```sh
# the proof of the developer's contract: "56 verified, 0 errors"
(cd verus_fixed && verus src/lib.rs --crate-type=lib --no-cheating)

# the developer's spec functions are copied verbatim (prints nothing)
diff <(sed -n '272,2030p' verus_human_writtent_spec/src/lib.rs) <(sed -n '279,2037p' verus_fixed/src/lib.rs)

# the spec changes, explained item by item
python3 spec_amendment_diff/spec_diff.py verus verus_fixed
```

The client crate behind the table above is short:

```rust
use vstd::prelude::*;
verus! {
fn client(c: char) {
    let a = unicode_ident::is_xid_start('a');
    assert(a);
    let one = unicode_ident::is_xid_start('1');
    assert(!one);
    let under = unicode_ident::is_xid_continue('_');
    assert(under);
    let x = unicode_ident::is_xid_start(c);
    assert(x == unicode_ident::spec_is_xid_start(c));
    assert(unicode_ident::spec_is_xid_start(c) ==> unicode_ident::spec_is_xid_continue(c));
}
fn main() {}
}
```

```sh
verus verus_fixed/src/lib.rs --crate-type=lib --crate-name unicode_ident \
    --export fixed.vir --compile -o libunicode_ident.rlib
verus client.rs --extern unicode_ident=libunicode_ident.rlib --import unicode_ident=fixed.vir
```

Against `verus/`, use only the first three assertions, since the last two
name the developer's spec, which `verus/` does not have.

More detail: `spec_diff_report.md` describes each changed item, with notes.
In `../verus_fixed/ISSUES.md`, item 5 covers the same change and item 7 the
developer's spec; the other items concern the crate itself and the review.
