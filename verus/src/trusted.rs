//! The trusted base of the verification.
//!
//! This crate adds no trusted code of its own: it contains no `assume`,
//! `admit`, axiom, `#[verifier::external_body]`, `#[verifier::external]`, or
//! `assume_specification`, so this module is empty. Everything in `lib.rs`,
//! `tables.rs`, `spec.rs` and `proofs.rs` is checked by Verus.
//!
//! What the proof does rely on, without checking it:
//!
//! 1. Verus itself (version 0.2026.11.22.1ce6a59): its verifier, the Z3 SMT
//!    solver, and the interpreter that evaluates the `by (compute_only)`
//!    assertions in `proofs.rs` (`lemma_computed_start` and
//!    `lemma_computed_continue` run the trie checker on the actual tables).
//!
//! 2. The specifications that vstd gives to the standard-library functions the
//!    lookups call:
//!    - `char::is_ascii`: returns `c <= '\u{7F}'`;
//!    - `<[T]>::get` with a `usize` index: `Some(&s[i])` if `i < s.len()`,
//!      otherwise `None`;
//!    - `Option::unwrap_or`;
//!    - array indexing `a[i]` (with its bounds check) and the coercion of an
//!      array to a slice;
//!    - `<[T]>::get_unchecked`: requires `i < s.len()` (proved at the call
//!      site), returns `&s[i]`;
//!    - `u8::wrapping_shr`: returns `x >> (n % 8)`.
//!
//! 3. The specification's data: `spec.rs` defines XID_Start and XID_Continue by
//!    the code point ranges that `ucd-generate` 0.3.1 produced from the Unicode
//!    18.0.0 character database (copied from `tests/tables/tables.rs`). The
//!    proof shows that the crate agrees with these ranges for every `char`; it
//!    cannot show that the ranges themselves are the Unicode properties.
//!
//! 4. That a normal (non-Verus) build compiles the same code that Verus
//!    checked: the `verus!` macro erases the specifications and proofs, and
//!    `code_change_detection/detect_changes.py` compares the erased code with
//!    the original crate.
//!
//! 5. That `usize` has 32 or 64 bits, which is what Verus assumes when no
//!    `global size_of usize` is declared. The result does not carry over to
//!    targets with a 16-bit `usize` (such as AVR or MSP430): there
//!    `ch as usize` truncates code points above U+FFFF, and the lookups return
//!    wrong answers for them (see `ISSUES.md`). The `get_unchecked` offset
//!    stays in bounds even there, because the trie entry is read from the
//!    table and `ch as usize / 8 % CHUNK` is below 64.
