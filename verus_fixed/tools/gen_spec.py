"""Generate verus_fixed/src/spec.rs, the proof's reference ranges, from tests/tables/tables.rs.

The XID_Start and XID_Continue range tables that ucd-generate wrote to tests/tables/tables.rs are
copied verbatim into opaque spec fns. (The specification of the crate is `spec_is_xid_start` and
`spec_is_xid_continue` in src/lib.rs; the proof shows that these ranges agree with it.)

Usage, from the repository root:
    python3 verus_fixed/tools/gen_spec.py tests/tables/tables.rs verus_fixed/src/spec.rs"""
import re, sys

rt = open(sys.argv[1]).read()
out_path = sys.argv[2]
hdr = re.search(r'\A(// DO NOT EDIT.*?)\n\n', rt, re.S).group(1)
assert 'Unicode version: 18.0.0.' in hdr

def table(name):
    body = re.search(r'pub const ' + name + r": &'static \[\(u32, u32\)\] = &\[\n(.*?)\n\];", rt, re.S).group(1)
    n = len(re.findall(r'\(\d+, \d+\)', body))
    return body, n

start_body, n_start = table('XID_START')
cont_body, n_cont = table('XID_CONTINUE')

out = f'''//! Reference ranges for the proof of `is_xid_start` and `is_xid_continue`.
//!
//! The specification of the two functions is `spec_is_xid_start` and
//! `spec_is_xid_continue` in `lib.rs`, decision trees over the code point. The
//! proof (`proofs.rs`) checks the lookup tables against the ranges defined
//! here, and proves that the ranges agree with the decision trees
//! (`lemma_spec_start`, `lemma_spec_continue`). So these ranges are not part of
//! what the proof trusts: if they were wrong, the proof would fail.
//!
//! In the ranges, a character has the XID_Start (XID_Continue) property iff its
//! code point is in one of the ranges of [`xid_start_table`]
//! ([`xid_continue_table`]). The tables are the output of `ucd-generate` for
//! Unicode 18.0.0, the same data that `tests/compare.rs` checks this crate
//! against at run time, copied verbatim from `tests/tables/tables.rs`, whose
//! header reads:
//!
{chr(10).join('//! ' + l[3:] if l.startswith('// ') else '//!' for l in hdr.split(chr(10)))}
//!
//! This module is ghost code: it is erased in a normal build.

use vstd::prelude::*;

verus! {{

/// Whether code point `c` lies in one of the inclusive ranges of `table`.
pub open spec fn in_table(table: Seq<(u32, u32)>, c: u32) -> bool {{
    exists|i: int| 0 <= i < table.len() && (#[trigger] table[i]).0 <= c && c <= table[i].1
}}

/// Whether `ch` has the Unicode property XID_Start, according to the ranges.
pub open spec fn is_xid_start(ch: char) -> bool {{
    in_table(xid_start_table()@, ch as u32)
}}

/// Whether `ch` has the Unicode property XID_Continue, according to the ranges.
pub open spec fn is_xid_continue(ch: char) -> bool {{
    in_table(xid_continue_table()@, ch as u32)
}}

/// The code points with the XID_Start property (`XID_START` in
/// `tests/tables/tables.rs`), as sorted, disjoint, inclusive ranges.
#[verifier::opaque]
#[verifier::memoize]
pub open spec fn xid_start_table() -> [(u32, u32); {n_start}] {{
    [
{start_body}
    ]
}}

/// The code points with the XID_Continue property (`XID_CONTINUE` in
/// `tests/tables/tables.rs`), as sorted, disjoint, inclusive ranges.
#[verifier::opaque]
#[verifier::memoize]
pub open spec fn xid_continue_table() -> [(u32, u32); {n_cont}] {{
    [
{cont_body}
    ]
}}

}} // verus!
'''
open(out_path, 'w').write(out)
