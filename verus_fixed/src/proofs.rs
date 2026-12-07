//! Proof that `is_xid_start` and `is_xid_continue` meet their specification,
//! `spec_is_xid_start` and `spec_is_xid_continue` (in `lib.rs`).
//!
//! The proof goes through the reference ranges of `spec.rs` (the range tables
//! of `ucd-generate`), in two steps:
//!
//! 1. The lookup tables agree with the ranges. Above ASCII the lookups read a
//!    bit out of a compressed bitmap: a trie whose leaves are 512-bit chunks
//!    (see the crate documentation). The proof that this bitmap agrees with
//!    the ranges has two halves:
//!
//!    - A checker, `check`, compares the bitmap with the ranges one chunk at a
//!      time. Verus's interpreter runs it on the actual tables
//!      (`by (compute_only)`, in `lemma_computed_*`).
//!    - `lemma_check` proves the checker sound: if it accepts, every bit of the
//!      chunks it checked agrees with the ranges.
//!
//!    The same computations establish that every `LEAF` offset a lookup can
//!    compute is in bounds (which the `get_unchecked` relies on) and that the
//!    `ASCII_START` and `ASCII_CONTINUE` masks agree with the ranges below 128.
//!
//! 2. The ranges agree with the specification's decision trees
//!    (`lemma_spec_start`, `lemma_spec_continue`).
//!
//! This module is ghost code: it is erased in a normal build.

// Glob imports: a normal build erases the spec items used here (`in_table`,
// `xid_start_table`, `spec_leaf`, ...), and with them every use of the imports.
#[allow(unused_imports)]
use crate::spec::*;
#[allow(unused_imports)]
use crate::tables::*;
use vstd::prelude::*;

verus! {

// =============================================================================================
// The bitmap that the lookups decode. `start` selects XID_Start's tables (`true`) or
// XID_Continue's (`false`).
// =============================================================================================

pub(crate) open spec fn trie_len(start: bool) -> int {
    if start {
        511
    } else {
        1793
    }
}

pub(crate) open spec fn zero(start: bool) -> int {
    if start {
        ZERO_START as int
    } else {
        ZERO_CONTINUE as int
    }
}

pub(crate) open spec fn base(start: bool) -> int {
    if start {
        LEAF_START as int
    } else {
        LEAF_CONTINUE as int
    }
}

pub(crate) open spec fn leaf() -> Seq<u8> {
    spec_leaf()@
}

/// The trie entry that a lookup uses for chunk `k`: `TRIE.0.get(k).unwrap_or(&TRIE.0[ZERO])`.
/// (Written with array indexing, which the interpreter evaluates without copying the table.)
#[verifier::memoize]
pub(crate) open spec fn chunk_at(start: bool, k: int) -> u8 {
    if start {
        if 0 <= k < 511 {
            spec_trie_start()[k]
        } else {
            spec_trie_start()[ZERO_START as int]
        }
    } else {
        if 0 <= k < 1793 {
            spec_trie_continue()[k]
        } else {
            spec_trie_continue()[ZERO_CONTINUE as int]
        }
    }
}

/// The `LEAF` offset that a lookup of code point `c` reads.
pub(crate) open spec fn leaf_offset(start: bool, c: int) -> int {
    base(start) + chunk_at(start, c / 8 / 64) as int * 64 / 2 + c / 8 % 64
}

/// Bit `k` of `b`, as a lookup tests it: `b.wrapping_shr(k) & 1 != 0` (for `k < 8`).
pub(crate) open spec fn bit_of(b: u8, k: u32) -> bool {
    b >> k & 1 != 0
}

/// The bit that a lookup of code point `c` returns (for `c >= 128`).
pub(crate) open spec fn trie_bit(start: bool, c: int) -> bool {
    bit_of(leaf()[leaf_offset(start, c)], (c % 8) as u32)
}

/// The ASCII mask that a lookup of a code point below 128 tests.
pub(crate) open spec fn ascii_mask(start: bool) -> u128 {
    if start {
        ASCII_START
    } else {
        ASCII_CONTINUE
    }
}

/// The bit that a lookup of code point `c < 128` returns: `MASK & (1 << c) != 0`.
pub(crate) open spec fn ascii_bit(start: bool, c: u128) -> bool {
    ascii_mask(start) & (1u128 << c) != 0
}

// =============================================================================================
// The range tables of the specification.
// =============================================================================================

pub(crate) open spec fn ranges(start: bool) -> Seq<(u32, u32)> {
    if start {
        xid_start_table()@
    } else {
        xid_continue_table()@
    }
}

#[verifier::memoize]
pub(crate) open spec fn nranges(start: bool) -> int {
    ranges(start).len() as int
}

/// Range `t` of the table (with array indexing, as in `chunk_at`).
pub(crate) open spec fn range_at(start: bool, t: int) -> (u32, u32) {
    if start {
        xid_start_table()[t]
    } else {
        xid_continue_table()[t]
    }
}

#[verifier::memoize]
pub(crate) open spec fn lo(start: bool, t: int) -> int {
    range_at(start, t).0 as int
}

#[verifier::memoize]
pub(crate) open spec fn hi(start: bool, t: int) -> int {
    range_at(start, t).1 as int
}

/// Whether code point `c` is in one of the ranges `k..e`.
pub(crate) open spec fn in_window(start: bool, k: int, e: int, c: int) -> bool {
    exists|t: int| k <= t < e && lo(start, t) <= c && c <= #[trigger] hi(start, t)
}

/// Whether code point `c` is in one of the ranges.
pub(crate) open spec fn in_ranges(start: bool, c: int) -> bool {
    in_window(start, 0, nranges(start), c)
}

/// `in_window`, computably.
pub(crate) open spec fn in_window_dec(start: bool, k: int, e: int, c: int) -> bool
    decreases e - k,
{
    if k >= e {
        false
    } else {
        (lo(start, k) <= c && c <= hi(start, k)) || in_window_dec(start, k + 1, e, c)
    }
}

/// The ranges are nonempty, sorted and disjoint.
pub(crate) open spec fn sorted(start: bool) -> bool {
    &&& forall|t: int| 0 <= t < nranges(start) ==> #[trigger] lo(start, t) <= hi(start, t)
    &&& forall|t1: int, t2: int|
        0 <= t1 < t2 < nranges(start) ==> #[trigger] hi(start, t1) < #[trigger] lo(start, t2)
}

/// Index of the first range above ASCII.
pub(crate) open spec fn first_range(start: bool) -> int {
    if start {
        2
    } else {
        4
    }
}

// =============================================================================================
// The checker, run by the interpreter. The bitmap is checked one 512-bit chunk (code points
// `512 * q .. 512 * (q + 1)`) at a time, keeping a cursor `i` into the ranges: the ranges before
// `i` end before the chunk. A chunk that no range meets may use the trie's all-zero leaf chunk,
// and one that a single range covers may use the all-ones leaf chunk; otherwise the chunk's
// bits are compared one by one with the ranges that meet it.
// =============================================================================================

/// The first code point of chunk `q` that the trie must agree on: below 128 the lookups use the
/// ASCII masks instead (and the trie's first leaf chunk has zeros there).
pub(crate) open spec fn pos_of(q: int) -> int {
    if q == 0 {
        128
    } else {
        512 * q
    }
}

/// The trie entry of the all-zero leaf chunk, and of the all-ones leaf chunk.
pub(crate) open spec fn zero_id(start: bool) -> u8 {
    chunk_at(start, -1)
}

pub(crate) open spec fn ones_id(start: bool) -> u8 {
    if start {
        0x95
    } else {
        0x35
    }
}

/// The 64 bytes of the leaf chunk for trie entry `id`.
pub(crate) open spec fn leaf_chunk_of(start: bool, id: u8) -> Seq<u8> {
    let off = base(start) + id as int * 64 / 2;
    leaf().subrange(off, off + 64)
}

/// The leaf chunk that the trie maps chunk `q` to.
#[verifier::memoize]
pub(crate) open spec fn leaf_chunk(start: bool, q: int) -> Seq<u8> {
    leaf_chunk_of(start, chunk_at(start, q))
}

/// The first index `j >= i` of a range that starts at or after `x`, or `nranges`.
pub(crate) open spec fn scan(start: bool, i: int, x: int) -> int
    decreases nranges(start) - i,
{
    if i >= nranges(start) {
        i
    } else if lo(start, i) >= x {
        i
    } else {
        scan(start, i + 1, x)
    }
}

/// Bit `j` of the leaf chunk `lc`.
pub(crate) open spec fn lbit(lc: Seq<u8>, j: int) -> bool {
    bit_of(lc[j / 8], (j % 8) as u32)
}

/// Whether bits `a..b` of `lc` all equal `v`.
pub(crate) open spec fn bits_eq(lc: Seq<u8>, a: int, b: int, v: bool) -> bool
    decreases b - a,
{
    if b <= a {
        true
    } else if b - a == 1 {
        lbit(lc, a) == v
    } else {
        let m = a + (b - a) / 2;
        bits_eq(lc, a, m, v) && bits_eq(lc, m, b, v)
    }
}

/// Whether, for the code points `pos..end` of a chunk whose first code point is `cb` and whose
/// leaf chunk is `lc`, the bits are set exactly on the ranges `k..e`.
pub(crate) open spec fn runs_ok(
    start: bool,
    lc: Seq<u8>,
    cb: int,
    k: int,
    e: int,
    pos: int,
    end: int,
) -> bool
    decreases e - k,
{
    if k >= e {
        bits_eq(lc, pos - cb, end - cb, false)
    } else if hi(start, k) < pos {
        runs_ok(start, lc, cb, k + 1, e, pos, end)
    } else {
        let a = if lo(start, k) < pos {
            pos
        } else {
            lo(start, k)
        };
        let b = if hi(start, k) + 1 < end {
            hi(start, k) + 1
        } else {
            end
        };
        bits_eq(lc, pos - cb, a - cb, false) && bits_eq(lc, a - cb, b - cb, true) && runs_ok(
            start,
            lc,
            cb,
            k + 1,
            e,
            b,
            end,
        )
    }
}

/// Whether chunk `q` agrees with the ranges, given that the ranges that meet it are `i..e`.
pub(crate) open spec fn chunk_ok(start: bool, q: int, i: int, e: int) -> bool {
    let pos = pos_of(q);
    let end = 512 * (q + 1);
    if q > 0 && e == i && chunk_at(start, q) == zero_id(start) {
        true
    } else if q > 0 && e == i + 1 && lo(start, i) <= pos && end - 1 <= hi(start, i) && chunk_at(
        start,
        q,
    ) == ones_id(start) {
        true
    } else {
        runs_ok(start, leaf_chunk(start, q), 512 * q, i, e, pos, end)
    }
}

/// Checks chunk `q` with cursor `i`; returns the cursor for chunk `q + 1`, or -1.
pub(crate) open spec fn check_chunk(start: bool, q: int, i: int) -> int {
    let end = 512 * (q + 1);
    let e = scan(start, i, end);
    if chunk_ok(start, q, i, e) {
        if e > i && hi(start, e - 1) >= end {
            e - 1
        } else {
            e
        }
    } else {
        -1
    }
}

/// Checks chunks `q_lo..q_hi` with cursor `i`; returns the cursor for chunk `q_hi`, or -1.
pub(crate) open spec fn check(start: bool, q_lo: int, q_hi: int, i: int) -> int
    decreases q_hi - q_lo,
{
    if q_hi <= q_lo {
        i
    } else if q_hi - q_lo == 1 {
        check_chunk(start, q_lo, i)
    } else {
        let q_mid = q_lo + (q_hi - q_lo) / 2;
        let i_mid = check(start, q_lo, q_mid, i);
        if i_mid < 0 {
            -1
        } else {
            check(start, q_mid, q_hi, i_mid)
        }
    }
}

// =============================================================================================
// Further facts about the tables that the checker's soundness needs, in computable form.
// =============================================================================================

/// The adjacent ranges `a..b` are nonempty, and each ends before the next starts.
pub(crate) open spec fn sorted_check(start: bool, a: int, b: int) -> bool
    decreases b - a,
{
    if b <= a {
        true
    } else if b - a == 1 {
        lo(start, a) <= hi(start, a) && (a + 1 < nranges(start) ==> hi(start, a) < lo(start, a + 1))
    } else {
        let m = a + (b - a) / 2;
        sorted_check(start, a, m) && sorted_check(start, m, b)
    }
}

/// The leaf chunk of trie entry `id` lies within `LEAF`.
pub(crate) open spec fn id_in_bounds(start: bool, id: u8) -> bool {
    base(start) + id as int * 64 / 2 + 64 <= 8064
}

/// The trie entries `a..b` have their leaf chunks within `LEAF`.
pub(crate) open spec fn bounds_check(start: bool, a: int, b: int) -> bool
    decreases b - a,
{
    if b <= a {
        true
    } else if b - a == 1 {
        id_in_bounds(start, chunk_at(start, a))
    } else {
        let m = a + (b - a) / 2;
        bounds_check(start, a, m) && bounds_check(start, m, b)
    }
}

/// The bytes `a..b` of `s` all equal `v`.
pub(crate) open spec fn bytes_eq(s: Seq<u8>, a: int, b: int, v: u8) -> bool
    decreases b - a,
{
    if b <= a {
        true
    } else if b - a == 1 {
        s[a] == v
    } else {
        let m = a + (b - a) / 2;
        bytes_eq(s, a, m, v) && bytes_eq(s, m, b, v)
    }
}

/// The ranges before `first_range` end below 128, the one after starts at or above it.
pub(crate) open spec fn ascii_ranges_ok(start: bool) -> bool {
    &&& 0 < first_range(start) < nranges(start)
    &&& hi(start, first_range(start) - 1) < 128
    &&& 128 <= lo(start, first_range(start))
}

/// The ASCII mask agrees with the ranges on the code points `a..b`.
pub(crate) open spec fn ascii_check(start: bool, a: int, b: int) -> bool
    decreases b - a,
{
    if b <= a {
        true
    } else if b - a == 1 {
        ascii_bit(start, a as u128) == in_window_dec(start, 0, first_range(start), a)
    } else {
        let m = a + (b - a) / 2;
        ascii_check(start, a, m) && ascii_check(start, m, b)
    }
}

/// Everything that the interpreter establishes about one property's tables.
pub(crate) open spec fn computed(start: bool) -> bool {
    &&& sorted_check(start, 0, nranges(start))
    &&& bounds_check(start, 0, trie_len(start))
    &&& id_in_bounds(start, ones_id(start))
    &&& bytes_eq(leaf_chunk_of(start, zero_id(start)), 0, 64, 0)
    &&& bytes_eq(leaf_chunk_of(start, ones_id(start)), 0, 64, 0xFF)
    &&& ascii_ranges_ok(start)
    &&& hi(start, nranges(start) - 1) < 512 * trie_len(start)
    &&& ascii_check(start, 0, 128)
    &&& check(start, 0, trie_len(start), first_range(start)) >= 0
}

// =============================================================================================
// The computations. Each table function is revealed so that the interpreter can evaluate it.
// =============================================================================================

proof fn lemma_computed_start()
    ensures
        computed(true),
{
    reveal(spec_trie_start);
    reveal(spec_leaf);
    reveal(xid_start_table);
    assert(computed(true)) by (compute_only);
}

proof fn lemma_computed_continue()
    ensures
        computed(false),
{
    reveal(spec_trie_continue);
    reveal(spec_leaf);
    reveal(xid_continue_table);
    assert(computed(false)) by (compute_only);
}

// =============================================================================================
// From the computed facts to quantified ones.
// =============================================================================================

/// The quantified facts about one property's tables that the soundness proofs use.
pub(crate) open spec fn facts(start: bool) -> bool {
    &&& sorted(start)
    &&& forall|k: int| id_in_bounds(start, #[trigger] chunk_at(start, k))
    &&& id_in_bounds(start, ones_id(start))
    &&& forall|m: int| 0 <= m < 64 ==> #[trigger] leaf_chunk_of(start, zero_id(start))[m] == 0
    &&& forall|m: int| 0 <= m < 64 ==> #[trigger] leaf_chunk_of(start, ones_id(start))[m] == 0xFF
    &&& ascii_ranges_ok(start)
    &&& hi(start, nranges(start) - 1) < 512 * trie_len(start)
}

proof fn lemma_sorted_check(start: bool, a: int, b: int)
    requires
        sorted_check(start, a, b),
    ensures
        forall|t: int|
            a <= t < b ==> #[trigger] lo(start, t) <= hi(start, t) && (t + 1 < nranges(start)
                ==> hi(start, t) < lo(start, t + 1)),
    decreases b - a,
{
    if b - a > 1 {
        let m = a + (b - a) / 2;
        lemma_sorted_check(start, a, m);
        lemma_sorted_check(start, m, b);
    }
}

proof fn lemma_sorted_step(start: bool, t1: int, t2: int)
    requires
        forall|t: int|
            0 <= t < nranges(start) ==> #[trigger] lo(start, t) <= hi(start, t) && (t + 1
                < nranges(start) ==> hi(start, t) < lo(start, t + 1)),
        0 <= t1 < t2 < nranges(start),
    ensures
        hi(start, t1) < lo(start, t2),
    decreases t2 - t1,
{
    assert(lo(start, t1) <= hi(start, t1));
    if t2 > t1 + 1 {
        lemma_sorted_step(start, t1, t2 - 1);
        assert(lo(start, t2 - 1) <= hi(start, t2 - 1));
    }
}

proof fn lemma_sorted(start: bool)
    requires
        sorted_check(start, 0, nranges(start)),
    ensures
        sorted(start),
{
    lemma_sorted_check(start, 0, nranges(start));
    assert forall|t1: int, t2: int| 0 <= t1 < t2 < nranges(start) implies hi(start, t1) < lo(
        start,
        t2,
    ) by {
        lemma_sorted_step(start, t1, t2);
    }
}

proof fn lemma_bounds_check(start: bool, a: int, b: int)
    requires
        bounds_check(start, a, b),
    ensures
        forall|k: int| a <= k < b ==> id_in_bounds(start, #[trigger] chunk_at(start, k)),
    decreases b - a,
{
    if b - a > 1 {
        let m = a + (b - a) / 2;
        lemma_bounds_check(start, a, m);
        lemma_bounds_check(start, m, b);
    }
}

proof fn lemma_bytes_eq(s: Seq<u8>, a: int, b: int, v: u8)
    requires
        bytes_eq(s, a, b, v),
    ensures
        forall|m: int| a <= m < b ==> #[trigger] s[m] == v,
    decreases b - a,
{
    if b - a > 1 {
        let m = a + (b - a) / 2;
        lemma_bytes_eq(s, a, m, v);
        lemma_bytes_eq(s, m, b, v);
    }
}

proof fn lemma_facts(start: bool)
    ensures
        facts(start),
        check(start, 0, trie_len(start), first_range(start)) >= 0,
        ascii_check(start, 0, 128),
{
    if start {
        lemma_computed_start();
    } else {
        lemma_computed_continue();
    }
    lemma_sorted(start);
    lemma_bounds_check(start, 0, trie_len(start));
    assert forall|k: int| id_in_bounds(start, #[trigger] chunk_at(start, k)) by {
        if !(0 <= k < trie_len(start)) {
            assert(chunk_at(start, k) == chunk_at(start, zero(start)));
        }
    }
    lemma_bytes_eq(leaf_chunk_of(start, zero_id(start)), 0, 64, 0);
    lemma_bytes_eq(leaf_chunk_of(start, ones_id(start)), 0, 64, 0xFF);
}

// =============================================================================================
// Soundness of the checker.
// =============================================================================================

/// The ranges before `i` end before chunk `q`.
pub(crate) open spec fn inv(start: bool, q: int, i: int) -> bool {
    &&& 0 <= i <= nranges(start)
    &&& forall|t: int| 0 <= t < i ==> #[trigger] hi(start, t) < pos_of(q)
}

proof fn lemma_bit_of_const(b: u8, k: u32)
    requires
        k < 8,
    ensures
        b == 0 ==> !bit_of(b, k),
        b == 0xFF ==> bit_of(b, k),
{
    assert(b == 0 ==> b >> k & 1 == 0) by (bit_vector)
        requires
            k < 8,
    ;
    assert(b == 0xFF ==> b >> k & 1 == 1) by (bit_vector)
        requires
            k < 8,
    ;
}

proof fn lemma_bits_eq(lc: Seq<u8>, a: int, b: int, v: bool)
    requires
        bits_eq(lc, a, b, v),
    ensures
        forall|j: int| a <= j < b ==> #[trigger] lbit(lc, j) == v,
    decreases b - a,
{
    if b - a > 1 {
        let m = a + (b - a) / 2;
        lemma_bits_eq(lc, a, m, v);
        lemma_bits_eq(lc, m, b, v);
    }
}

proof fn lemma_scan(start: bool, i: int, x: int)
    requires
        0 <= i <= nranges(start),
    ensures
        i <= scan(start, i, x) <= nranges(start),
        forall|t: int| i <= t < scan(start, i, x) ==> #[trigger] lo(start, t) < x,
        scan(start, i, x) < nranges(start) ==> lo(start, scan(start, i, x)) >= x,
    decreases nranges(start) - i,
{
    if i < nranges(start) && lo(start, i) < x {
        lemma_scan(start, i + 1, x);
    }
}

proof fn lemma_runs_ok(start: bool, lc: Seq<u8>, cb: int, k: int, e: int, pos: int, end: int)
    requires
        sorted(start),
        0 <= k <= e <= nranges(start),
        forall|t: int| k <= t < e ==> #[trigger] lo(start, t) < end,
        pos <= end,
        runs_ok(start, lc, cb, k, e, pos, end),
    ensures
        forall|c: int| pos <= c < end ==> (lbit(lc, c - cb) <==> in_window(start, k, e, c)),
    decreases e - k,
{
    if k >= e {
        lemma_bits_eq(lc, pos - cb, end - cb, false);
        assert forall|c: int| pos <= c < end implies (lbit(lc, c - cb) <==> in_window(
            start,
            k,
            e,
            c,
        )) by {
            assert(!lbit(lc, c - cb));
        }
    } else if hi(start, k) < pos {
        lemma_runs_ok(start, lc, cb, k + 1, e, pos, end);
        assert forall|c: int| pos <= c < end implies (lbit(lc, c - cb) <==> in_window(
            start,
            k,
            e,
            c,
        )) by {
            if in_window(start, k, e, c) {
                let t = choose|t: int| k <= t < e && lo(start, t) <= c && c <= hi(start, t);
                assert(t != k);
                assert(in_window(start, k + 1, e, c));
            }
            if in_window(start, k + 1, e, c) {
                let t = choose|t: int| k + 1 <= t < e && lo(start, t) <= c && c <= hi(start, t);
                assert(in_window(start, k, e, c));
            }
        }
    } else {
        let a = if lo(start, k) < pos {
            pos
        } else {
            lo(start, k)
        };
        let b = if hi(start, k) + 1 < end {
            hi(start, k) + 1
        } else {
            end
        };
        assert(lo(start, k) <= hi(start, k));
        assert(a <= b);
        lemma_bits_eq(lc, pos - cb, a - cb, false);
        lemma_bits_eq(lc, a - cb, b - cb, true);
        lemma_runs_ok(start, lc, cb, k + 1, e, b, end);
        assert forall|c: int| pos <= c < end implies (lbit(lc, c - cb) <==> in_window(
            start,
            k,
            e,
            c,
        )) by {
            if c < a {
                assert(!lbit(lc, c - cb));
                if in_window(start, k, e, c) {
                    let t = choose|t: int| k <= t < e && lo(start, t) <= c && c <= hi(start, t);
                    if t > k {
                        assert(hi(start, k) < lo(start, t));
                    }
                }
            } else if c < b {
                assert(lbit(lc, c - cb));
                assert(lo(start, k) <= c && c <= hi(start, k));
                assert(in_window(start, k, e, c));
            } else {
                if in_window(start, k, e, c) {
                    let t = choose|t: int| k <= t < e && lo(start, t) <= c && c <= hi(start, t);
                    assert(t != k);
                    assert(in_window(start, k + 1, e, c));
                }
                if in_window(start, k + 1, e, c) {
                    let t = choose|t: int|
                        k + 1 <= t < e && lo(start, t) <= c && c <= hi(start, t);
                    assert(in_window(start, k, e, c));
                }
            }
        }
    }
}

/// The arithmetic of a code point's position within its chunk.
proof fn lemma_chunk_arith(q: int, c: int)
    requires
        0 <= q,
        512 * q <= c < 512 * (q + 1),
    ensures
        c / 8 / 64 == q,
        c / 8 % 64 == (c - 512 * q) / 8,
        c % 8 == (c - 512 * q) % 8,
{
    let j = c - 512 * q;
    assert(c / 8 == 64 * q + j / 8) by (nonlinear_arith)
        requires
            c == 512 * q + j,
            0 <= j < 512,
    ;
    assert(c % 8 == j % 8) by (nonlinear_arith)
        requires
            c == 512 * q + j,
            0 <= j < 512,
    ;
}

/// Within chunk `q`, the bitmap is the leaf chunk `leaf_chunk(start, q)`.
proof fn lemma_trie_bit_chunk(start: bool, q: int, c: int)
    requires
        facts(start),
        0 <= q,
        512 * q <= c < 512 * (q + 1),
    ensures
        trie_bit(start, c) == lbit(leaf_chunk(start, q), c - 512 * q),
{
    lemma_chunk_arith(q, c);
    let id = chunk_at(start, q);
    assert(id_in_bounds(start, id));
    let off = base(start) + id as int * 64 / 2;
    assert(leaf_offset(start, c) == off + (c - 512 * q) / 8);
    assert(leaf_chunk(start, q)[(c - 512 * q) / 8] == leaf()[off + (c - 512 * q) / 8]);
}

/// The ranges that meet chunk `q` are `i..e`.
proof fn lemma_window(start: bool, q: int, i: int, e: int, c: int)
    requires
        sorted(start),
        inv(start, q, i),
        i <= e <= nranges(start),
        e < nranges(start) ==> lo(start, e) >= 512 * (q + 1),
        pos_of(q) <= c < 512 * (q + 1),
    ensures
        in_ranges(start, c) == in_window(start, i, e, c),
{
    if in_ranges(start, c) {
        let t = choose|t: int| 0 <= t < nranges(start) && lo(start, t) <= c && c <= hi(start, t);
        if t < i {
            assert(hi(start, t) < pos_of(q));
        } else if t >= e {
            if t > e {
                assert(hi(start, e) < lo(start, t));
                assert(lo(start, e) <= hi(start, e));
            }
        }
        assert(in_window(start, i, e, c));
    }
    if in_window(start, i, e, c) {
        let t = choose|t: int| i <= t < e && lo(start, t) <= c && c <= hi(start, t);
        assert(in_ranges(start, c));
    }
}

proof fn lemma_check_chunk(start: bool, q: int, i: int)
    requires
        facts(start),
        0 <= q,
        inv(start, q, i),
        check_chunk(start, q, i) >= 0,
    ensures
        inv(start, q + 1, check_chunk(start, q, i)),
        forall|c: int|
            pos_of(q) <= c < 512 * (q + 1) ==> (trie_bit(start, c) <==> in_ranges(start, c)),
{
    let pos = pos_of(q);
    let end = 512 * (q + 1);
    let e = scan(start, i, end);
    lemma_scan(start, i, end);
    let lc = leaf_chunk(start, q);
    assert(chunk_ok(start, q, i, e));
    assert forall|c: int| pos <= c < end implies (trie_bit(start, c) <==> in_ranges(start, c)) by {
        lemma_trie_bit_chunk(start, q, c);
        lemma_window(start, q, i, e, c);
        let j = c - 512 * q;
        if q > 0 && e == i && chunk_at(start, q) == zero_id(start) {
            assert(lc[j / 8] == 0);
            lemma_bit_of_const(lc[j / 8], (j % 8) as u32);
        } else if q > 0 && e == i + 1 && lo(start, i) <= pos && end - 1 <= hi(start, i)
            && chunk_at(start, q) == ones_id(start) {
            assert(lc[j / 8] == 0xFF);
            lemma_bit_of_const(lc[j / 8], (j % 8) as u32);
            assert(in_window(start, i, e, c));
        } else {
            lemma_runs_ok(start, lc, 512 * q, i, e, pos, end);
        }
    }
    let i2 = check_chunk(start, q, i);
    assert forall|t: int| 0 <= t < i2 implies #[trigger] hi(start, t) < pos_of(q + 1) by {
        if i <= t && t < e - 1 {
            assert(hi(start, t) < lo(start, e - 1));
        }
    }
}

proof fn lemma_check(start: bool, q_lo: int, q_hi: int, i: int)
    requires
        facts(start),
        0 <= q_lo < q_hi,
        inv(start, q_lo, i),
        check(start, q_lo, q_hi, i) >= 0,
    ensures
        inv(start, q_hi, check(start, q_lo, q_hi, i)),
        forall|c: int|
            pos_of(q_lo) <= c < 512 * q_hi ==> (trie_bit(start, c) <==> in_ranges(start, c)),
    decreases q_hi - q_lo,
{
    if q_hi - q_lo == 1 {
        lemma_check_chunk(start, q_lo, i);
    } else {
        let q_mid = q_lo + (q_hi - q_lo) / 2;
        let i_mid = check(start, q_lo, q_mid, i);
        lemma_check(start, q_lo, q_mid, i);
        lemma_check(start, q_mid, q_hi, i_mid);
    }
}

/// Above the trie, every lookup reads the all-zero leaf chunk, and no range reaches there.
proof fn lemma_tail(start: bool, c: int)
    requires
        facts(start),
        512 * trie_len(start) <= c,
    ensures
        !trie_bit(start, c),
        !in_ranges(start, c),
{
    let q = c / 512;
    lemma_chunk_arith(q, c);
    assert(chunk_at(start, q) == zero_id(start));
    lemma_trie_bit_chunk(start, q, c);
    let j = c - 512 * q;
    assert(leaf_chunk(start, q)[j / 8] == 0);
    lemma_bit_of_const(leaf_chunk(start, q)[j / 8], (j % 8) as u32);
    if in_ranges(start, c) {
        let t = choose|t: int| 0 <= t < nranges(start) && lo(start, t) <= c && c <= hi(start, t);
        if t < nranges(start) - 1 {
            assert(hi(start, t) < lo(start, nranges(start) - 1));
            assert(lo(start, nranges(start) - 1) <= hi(start, nranges(start) - 1));
        }
    }
}

proof fn lemma_in_window_dec(start: bool, k: int, e: int, c: int)
    ensures
        in_window_dec(start, k, e, c) == in_window(start, k, e, c),
    decreases e - k,
{
    if k < e {
        lemma_in_window_dec(start, k + 1, e, c);
        if in_window(start, k, e, c) {
            let t = choose|t: int| k <= t < e && lo(start, t) <= c && c <= hi(start, t);
            if t != k {
                assert(in_window(start, k + 1, e, c));
            }
        }
        if in_window(start, k + 1, e, c) {
            let t = choose|t: int| k + 1 <= t < e && lo(start, t) <= c && c <= hi(start, t);
            assert(in_window(start, k, e, c));
        }
        if lo(start, k) <= c && c <= hi(start, k) {
            assert(in_window(start, k, e, c));
        }
    }
}

proof fn lemma_ascii_check(start: bool, a: int, b: int)
    requires
        ascii_check(start, a, b),
    ensures
        forall|c: int|
            a <= c < b ==> #[trigger] ascii_bit(start, c as u128) == in_window_dec(
                start,
                0,
                first_range(start),
                c,
            ),
    decreases b - a,
{
    if b - a > 1 {
        let m = a + (b - a) / 2;
        lemma_ascii_check(start, a, m);
        lemma_ascii_check(start, m, b);
    }
}

// =============================================================================================
// The bitmap and the ASCII masks agree with the specification.
// =============================================================================================

/// The specification's tables, in terms of `in_ranges`.
proof fn lemma_in_table(start: bool, c: int)
    requires
        0 <= c <= u32::MAX,
    ensures
        in_table(ranges(start), c as u32) == in_ranges(start, c),
{
    if in_table(ranges(start), c as u32) {
        let t = choose|t: int|
            0 <= t < ranges(start).len() && (#[trigger] ranges(start)[t]).0 <= c as u32 && c as u32
                <= ranges(start)[t].1;
        assert(range_at(start, t) == ranges(start)[t]);
        assert(lo(start, t) <= c && c <= hi(start, t));
        assert(in_ranges(start, c));
    }
    if in_ranges(start, c) {
        let t = choose|t: int| 0 <= t < nranges(start) && lo(start, t) <= c && c <= hi(start, t);
        assert(range_at(start, t) == ranges(start)[t]);
        assert(in_table(ranges(start), c as u32));
    }
}

proof fn lemma_ascii(start: bool, c: int)
    requires
        0 <= c < 128,
    ensures
        ascii_bit(start, c as u128) == in_table(ranges(start), c as u32),
{
    lemma_facts(start);
    lemma_ascii_check(start, 0, 128);
    lemma_in_window_dec(start, 0, first_range(start), c);
    lemma_in_table(start, c);
    let k0 = first_range(start);
    if in_ranges(start, c) {
        let t = choose|t: int| 0 <= t < nranges(start) && lo(start, t) <= c && c <= hi(start, t);
        if t > k0 {
            assert(hi(start, k0) < lo(start, t));
            assert(lo(start, k0) <= hi(start, k0));
        }
        assert(in_window(start, 0, k0, c));
    }
    if in_window(start, 0, k0, c) {
        let t = choose|t: int| 0 <= t < k0 && lo(start, t) <= c && c <= hi(start, t);
        assert(in_ranges(start, c));
    }
}

/// The checker's initial cursor: the ranges before `first_range` end below 128.
proof fn lemma_inv_first(start: bool)
    requires
        facts(start),
    ensures
        inv(start, 0, first_range(start)),
{
    let k0 = first_range(start);
    assert forall|t: int| 0 <= t < k0 implies #[trigger] hi(start, t) < pos_of(0) by {
        if t < k0 - 1 {
            assert(hi(start, t) < lo(start, k0 - 1));
            assert(lo(start, k0 - 1) <= hi(start, k0 - 1));
        }
    }
}

proof fn lemma_lookup(start: bool, c: int)
    requires
        128 <= c < 0x110000,
    ensures
        0 <= leaf_offset(start, c) < 8064,
        trie_bit(start, c) == in_table(ranges(start), c as u32),
{
    lemma_facts(start);
    let q = c / 512;
    lemma_chunk_arith(q, c);
    assert(id_in_bounds(start, chunk_at(start, q)));
    if c < 512 * trie_len(start) {
        lemma_inv_first(start);
        lemma_check(start, 0, trie_len(start), first_range(start));
    } else {
        lemma_tail(start, c);
    }
    lemma_in_table(start, c);
}

// =============================================================================================
// The specification agrees with the ranges. `spec_is_xid_start` and `spec_is_xid_continue` (in
// `lib.rs`) are decision trees over the code point. For a symbolic `ch`, the interpreter unfolds
// `in_window_dec` over all the ranges into a disjunction of interval tests (`by (compute)`, which
// unlike `by (compute_only)` hands what it cannot evaluate to the solver), and the solver proves
// that disjunction equivalent to the decision tree.
// =============================================================================================

proof fn lemma_spec_start(ch: char)
    ensures
        crate::spec_is_xid_start(ch) == crate::spec::is_xid_start(ch),
{
    let c = (ch as u32) as int;
    lemma_in_table(true, c);
    lemma_in_window_dec(true, 0, nranges(true), c);
    reveal(xid_start_table);
    assert(crate::spec_is_xid_start(ch) == in_window_dec(true, 0, nranges(true), c)) by (compute);
}

proof fn lemma_spec_continue(ch: char)
    ensures
        crate::spec_is_xid_continue(ch) == crate::spec::is_xid_continue(ch),
{
    let c = (ch as u32) as int;
    lemma_in_table(false, c);
    lemma_in_window_dec(false, 0, nranges(false), c);
    reveal(xid_continue_table);
    assert(crate::spec_is_xid_continue(ch) == in_window_dec(false, 0, nranges(false), c))
        by (compute);
}

// =============================================================================================
// The lemmas that `is_xid_start` and `is_xid_continue` use.
// =============================================================================================

pub(crate) proof fn lemma_ascii_start(ch: char)
    requires
        ch as u32 <= 0x7f,
    ensures
        (ASCII_START & (1u128 << (ch as u128)) != 0) == crate::spec_is_xid_start(ch),
{
    lemma_ascii(true, ch as int);
    lemma_spec_start(ch);
}

pub(crate) proof fn lemma_ascii_continue(ch: char)
    requires
        ch as u32 <= 0x7f,
    ensures
        (ASCII_CONTINUE & (1u128 << (ch as u128)) != 0) == crate::spec_is_xid_continue(ch),
{
    lemma_ascii(false, ch as int);
    lemma_spec_continue(ch);
}

pub(crate) proof fn lemma_lookup_start(ch: char)
    requires
        0x7f < ch as u32,
    ensures
        0 <= leaf_offset(true, ch as int) < 8064,
        trie_bit(true, ch as int) == crate::spec_is_xid_start(ch),
{
    lemma_lookup(true, ch as int);
    lemma_spec_start(ch);
}

pub(crate) proof fn lemma_lookup_continue(ch: char)
    requires
        0x7f < ch as u32,
    ensures
        0 <= leaf_offset(false, ch as int) < 8064,
        trie_bit(false, ch as int) == crate::spec_is_xid_continue(ch),
{
    lemma_lookup(false, ch as int);
    lemma_spec_continue(ch);
}

} // verus!
