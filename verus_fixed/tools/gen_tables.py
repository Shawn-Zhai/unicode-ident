"""Generate verus_fixed/src/tables.rs from upstream's src/tables.rs.

Each static table's data is moved verbatim into a `macro_rules!`, so that the exec static and its
ghost copy (an opaque spec fn) expand to the same array literal, and the static gets an `ensures`
equating the two. Everything else is copied unchanged.

Usage, from the repository root:
    python3 verus_fixed/tools/gen_tables.py src/tables.rs verus_fixed/src/tables.rs

After regenerating the tables (e.g. for a new Unicode version), re-run Verus: the table-specific
constants in verus_fixed/src/proofs.rs (`trie_len`, `ones_id`, `first_range`, the sizes in `chunk_at`
and `id_in_bounds`) may need updating, and the proof fails until they agree with the tables."""
import re, sys

src = open(sys.argv[1]).read()
out_path = sys.argv[2]

header, rest = src.split('#[repr(C, align(8))]', 1)
rest = '#[repr(C, align(8))]' + rest

statics = list(re.finditer(
    r'pub\(crate\) static (\w+): (Align\d+)<\[u8; (\d+)\]> = Align\d+\(\[\n(.*?)\n\]\);\n', rest, re.S))
assert [m.group(1) for m in statics] == ['TRIE_START', 'TRIE_CONTINUE', 'LEAF'], [m.group(1) for m in statics]

prefix = rest[:statics[0].start()]
between = [rest[statics[i].end():statics[i + 1].start()] for i in range(len(statics) - 1)]
suffix = rest[statics[-1].end():]
assert all(b == '\n' for b in between) and suffix == '', (between, suffix)

macros, items = [], []
for m in statics:
    name, align, n, body = m.group(1), m.group(2), m.group(3), m.group(4)
    mac = name.lower() + '_data'
    spec = 'spec_' + name.lower()
    macros.append(f'''macro_rules! {mac} {{
    () => {{
        [
{body}
        ]
    }};
}}
''')
    items.append(f'''pub(crate) exec static {name}: {align}<[u8; {n}]>
    ensures
        {name}.0 == {spec}(),
{{
    proof {{
        reveal({spec});
    }}
    {align}({mac}!())
}}

/// Ghost copy of the contents of [`{name}`], for specifications and proofs.
/// Opaque, so that the solver does not unfold its {n} elements unless asked to;
/// memoized, so that the proofs' interpreter evaluates it only once.
#[verifier::opaque]
#[verifier::memoize]
pub(crate) open spec fn {spec}() -> [u8; {n}] {{
    {mac}!()
}}
''')

header = header.rstrip('\n') + '''
//
// Verified copy (Verus): the code is unchanged except that each static table's
// data is written once, in a `macro_rules!`, and expanded both in the static
// and in a ghost copy (`spec_*`), which the static's `ensures` equates it with.

use vstd::prelude::*;

'''

out = header + '\n'.join(macros) + '\nverus! {\n\n' + prefix + '\n'.join(items) + '\n} // verus!\n'
open(out_path, 'w').write(out)
