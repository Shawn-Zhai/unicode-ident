"""Generate verus/src/spec.rs, the functional specification, from tests/tables/tables.rs.

The XID_Start and XID_Continue range tables that ucd-generate wrote to tests/tables/tables.rs are
copied verbatim into opaque spec fns.

Usage, from the repository root:
    python3 verus/tools/gen_spec.py tests/tables/tables.rs verus/src/spec.rs"""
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

out = f'''//! Functional specification of `is_xid_start` and `is_xid_continue`.
//!
//! A character has the XID_Start (XID_Continue) property iff its code point is
//! in one of the ranges of [`xid_start_table`] ([`xid_continue_table`]). The
//! tables are the output of `ucd-generate` for Unicode 18.0.0, the same data
//! that `tests/compare.rs` checks this crate against at run time, copied
//! verbatim from `tests/tables/tables.rs`, whose header reads:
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

/// Whether `ch` has the Unicode property XID_Start.
pub open spec fn is_xid_start(ch: char) -> bool {{
    in_table(xid_start_table()@, ch as u32)
}}

/// Whether `ch` has the Unicode property XID_Continue.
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
