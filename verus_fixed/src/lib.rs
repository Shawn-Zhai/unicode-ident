//! [![github]](https://github.com/dtolnay/unicode-ident)&ensp;[![crates-io]](https://crates.io/crates/unicode-ident)&ensp;[![docs-rs]](https://docs.rs/unicode-ident)
//!
//! [github]: https://img.shields.io/badge/github-8da0cb?style=for-the-badge&labelColor=555555&logo=github
//! [crates-io]: https://img.shields.io/badge/crates.io-fc8d62?style=for-the-badge&labelColor=555555&logo=rust
//! [docs-rs]: https://img.shields.io/badge/docs.rs-66c2a5?style=for-the-badge&labelColor=555555&logo=docs.rs
//!
//! <br>
//!
//! Implementation of [Unicode Standard Annex #31][tr31] for determining which
//! `char` values are valid in programming language identifiers.
//!
//! [tr31]: https://www.unicode.org/reports/tr31/
//!
//! This crate is a better optimized implementation of the older `unicode-xid`
//! crate. This crate uses less static storage, and is able to classify both
//! ASCII and non-ASCII codepoints with better performance, 6&times; faster than
//! `unicode-xid`.
//!
//! <br>
//!
//! ## Comparison of performance
//!
//! The following table shows a comparison between five Unicode identifier
//! implementations.
//!
//! - `unicode-ident` is this crate;
//! - [`unicode-xid`] is a widely used crate run by the "unicode-rs" org;
//! - `ucd-trie` and `fst` are two data structures supported by the
//!   [`ucd-generate`] tool;
//! - [`roaring`] is a Rust implementation of Roaring bitmap.
//!
//! The *static storage* column shows the total size of `static` tables that the
//! crate bakes into your binary, measured in 1000s of bytes.
//!
//! The remaining columns show the **cost per call** to evaluate whether a
//! single `char` has the XID\_Start or XID\_Continue Unicode property,
//! comparing across different ratios of ASCII to non-ASCII codepoints in the
//! input data.
//!
//! [`unicode-xid`]: https://github.com/unicode-rs/unicode-xid
//! [`ucd-generate`]: https://github.com/BurntSushi/ucd-generate
//! [`roaring`]: https://github.com/RoaringBitmap/roaring-rs
//!
//! | | static storage | 0% nonascii | 1% | 10% | 100% nonascii |
//! |---|---|---|---|---|---|
//! | **`unicode-ident`** | 10.4 K | 0.36 ns | 0.37 ns | 0.37 ns | 0.43 ns |
//! | **`unicode-xid`** | 12.2 K | 1.63 ns | 1.70 ns | 1.82 ns | 4.56 ns |
//! | **`ucd-trie`** | 10.8 K | 1.01 ns | 0.73 ns | 0.97 ns | 1.09 ns |
//! | **`fst`** | 149 K | 22.0 ns | 21.9 ns | 20.9 ns | 10.5 ns |
//! | **`roaring`** | 66.1 K | 1.91 ns | 1.90 ns | 1.94 ns | 2.67 ns |
//!
//! Source code for the benchmark is provided in the *bench* directory of this
//! repo and may be repeated by running `cargo criterion`.
//!
//! <br>
//!
//! ## Comparison of data structures
//!
//! #### unicode-xid
//!
//! They use a sorted array of character ranges, and do a binary search to look
//! up whether a given character lands inside one of those ranges.
//!
//! ```rust
//! # const _: &str = stringify! {
//! static XID_Continue_table: [(char, char); 763] = [
//!     ('\u{30}', '\u{39}'),  // 0-9
//!     ('\u{41}', '\u{5a}'),  // A-Z
//! # "
//!     …
//! # "
//!     ('\u{e0100}', '\u{e01ef}'),
//! ];
//! # };
//! ```
//!
//! The static storage used by this data structure scales with the number of
//! contiguous ranges of identifier codepoints in Unicode. Every table entry
//! consumes 8 bytes, because it consists of a pair of 32-bit `char` values.
//!
//! In some ranges of the Unicode codepoint space, this is quite a sparse
//! representation &ndash; there are some ranges where tens of thousands of
//! adjacent codepoints are all valid identifier characters. In other places,
//! the representation is quite inefficient. A characater like `µ` (U+00B5)
//! which is surrounded by non-identifier codepoints consumes 64 bits in the
//! table, while it would be just 1 bit in a dense bitmap.
//!
//! On a system with 64-byte cache lines, binary searching the table touches 7
//! cache lines on average. Each cache line fits only 8 table entries.
//! Additionally, the branching performed during the binary search is probably
//! mostly unpredictable to the branch predictor.
//!
//! Overall, the crate ends up being about 6&times; slower on non-ASCII input
//! compared to the fastest crate.
//!
//! A potential improvement would be to pack the table entries more compactly.
//! Rust's `char` type is a 21-bit integer padded to 32 bits, which means every
//! table entry is holding 22 bits of wasted space, adding up to 3.9 K. They
//! could instead fit every table entry into 6 bytes, leaving out some of the
//! padding, for a 25% improvement in space used. With some cleverness it may be
//! possible to fit in 5 bytes or even 4 bytes by storing a low char and an
//! extent, instead of low char and high char. I don't expect that performance
//! would improve much but this could be the most efficient for space across all
//! the libraries, needing only about 7 K to store.
//!
//! #### ucd-trie
//!
//! Their data structure is a compressed trie set specifically tailored for
//! Unicode codepoints. The design is credited to Raph Levien in
//! [rust-lang/rust#33098].
//!
//! [rust-lang/rust#33098]: https://github.com/rust-lang/rust/pull/33098
//!
//! ```rust
//! pub struct TrieSet {
//!     tree1_level1: &'static [u64; 32],
//!     tree2_level1: &'static [u8; 992],
//!     tree2_level2: &'static [u64],
//!     tree3_level1: &'static [u8; 256],
//!     tree3_level2: &'static [u8],
//!     tree3_level3: &'static [u64],
//! }
//! ```
//!
//! It represents codepoint sets using a trie to achieve prefix compression. The
//! final states of the trie are embedded in leaves or "chunks", where each
//! chunk is a 64-bit integer. Each bit position of the integer corresponds to
//! whether a particular codepoint is in the set or not. These chunks are not
//! just a compact representation of the final states of the trie, but are also
//! a form of suffix compression. In particular, if multiple ranges of 64
//! contiguous codepoints have the same Unicode properties, then they all map to
//! the same chunk in the final level of the trie.
//!
//! Being tailored for Unicode codepoints, this trie is partitioned into three
//! disjoint sets: tree1, tree2, tree3. The first set corresponds to codepoints
//! \[0, 0x800), the second \[0x800, 0x10000) and the third \[0x10000,
//! 0x110000). These partitions conveniently correspond to the space of 1 or 2
//! byte UTF-8 encoded codepoints, 3 byte UTF-8 encoded codepoints and 4 byte
//! UTF-8 encoded codepoints, respectively.
//!
//! Lookups in this data structure are significantly more efficient than binary
//! search. A lookup touches either 1, 2, or 3 cache lines based on which of the
//! trie partitions is being accessed.
//!
//! One possible performance improvement would be for this crate to expose a way
//! to query based on a UTF-8 encoded string, returning the Unicode property
//! corresponding to the first character in the string. Without such an API, the
//! caller is required to tokenize their UTF-8 encoded input data into `char`,
//! hand the `char` into `ucd-trie`, only for `ucd-trie` to undo that work by
//! converting back into the variable-length representation for trie traversal.
//!
//! #### fst
//!
//! Uses a [finite state transducer][fst]. This representation is built into
//! [ucd-generate] but I am not aware of any advantage over the `ucd-trie`
//! representation. In particular `ucd-trie` is optimized for storing Unicode
//! properties while `fst` is not.
//!
//! [fst]: https://github.com/BurntSushi/fst
//! [ucd-generate]: https://github.com/BurntSushi/ucd-generate
//!
//! As far as I can tell, the main thing that causes `fst` to have large size
//! and slow lookups for this use case relative to `ucd-trie` is that it does
//! not specialize for the fact that only 21 of the 32 bits in a `char` are
//! meaningful. There are some dense arrays in the structure with large ranges
//! that could never possibly be used.
//!
//! #### roaring
//!
//! This crate is a pure-Rust implementation of [Roaring Bitmap], a data
//! structure designed for storing sets of 32-bit unsigned integers.
//!
//! [Roaring Bitmap]: https://roaringbitmap.org/about/
//!
//! Roaring bitmaps are compressed bitmaps which tend to outperform conventional
//! compressed bitmaps such as WAH, EWAH or Concise. In some instances, they can
//! be hundreds of times faster and they often offer significantly better
//! compression.
//!
//! In this use case the performance was reasonably competitive but still
//! substantially slower than the Unicode-optimized crates. Meanwhile the
//! compression was significantly worse, requiring 6&times; as much storage for
//! the data structure.
//!
//! I also benchmarked the [`croaring`] crate which is an FFI wrapper around the
//! C reference implementation of Roaring Bitmap. This crate was consistently
//! about 15% slower than pure-Rust `roaring`, which could just be FFI overhead.
//! I did not investigate further.
//!
//! [`croaring`]: https://crates.io/crates/croaring
//!
//! #### unicode-ident
//!
//! This crate is most similar to the `ucd-trie` library, in that it's based on
//! bitmaps stored in the leafs of a trie representation, achieving both prefix
//! compression and suffix compression.
//!
//! The key differences are:
//!
//! - Uses a single 2-level trie, rather than 3 disjoint partitions of different
//!   depth each.
//! - Uses significantly larger chunks: 512 bits rather than 64 bits.
//! - Compresses the XID\_Start and XID\_Continue properties together
//!   simultaneously, rather than duplicating identical trie leaf chunks across
//!   the two.
//!
//! The following diagram show the XID\_Start and XID\_Continue Unicode boolean
//! properties in uncompressed form, in row-major order:
//!
//! <table>
//! <tr><th>XID_Start</th><th>XID_Continue</th></tr>
//! <tr>
//! <td><img alt="XID_Start bitmap" width="256" src="https://user-images.githubusercontent.com/1940490/168647353-c6eeb922-afec-49b2-9ef5-c03e9d1e0760.png"></td>
//! <td><img alt="XID_Continue bitmap" width="256" src="https://user-images.githubusercontent.com/1940490/168647367-f447cca7-2362-4d7d-8cd7-d21c011d329b.png"></td>
//! </tr>
//! </table>
//!
//! Uncompressed, these would take 140 K to store, which is beyond what would be
//! reasonable. However, as you can see there is a large degree of similarity
//! between the two bitmaps and across the rows, which lends well to
//! compression.
//!
//! This crate stores one 512-bit "row" of the above bitmaps in the leaf level
//! of a trie, and a single additional level to index into the leafs. There are
//! 137 unique 512-bit chunks across the two bitmaps.
//!
//! The chunk size of 512 bits is selected as the size that minimizes the total
//! size of the data structure. A smaller chunk, like 256 or 128 bits, would
//! achieve better deduplication but require a larger index. A larger chunk
//! would increase redundancy in the leaf bitmaps. 512 bit chunks are the
//! optimum for total size of the index plus leaf bitmaps.
//!
//! The chunk data is compressed using the Kuhn–Munkres algorithm for bipartite
//! matching to eliminate redundancies between the second half of any chunk and
//! the first half of any other chunk. This achieves an additional 8%
//! compression of the leaf level, leaving 126 chunks that can be indexed at the
//! half-chunk level. Note that this is not the same as using chunks which are
//! half the size, because it does not necessitate raising the size of the
//! trie's first level.
//!
//! Since an 8-bit half-chunk index can address only up to 128.5 chunks, in
//! order to keep this from capping how many chunks the leaf level is able to
//! hold, chunks are partitioned based on whether they are reachable from only
//! XID\_Start's index, both, or only XID\_Continue's index, and are arranged in
//! the trie's leaf level in this order. The two lookups perform indexing into
//! the leaf level relative to two different base addresses.
//!
//! In contrast to binary search or the `ucd-trie` crate, performing lookups in
//! this data structure is straight-line code with no need for branching.

#![no_std]
#![doc(html_root_url = "https://docs.rs/unicode-ident/1.0.27")]
#![allow(
    clippy::doc_markdown,
    clippy::must_use_candidate,
    clippy::unreadable_literal
)]

#[rustfmt::skip]
mod tables;

// Verification (ghost code, erased in a normal build): the reference ranges that
// the proof checks the tables against, the proof, and the trusted base. The
// specification itself is `spec_is_xid_start` and `spec_is_xid_continue` below.
mod proofs;
mod spec;
mod trusted;

pub use crate::tables::UNICODE_VERSION;
use crate::tables::{
    ASCII_CONTINUE, ASCII_START, CHUNK, LEAF, LEAF_CONTINUE, LEAF_START, TRIE_CONTINUE, TRIE_START,
    ZERO_CONTINUE, ZERO_START,
};

use vstd::prelude::*;

verus! {

/// Membership in Unicode 18.0 XID_Start, independent of trie compression.
pub open spec fn spec_is_xid_start(ch: char) -> bool {
    let cp = (ch as u32) as int;
    if cp < 0xD7B0 {
        if cp < 0x1250 {
            if cp < 0xAD0 {
                if cp < 0x7FA {
                    if cp < 0x3F7 {
                        if cp < 0x2EC {
                            if cp < 0xC0 {
                                (0x41 <= cp && cp <= 0x5A)
                                    || (0x61 <= cp && cp <= 0x7A)
                                    || cp == 0xAA
                                    || cp == 0xB5
                                    || cp == 0xBA
                            } else {
                                (0xC0 <= cp && cp <= 0xD6)
                                    || (0xD8 <= cp && cp <= 0xF6)
                                    || (0xF8 <= cp && cp <= 0x2C1)
                                    || (0x2C6 <= cp && cp <= 0x2D1)
                                    || (0x2E0 <= cp && cp <= 0x2E4)
                            }
                        } else {
                            if cp < 0x37F {
                                cp == 0x2EC
                                    || cp == 0x2EE
                                    || (0x370 <= cp && cp <= 0x374)
                                    || (0x376 <= cp && cp <= 0x377)
                                    || (0x37B <= cp && cp <= 0x37D)
                            } else {
                                cp == 0x37F
                                    || cp == 0x386
                                    || (0x388 <= cp && cp <= 0x38A)
                                    || cp == 0x38C
                                    || (0x38E <= cp && cp <= 0x3A1)
                                    || (0x3A3 <= cp && cp <= 0x3F5)
                            }
                        }
                    } else {
                        if cp < 0x6D5 {
                            if cp < 0x58B {
                                (0x3F7 <= cp && cp <= 0x481)
                                    || (0x48A <= cp && cp <= 0x52F)
                                    || (0x531 <= cp && cp <= 0x556)
                                    || (0x558 <= cp && cp <= 0x559)
                                    || (0x560 <= cp && cp <= 0x588)
                            } else {
                                (0x58B <= cp && cp <= 0x58C)
                                    || (0x5D0 <= cp && cp <= 0x5EA)
                                    || (0x5EF <= cp && cp <= 0x5F2)
                                    || (0x620 <= cp && cp <= 0x64A)
                                    || (0x66E <= cp && cp <= 0x66F)
                                    || (0x671 <= cp && cp <= 0x6D3)
                            }
                        } else {
                            if cp < 0x710 {
                                cp == 0x6D5
                                    || (0x6E5 <= cp && cp <= 0x6E6)
                                    || (0x6EE <= cp && cp <= 0x6EF)
                                    || (0x6FA <= cp && cp <= 0x6FC)
                                    || cp == 0x6FF
                            } else {
                                cp == 0x710
                                    || (0x712 <= cp && cp <= 0x72F)
                                    || (0x74D <= cp && cp <= 0x7A5)
                                    || cp == 0x7B1
                                    || (0x7CA <= cp && cp <= 0x7EA)
                                    || (0x7F4 <= cp && cp <= 0x7F5)
                            }
                        }
                    }
                } else {
                    if cp < 0x9CE {
                        if cp < 0x93D {
                            if cp < 0x840 {
                                cp == 0x7FA
                                    || (0x800 <= cp && cp <= 0x815)
                                    || cp == 0x81A
                                    || cp == 0x824
                                    || cp == 0x828
                            } else {
                                (0x840 <= cp && cp <= 0x858)
                                    || (0x860 <= cp && cp <= 0x86A)
                                    || (0x870 <= cp && cp <= 0x887)
                                    || (0x889 <= cp && cp <= 0x88F)
                                    || (0x8A0 <= cp && cp <= 0x8C9)
                                    || (0x904 <= cp && cp <= 0x939)
                            }
                        } else {
                            if cp < 0x98F {
                                cp == 0x93D
                                    || cp == 0x950
                                    || (0x958 <= cp && cp <= 0x961)
                                    || (0x971 <= cp && cp <= 0x980)
                                    || (0x985 <= cp && cp <= 0x98C)
                            } else {
                                (0x98F <= cp && cp <= 0x990)
                                    || (0x993 <= cp && cp <= 0x9A8)
                                    || (0x9AA <= cp && cp <= 0x9B0)
                                    || cp == 0x9B2
                                    || (0x9B6 <= cp && cp <= 0x9B9)
                                    || cp == 0x9BD
                            }
                        }
                    } else {
                        if cp < 0xA38 {
                            if cp < 0xA05 {
                                cp == 0x9CE
                                    || (0x9DC <= cp && cp <= 0x9DD)
                                    || (0x9DF <= cp && cp <= 0x9E1)
                                    || (0x9F0 <= cp && cp <= 0x9F1)
                                    || cp == 0x9FC
                            } else {
                                (0xA05 <= cp && cp <= 0xA0A)
                                    || (0xA0F <= cp && cp <= 0xA10)
                                    || (0xA13 <= cp && cp <= 0xA28)
                                    || (0xA2A <= cp && cp <= 0xA30)
                                    || (0xA32 <= cp && cp <= 0xA33)
                                    || (0xA35 <= cp && cp <= 0xA36)
                            }
                        } else {
                            if cp < 0xA8F {
                                (0xA38 <= cp && cp <= 0xA39)
                                    || (0xA59 <= cp && cp <= 0xA5C)
                                    || cp == 0xA5E
                                    || (0xA72 <= cp && cp <= 0xA74)
                                    || (0xA85 <= cp && cp <= 0xA8D)
                            } else {
                                (0xA8F <= cp && cp <= 0xA91)
                                    || (0xA93 <= cp && cp <= 0xAA8)
                                    || (0xAAA <= cp && cp <= 0xAB0)
                                    || (0xAB2 <= cp && cp <= 0xAB3)
                                    || (0xAB5 <= cp && cp <= 0xAB9)
                                    || cp == 0xABD
                            }
                        }
                    }
                }
            } else {
                if cp < 0xD12 {
                    if cp < 0xBAE {
                        if cp < 0xB5F {
                            if cp < 0xB13 {
                                cp == 0xAD0
                                    || (0xAE0 <= cp && cp <= 0xAE1)
                                    || cp == 0xAF9
                                    || (0xB05 <= cp && cp <= 0xB0C)
                                    || (0xB0F <= cp && cp <= 0xB10)
                            } else {
                                (0xB13 <= cp && cp <= 0xB28)
                                    || (0xB2A <= cp && cp <= 0xB30)
                                    || (0xB32 <= cp && cp <= 0xB33)
                                    || (0xB35 <= cp && cp <= 0xB39)
                                    || cp == 0xB3D
                                    || (0xB5C <= cp && cp <= 0xB5D)
                            }
                        } else {
                            if cp < 0xB92 {
                                (0xB5F <= cp && cp <= 0xB61)
                                    || cp == 0xB71
                                    || cp == 0xB83
                                    || (0xB85 <= cp && cp <= 0xB8A)
                                    || (0xB8E <= cp && cp <= 0xB90)
                            } else {
                                (0xB92 <= cp && cp <= 0xB95)
                                    || (0xB99 <= cp && cp <= 0xB9A)
                                    || cp == 0xB9C
                                    || (0xB9E <= cp && cp <= 0xB9F)
                                    || (0xBA3 <= cp && cp <= 0xBA4)
                                    || (0xBA8 <= cp && cp <= 0xBAA)
                            }
                        }
                    } else {
                        if cp < 0xC85 {
                            if cp < 0xC2A {
                                (0xBAE <= cp && cp <= 0xBB9)
                                    || cp == 0xBD0
                                    || (0xC05 <= cp && cp <= 0xC0C)
                                    || (0xC0E <= cp && cp <= 0xC10)
                                    || (0xC12 <= cp && cp <= 0xC28)
                            } else {
                                (0xC2A <= cp && cp <= 0xC39)
                                    || cp == 0xC3D
                                    || (0xC58 <= cp && cp <= 0xC5A)
                                    || (0xC5C <= cp && cp <= 0xC5D)
                                    || (0xC60 <= cp && cp <= 0xC61)
                                    || cp == 0xC80
                            }
                        } else {
                            if cp < 0xCBD {
                                (0xC85 <= cp && cp <= 0xC8C)
                                    || (0xC8E <= cp && cp <= 0xC90)
                                    || (0xC92 <= cp && cp <= 0xCA8)
                                    || (0xCAA <= cp && cp <= 0xCB3)
                                    || (0xCB5 <= cp && cp <= 0xCB9)
                            } else {
                                cp == 0xCBD
                                    || (0xCDC <= cp && cp <= 0xCDE)
                                    || (0xCE0 <= cp && cp <= 0xCE1)
                                    || (0xCF1 <= cp && cp <= 0xCF2)
                                    || (0xD04 <= cp && cp <= 0xD0C)
                                    || (0xD0E <= cp && cp <= 0xD10)
                            }
                        }
                    }
                } else {
                    if cp < 0xEC0 {
                        if cp < 0xE01 {
                            if cp < 0xD7A {
                                (0xD12 <= cp && cp <= 0xD3A)
                                    || cp == 0xD3D
                                    || cp == 0xD4E
                                    || (0xD54 <= cp && cp <= 0xD56)
                                    || (0xD5F <= cp && cp <= 0xD61)
                            } else {
                                (0xD7A <= cp && cp <= 0xD7F)
                                    || (0xD85 <= cp && cp <= 0xD96)
                                    || (0xD9A <= cp && cp <= 0xDB1)
                                    || (0xDB3 <= cp && cp <= 0xDBB)
                                    || cp == 0xDBD
                                    || (0xDC0 <= cp && cp <= 0xDC6)
                            }
                        } else {
                            if cp < 0xE86 {
                                (0xE01 <= cp && cp <= 0xE30)
                                    || cp == 0xE32
                                    || (0xE40 <= cp && cp <= 0xE46)
                                    || (0xE81 <= cp && cp <= 0xE82)
                                    || cp == 0xE84
                            } else {
                                (0xE86 <= cp && cp <= 0xE8A)
                                    || (0xE8C <= cp && cp <= 0xEA3)
                                    || cp == 0xEA5
                                    || (0xEA7 <= cp && cp <= 0xEB0)
                                    || cp == 0xEB2
                                    || cp == 0xEBD
                            }
                        }
                    } else {
                        if cp < 0x1061 {
                            if cp < 0xF49 {
                                (0xEC0 <= cp && cp <= 0xEC4)
                                    || cp == 0xEC6
                                    || (0xEDC <= cp && cp <= 0xEDF)
                                    || cp == 0xF00
                                    || (0xF40 <= cp && cp <= 0xF47)
                            } else {
                                (0xF49 <= cp && cp <= 0xF6C)
                                    || (0xF88 <= cp && cp <= 0xF8C)
                                    || (0x1000 <= cp && cp <= 0x102A)
                                    || cp == 0x103F
                                    || (0x1050 <= cp && cp <= 0x1055)
                                    || (0x105A <= cp && cp <= 0x105D)
                            }
                        } else {
                            if cp < 0x10A0 {
                                cp == 0x1061
                                    || (0x1065 <= cp && cp <= 0x1066)
                                    || (0x106E <= cp && cp <= 0x1070)
                                    || (0x1075 <= cp && cp <= 0x1081)
                                    || cp == 0x108E
                            } else {
                                (0x10A0 <= cp && cp <= 0x10C5)
                                    || cp == 0x10C7
                                    || cp == 0x10CD
                                    || (0x10D0 <= cp && cp <= 0x10FA)
                                    || (0x10FC <= cp && cp <= 0x1248)
                                    || (0x124A <= cp && cp <= 0x124D)
                            }
                        }
                    }
                }
            }
        } else {
            if cp < 0x212A {
                if cp < 0x1B83 {
                    if cp < 0x1700 {
                        if cp < 0x12D8 {
                            if cp < 0x1290 {
                                (0x1250 <= cp && cp <= 0x1256)
                                    || cp == 0x1258
                                    || (0x125A <= cp && cp <= 0x125D)
                                    || (0x1260 <= cp && cp <= 0x1288)
                                    || (0x128A <= cp && cp <= 0x128D)
                            } else {
                                (0x1290 <= cp && cp <= 0x12B0)
                                    || (0x12B2 <= cp && cp <= 0x12B5)
                                    || (0x12B8 <= cp && cp <= 0x12BE)
                                    || cp == 0x12C0
                                    || (0x12C2 <= cp && cp <= 0x12C5)
                                    || (0x12C8 <= cp && cp <= 0x12D6)
                            }
                        } else {
                            if cp < 0x13F8 {
                                (0x12D8 <= cp && cp <= 0x1310)
                                    || (0x1312 <= cp && cp <= 0x1315)
                                    || (0x1318 <= cp && cp <= 0x135A)
                                    || (0x1380 <= cp && cp <= 0x138F)
                                    || (0x13A0 <= cp && cp <= 0x13F5)
                            } else {
                                (0x13F8 <= cp && cp <= 0x13FD)
                                    || (0x1401 <= cp && cp <= 0x166C)
                                    || (0x166F <= cp && cp <= 0x167F)
                                    || (0x1681 <= cp && cp <= 0x169A)
                                    || (0x16A0 <= cp && cp <= 0x16EA)
                                    || (0x16EE <= cp && cp <= 0x16F8)
                            }
                        }
                    } else {
                        if cp < 0x18B0 {
                            if cp < 0x1780 {
                                (0x1700 <= cp && cp <= 0x1711)
                                    || (0x171F <= cp && cp <= 0x1731)
                                    || (0x1740 <= cp && cp <= 0x1751)
                                    || (0x1760 <= cp && cp <= 0x176C)
                                    || (0x176E <= cp && cp <= 0x1770)
                            } else {
                                (0x1780 <= cp && cp <= 0x17B3)
                                    || cp == 0x17D7
                                    || cp == 0x17DC
                                    || (0x1820 <= cp && cp <= 0x1878)
                                    || (0x1880 <= cp && cp <= 0x18A8)
                                    || cp == 0x18AA
                            }
                        } else {
                            if cp < 0x19B0 {
                                (0x18B0 <= cp && cp <= 0x18F5)
                                    || (0x1900 <= cp && cp <= 0x191E)
                                    || (0x1950 <= cp && cp <= 0x196D)
                                    || (0x1970 <= cp && cp <= 0x1974)
                                    || (0x1980 <= cp && cp <= 0x19AB)
                            } else {
                                (0x19B0 <= cp && cp <= 0x19C9)
                                    || (0x1A00 <= cp && cp <= 0x1A16)
                                    || (0x1A20 <= cp && cp <= 0x1A54)
                                    || cp == 0x1AA7
                                    || (0x1B05 <= cp && cp <= 0x1B33)
                                    || (0x1B45 <= cp && cp <= 0x1B4C)
                            }
                        }
                    }
                } else {
                    if cp < 0x1F5F {
                        if cp < 0x1CF5 {
                            if cp < 0x1C5A {
                                (0x1B83 <= cp && cp <= 0x1BA0)
                                    || (0x1BAE <= cp && cp <= 0x1BAF)
                                    || (0x1BBA <= cp && cp <= 0x1BE5)
                                    || (0x1C00 <= cp && cp <= 0x1C23)
                                    || (0x1C4D <= cp && cp <= 0x1C4F)
                            } else {
                                (0x1C5A <= cp && cp <= 0x1C7D)
                                    || (0x1C80 <= cp && cp <= 0x1C8A)
                                    || (0x1C90 <= cp && cp <= 0x1CBA)
                                    || (0x1CBD <= cp && cp <= 0x1CBF)
                                    || (0x1CE9 <= cp && cp <= 0x1CEC)
                                    || (0x1CEE <= cp && cp <= 0x1CF3)
                            }
                        } else {
                            if cp < 0x1F20 {
                                (0x1CF5 <= cp && cp <= 0x1CF6)
                                    || cp == 0x1CFA
                                    || (0x1D00 <= cp && cp <= 0x1DBF)
                                    || (0x1E00 <= cp && cp <= 0x1F15)
                                    || (0x1F18 <= cp && cp <= 0x1F1D)
                            } else {
                                (0x1F20 <= cp && cp <= 0x1F45)
                                    || (0x1F48 <= cp && cp <= 0x1F4D)
                                    || (0x1F50 <= cp && cp <= 0x1F57)
                                    || cp == 0x1F59
                                    || cp == 0x1F5B
                                    || cp == 0x1F5D
                            }
                        }
                    } else {
                        if cp < 0x2071 {
                            if cp < 0x1FC6 {
                                (0x1F5F <= cp && cp <= 0x1F7D)
                                    || (0x1F80 <= cp && cp <= 0x1FB4)
                                    || (0x1FB6 <= cp && cp <= 0x1FBC)
                                    || cp == 0x1FBE
                                    || (0x1FC2 <= cp && cp <= 0x1FC4)
                            } else {
                                (0x1FC6 <= cp && cp <= 0x1FCC)
                                    || (0x1FD0 <= cp && cp <= 0x1FD3)
                                    || (0x1FD6 <= cp && cp <= 0x1FDB)
                                    || (0x1FE0 <= cp && cp <= 0x1FEC)
                                    || (0x1FF2 <= cp && cp <= 0x1FF4)
                                    || (0x1FF6 <= cp && cp <= 0x1FFC)
                            }
                        } else {
                            if cp < 0x210A {
                                cp == 0x2071
                                    || cp == 0x207F
                                    || (0x208F <= cp && cp <= 0x209F)
                                    || cp == 0x2102
                                    || cp == 0x2107
                            } else {
                                (0x210A <= cp && cp <= 0x2113)
                                    || cp == 0x2115
                                    || (0x2118 <= cp && cp <= 0x211D)
                                    || cp == 0x2124
                                    || cp == 0x2126
                                    || cp == 0x2128
                            }
                        }
                    }
                }
            } else {
                if cp < 0xA722 {
                    if cp < 0x3005 {
                        if cp < 0x2D30 {
                            if cp < 0x2C00 {
                                (0x212A <= cp && cp <= 0x2139)
                                    || (0x213C <= cp && cp <= 0x213F)
                                    || (0x2145 <= cp && cp <= 0x2149)
                                    || cp == 0x214E
                                    || (0x2160 <= cp && cp <= 0x2188)
                            } else {
                                (0x2C00 <= cp && cp <= 0x2CE4)
                                    || (0x2CEB <= cp && cp <= 0x2CEE)
                                    || (0x2CF2 <= cp && cp <= 0x2CF3)
                                    || (0x2D00 <= cp && cp <= 0x2D25)
                                    || cp == 0x2D27
                                    || cp == 0x2D2D
                            }
                        } else {
                            if cp < 0x2DB0 {
                                (0x2D30 <= cp && cp <= 0x2D67)
                                    || cp == 0x2D6F
                                    || (0x2D80 <= cp && cp <= 0x2D96)
                                    || (0x2DA0 <= cp && cp <= 0x2DA6)
                                    || (0x2DA8 <= cp && cp <= 0x2DAE)
                            } else {
                                (0x2DB0 <= cp && cp <= 0x2DB6)
                                    || (0x2DB8 <= cp && cp <= 0x2DBE)
                                    || (0x2DC0 <= cp && cp <= 0x2DC6)
                                    || (0x2DC8 <= cp && cp <= 0x2DCE)
                                    || (0x2DD0 <= cp && cp <= 0x2DD6)
                                    || (0x2DD8 <= cp && cp <= 0x2DDE)
                            }
                        }
                    } else {
                        if cp < 0x31F0 {
                            if cp < 0x309D {
                                (0x3005 <= cp && cp <= 0x3007)
                                    || (0x3021 <= cp && cp <= 0x3029)
                                    || (0x3031 <= cp && cp <= 0x3035)
                                    || (0x3038 <= cp && cp <= 0x303C)
                                    || (0x3041 <= cp && cp <= 0x3096)
                            } else {
                                (0x309D <= cp && cp <= 0x309F)
                                    || (0x30A1 <= cp && cp <= 0x30FA)
                                    || (0x30FC <= cp && cp <= 0x30FF)
                                    || (0x3105 <= cp && cp <= 0x312F)
                                    || (0x3131 <= cp && cp <= 0x318E)
                                    || (0x31A0 <= cp && cp <= 0x31BF)
                            }
                        } else {
                            if cp < 0xA610 {
                                (0x31F0 <= cp && cp <= 0x31FF)
                                    || (0x3400 <= cp && cp <= 0x4DBF)
                                    || (0x4E00 <= cp && cp <= 0xA48C)
                                    || (0xA4D0 <= cp && cp <= 0xA4FD)
                                    || (0xA500 <= cp && cp <= 0xA60C)
                            } else {
                                (0xA610 <= cp && cp <= 0xA61F)
                                    || (0xA62A <= cp && cp <= 0xA62B)
                                    || (0xA640 <= cp && cp <= 0xA66E)
                                    || (0xA67F <= cp && cp <= 0xA69D)
                                    || (0xA6A0 <= cp && cp <= 0xA6EF)
                                    || (0xA717 <= cp && cp <= 0xA71F)
                            }
                        }
                    }
                } else {
                    if cp < 0xAA44 {
                        if cp < 0xA8FD {
                            if cp < 0xA807 {
                                (0xA722 <= cp && cp <= 0xA788)
                                    || (0xA78B <= cp && cp <= 0xA7DD)
                                    || cp == 0xA7E2
                                    || (0xA7F1 <= cp && cp <= 0xA801)
                                    || (0xA803 <= cp && cp <= 0xA805)
                            } else {
                                (0xA807 <= cp && cp <= 0xA80A)
                                    || (0xA80C <= cp && cp <= 0xA822)
                                    || (0xA840 <= cp && cp <= 0xA873)
                                    || (0xA882 <= cp && cp <= 0xA8B3)
                                    || (0xA8F2 <= cp && cp <= 0xA8F7)
                                    || cp == 0xA8FB
                            }
                        } else {
                            if cp < 0xA9CF {
                                (0xA8FD <= cp && cp <= 0xA8FE)
                                    || (0xA90A <= cp && cp <= 0xA925)
                                    || (0xA930 <= cp && cp <= 0xA946)
                                    || (0xA960 <= cp && cp <= 0xA97C)
                                    || (0xA984 <= cp && cp <= 0xA9B2)
                            } else {
                                cp == 0xA9CF
                                    || (0xA9E0 <= cp && cp <= 0xA9E4)
                                    || (0xA9E6 <= cp && cp <= 0xA9EF)
                                    || (0xA9FA <= cp && cp <= 0xA9FE)
                                    || (0xAA00 <= cp && cp <= 0xAA28)
                                    || (0xAA40 <= cp && cp <= 0xAA42)
                            }
                        }
                    } else {
                        if cp < 0xAAF2 {
                            if cp < 0xAAB5 {
                                (0xAA44 <= cp && cp <= 0xAA4B)
                                    || (0xAA60 <= cp && cp <= 0xAA76)
                                    || cp == 0xAA7A
                                    || (0xAA7E <= cp && cp <= 0xAAAF)
                                    || cp == 0xAAB1
                            } else {
                                (0xAAB5 <= cp && cp <= 0xAAB6)
                                    || (0xAAB9 <= cp && cp <= 0xAABD)
                                    || cp == 0xAAC0
                                    || cp == 0xAAC2
                                    || (0xAADB <= cp && cp <= 0xAADD)
                                    || (0xAAE0 <= cp && cp <= 0xAAEA)
                            }
                        } else {
                            if cp < 0xAB28 {
                                (0xAAF2 <= cp && cp <= 0xAAF4)
                                    || (0xAB01 <= cp && cp <= 0xAB06)
                                    || (0xAB09 <= cp && cp <= 0xAB0E)
                                    || (0xAB11 <= cp && cp <= 0xAB16)
                                    || (0xAB20 <= cp && cp <= 0xAB26)
                            } else {
                                (0xAB28 <= cp && cp <= 0xAB2E)
                                    || (0xAB30 <= cp && cp <= 0xAB5A)
                                    || (0xAB5C <= cp && cp <= 0xAB69)
                                    || (0xAB6C <= cp && cp <= 0xAB6D)
                                    || (0xAB70 <= cp && cp <= 0xABE2)
                                    || (0xAC00 <= cp && cp <= 0xD7A3)
                            }
                        }
                    }
                }
            }
        }
    } else {
        if cp < 0x11941 {
            if cp < 0x10A10 {
                if cp < 0x102A0 {
                    if cp < 0xFE77 {
                        if cp < 0xFB3E {
                            if cp < 0xFB13 {
                                (0xD7B0 <= cp && cp <= 0xD7C6)
                                    || (0xD7CB <= cp && cp <= 0xD7FB)
                                    || (0xF900 <= cp && cp <= 0xFA6D)
                                    || (0xFA70 <= cp && cp <= 0xFAD9)
                                    || (0xFB00 <= cp && cp <= 0xFB06)
                            } else {
                                (0xFB13 <= cp && cp <= 0xFB17)
                                    || cp == 0xFB1D
                                    || (0xFB1F <= cp && cp <= 0xFB28)
                                    || (0xFB2A <= cp && cp <= 0xFB36)
                                    || (0xFB38 <= cp && cp <= 0xFB3C)
                            }
                        } else {
                            if cp < 0xFC64 {
                                cp == 0xFB3E
                                    || (0xFB40 <= cp && cp <= 0xFB41)
                                    || (0xFB43 <= cp && cp <= 0xFB44)
                                    || (0xFB46 <= cp && cp <= 0xFBB1)
                                    || (0xFBD3 <= cp && cp <= 0xFC5D)
                            } else {
                                (0xFC64 <= cp && cp <= 0xFD3D)
                                    || (0xFD50 <= cp && cp <= 0xFD8F)
                                    || (0xFD92 <= cp && cp <= 0xFDC7)
                                    || (0xFDF0 <= cp && cp <= 0xFDF9)
                                    || cp == 0xFE71
                                    || cp == 0xFE73
                            }
                        }
                    } else {
                        if cp < 0xFFD2 {
                            if cp < 0xFF21 {
                                cp == 0xFE77
                                    || cp == 0xFE79
                                    || cp == 0xFE7B
                                    || cp == 0xFE7D
                                    || (0xFE7F <= cp && cp <= 0xFEFC)
                            } else {
                                (0xFF21 <= cp && cp <= 0xFF3A)
                                    || (0xFF41 <= cp && cp <= 0xFF5A)
                                    || (0xFF66 <= cp && cp <= 0xFF9D)
                                    || (0xFFA0 <= cp && cp <= 0xFFBE)
                                    || (0xFFC2 <= cp && cp <= 0xFFC7)
                                    || (0xFFCA <= cp && cp <= 0xFFCF)
                            }
                        } else {
                            if cp < 0x1003C {
                                (0xFFD2 <= cp && cp <= 0xFFD7)
                                    || (0xFFDA <= cp && cp <= 0xFFDC)
                                    || (0x10000 <= cp && cp <= 0x1000B)
                                    || (0x1000D <= cp && cp <= 0x10026)
                                    || (0x10028 <= cp && cp <= 0x1003A)
                            } else {
                                (0x1003C <= cp && cp <= 0x1003D)
                                    || (0x1003F <= cp && cp <= 0x1004D)
                                    || (0x10050 <= cp && cp <= 0x1005D)
                                    || (0x10080 <= cp && cp <= 0x100FA)
                                    || (0x10140 <= cp && cp <= 0x10174)
                                    || (0x10280 <= cp && cp <= 0x1029C)
                            }
                        }
                    }
                } else {
                    if cp < 0x10600 {
                        if cp < 0x10500 {
                            if cp < 0x103A0 {
                                (0x102A0 <= cp && cp <= 0x102D0)
                                    || (0x10300 <= cp && cp <= 0x1031F)
                                    || (0x1032D <= cp && cp <= 0x1034A)
                                    || (0x10350 <= cp && cp <= 0x10375)
                                    || (0x10380 <= cp && cp <= 0x1039D)
                            } else {
                                (0x103A0 <= cp && cp <= 0x103C3)
                                    || (0x103C8 <= cp && cp <= 0x103CF)
                                    || (0x103D1 <= cp && cp <= 0x103D5)
                                    || (0x10400 <= cp && cp <= 0x1049D)
                                    || (0x104B0 <= cp && cp <= 0x104D3)
                                    || (0x104D8 <= cp && cp <= 0x104FB)
                            }
                        } else {
                            if cp < 0x10594 {
                                (0x10500 <= cp && cp <= 0x10527)
                                    || (0x10530 <= cp && cp <= 0x10563)
                                    || (0x10570 <= cp && cp <= 0x1057A)
                                    || (0x1057C <= cp && cp <= 0x1058A)
                                    || (0x1058C <= cp && cp <= 0x10592)
                            } else {
                                (0x10594 <= cp && cp <= 0x10595)
                                    || (0x10597 <= cp && cp <= 0x105A1)
                                    || (0x105A3 <= cp && cp <= 0x105B1)
                                    || (0x105B3 <= cp && cp <= 0x105B9)
                                    || (0x105BB <= cp && cp <= 0x105BC)
                                    || (0x105C0 <= cp && cp <= 0x105F3)
                            }
                        }
                    } else {
                        if cp < 0x1083F {
                            if cp < 0x107B2 {
                                (0x10600 <= cp && cp <= 0x10736)
                                    || (0x10740 <= cp && cp <= 0x10755)
                                    || (0x10760 <= cp && cp <= 0x10767)
                                    || (0x10780 <= cp && cp <= 0x10785)
                                    || (0x10787 <= cp && cp <= 0x107B0)
                            } else {
                                (0x107B2 <= cp && cp <= 0x107BF)
                                    || (0x10800 <= cp && cp <= 0x10805)
                                    || cp == 0x10808
                                    || (0x1080A <= cp && cp <= 0x10835)
                                    || (0x10837 <= cp && cp <= 0x10838)
                                    || cp == 0x1083C
                            }
                        } else {
                            if cp < 0x10900 {
                                (0x1083F <= cp && cp <= 0x10855)
                                    || (0x10860 <= cp && cp <= 0x10876)
                                    || (0x10880 <= cp && cp <= 0x1089E)
                                    || (0x108E0 <= cp && cp <= 0x108F2)
                                    || (0x108F4 <= cp && cp <= 0x108F5)
                            } else {
                                (0x10900 <= cp && cp <= 0x10915)
                                    || (0x10920 <= cp && cp <= 0x10939)
                                    || (0x10940 <= cp && cp <= 0x10959)
                                    || (0x10980 <= cp && cp <= 0x109B7)
                                    || (0x109BE <= cp && cp <= 0x109BF)
                                    || cp == 0x10A00
                            }
                        }
                    }
                }
            } else {
                if cp < 0x11280 {
                    if cp < 0x10F27 {
                        if cp < 0x10C00 {
                            if cp < 0x10AC0 {
                                (0x10A10 <= cp && cp <= 0x10A13)
                                    || (0x10A15 <= cp && cp <= 0x10A17)
                                    || (0x10A19 <= cp && cp <= 0x10A35)
                                    || (0x10A60 <= cp && cp <= 0x10A7C)
                                    || (0x10A80 <= cp && cp <= 0x10A9C)
                            } else {
                                (0x10AC0 <= cp && cp <= 0x10AC7)
                                    || (0x10AC9 <= cp && cp <= 0x10AE4)
                                    || (0x10B00 <= cp && cp <= 0x10B35)
                                    || (0x10B40 <= cp && cp <= 0x10B55)
                                    || (0x10B60 <= cp && cp <= 0x10B72)
                                    || (0x10B80 <= cp && cp <= 0x10B91)
                            }
                        } else {
                            if cp < 0x10D6F {
                                (0x10C00 <= cp && cp <= 0x10C48)
                                    || (0x10C80 <= cp && cp <= 0x10CB2)
                                    || (0x10CC0 <= cp && cp <= 0x10CF2)
                                    || (0x10D00 <= cp && cp <= 0x10D23)
                                    || (0x10D4A <= cp && cp <= 0x10D65)
                            } else {
                                (0x10D6F <= cp && cp <= 0x10D85)
                                    || (0x10E80 <= cp && cp <= 0x10EA9)
                                    || (0x10EB0 <= cp && cp <= 0x10EB1)
                                    || (0x10EC2 <= cp && cp <= 0x10EC7)
                                    || (0x10ED9 <= cp && cp <= 0x10EEE)
                                    || (0x10F00 <= cp && cp <= 0x10F1C)
                            }
                        }
                    } else {
                        if cp < 0x11144 {
                            if cp < 0x11003 {
                                cp == 0x10F27
                                    || (0x10F30 <= cp && cp <= 0x10F45)
                                    || (0x10F70 <= cp && cp <= 0x10F81)
                                    || (0x10FB0 <= cp && cp <= 0x10FC4)
                                    || (0x10FE0 <= cp && cp <= 0x10FF6)
                            } else {
                                (0x11003 <= cp && cp <= 0x11037)
                                    || (0x11071 <= cp && cp <= 0x11072)
                                    || cp == 0x11075
                                    || (0x11083 <= cp && cp <= 0x110AF)
                                    || (0x110D0 <= cp && cp <= 0x110E8)
                                    || (0x11103 <= cp && cp <= 0x11126)
                            }
                        } else {
                            if cp < 0x111C1 {
                                cp == 0x11144
                                    || cp == 0x11147
                                    || (0x11150 <= cp && cp <= 0x11172)
                                    || cp == 0x11176
                                    || (0x11183 <= cp && cp <= 0x111B2)
                            } else {
                                (0x111C1 <= cp && cp <= 0x111C4)
                                    || cp == 0x111DA
                                    || cp == 0x111DC
                                    || (0x11200 <= cp && cp <= 0x11211)
                                    || (0x11213 <= cp && cp <= 0x1122B)
                                    || (0x1123F <= cp && cp <= 0x11240)
                            }
                        }
                    }
                } else {
                    if cp < 0x11400 {
                        if cp < 0x11335 {
                            if cp < 0x112B0 {
                                (0x11280 <= cp && cp <= 0x11286)
                                    || cp == 0x11288
                                    || (0x1128A <= cp && cp <= 0x1128D)
                                    || (0x1128F <= cp && cp <= 0x1129D)
                                    || (0x1129F <= cp && cp <= 0x112A8)
                            } else {
                                (0x112B0 <= cp && cp <= 0x112DE)
                                    || (0x11305 <= cp && cp <= 0x1130C)
                                    || (0x1130F <= cp && cp <= 0x11310)
                                    || (0x11313 <= cp && cp <= 0x11328)
                                    || (0x1132A <= cp && cp <= 0x11330)
                                    || (0x11332 <= cp && cp <= 0x11333)
                            }
                        } else {
                            if cp < 0x1138B {
                                (0x11335 <= cp && cp <= 0x11339)
                                    || cp == 0x1133D
                                    || cp == 0x11350
                                    || (0x1135D <= cp && cp <= 0x11361)
                                    || (0x11380 <= cp && cp <= 0x11389)
                            } else {
                                cp == 0x1138B
                                    || cp == 0x1138E
                                    || (0x11390 <= cp && cp <= 0x113B5)
                                    || cp == 0x113B7
                                    || cp == 0x113D1
                                    || cp == 0x113D3
                            }
                        }
                    } else {
                        if cp < 0x116B8 {
                            if cp < 0x114C7 {
                                (0x11400 <= cp && cp <= 0x11434)
                                    || (0x11447 <= cp && cp <= 0x1144A)
                                    || (0x1145F <= cp && cp <= 0x11461)
                                    || (0x11480 <= cp && cp <= 0x114AF)
                                    || (0x114C4 <= cp && cp <= 0x114C5)
                            } else {
                                cp == 0x114C7
                                    || (0x11580 <= cp && cp <= 0x115AE)
                                    || (0x115D8 <= cp && cp <= 0x115DB)
                                    || (0x11600 <= cp && cp <= 0x1162F)
                                    || cp == 0x11644
                                    || (0x11680 <= cp && cp <= 0x116AA)
                            }
                        } else {
                            if cp < 0x118FF {
                                cp == 0x116B8
                                    || (0x11700 <= cp && cp <= 0x1171A)
                                    || (0x11740 <= cp && cp <= 0x11746)
                                    || (0x11800 <= cp && cp <= 0x1182B)
                                    || (0x118A0 <= cp && cp <= 0x118DF)
                            } else {
                                (0x118FF <= cp && cp <= 0x11906)
                                    || cp == 0x11909
                                    || (0x1190C <= cp && cp <= 0x11913)
                                    || (0x11915 <= cp && cp <= 0x11916)
                                    || (0x11918 <= cp && cp <= 0x1192F)
                                    || cp == 0x1193F
                            }
                        }
                    }
                }
            }
        } else {
            if cp < 0x1D4C5 {
                if cp < 0x16A40 {
                    if cp < 0x11D60 {
                        if cp < 0x11AB0 {
                            if cp < 0x11A00 {
                                cp == 0x11941
                                    || (0x119A0 <= cp && cp <= 0x119A7)
                                    || (0x119AA <= cp && cp <= 0x119D0)
                                    || cp == 0x119E1
                                    || cp == 0x119E3
                            } else {
                                cp == 0x11A00
                                    || (0x11A0B <= cp && cp <= 0x11A32)
                                    || cp == 0x11A3A
                                    || cp == 0x11A50
                                    || (0x11A5C <= cp && cp <= 0x11A89)
                                    || cp == 0x11A9D
                            }
                        } else {
                            if cp < 0x11C40 {
                                (0x11AB0 <= cp && cp <= 0x11AF8)
                                    || cp == 0x11B0A
                                    || (0x11BC0 <= cp && cp <= 0x11BE0)
                                    || (0x11C00 <= cp && cp <= 0x11C08)
                                    || (0x11C0A <= cp && cp <= 0x11C2E)
                            } else {
                                cp == 0x11C40
                                    || (0x11C72 <= cp && cp <= 0x11C8F)
                                    || (0x11D00 <= cp && cp <= 0x11D06)
                                    || (0x11D08 <= cp && cp <= 0x11D09)
                                    || (0x11D0B <= cp && cp <= 0x11D30)
                                    || cp == 0x11D46
                            }
                        }
                    } else {
                        if cp < 0x12000 {
                            if cp < 0x11DF1 {
                                (0x11D60 <= cp && cp <= 0x11D65)
                                    || (0x11D67 <= cp && cp <= 0x11D68)
                                    || (0x11D6A <= cp && cp <= 0x11D89)
                                    || cp == 0x11D98
                                    || (0x11DB0 <= cp && cp <= 0x11DDB)
                            } else {
                                cp == 0x11DF1
                                    || (0x11EE0 <= cp && cp <= 0x11EF2)
                                    || cp == 0x11F02
                                    || (0x11F04 <= cp && cp <= 0x11F10)
                                    || (0x11F12 <= cp && cp <= 0x11F33)
                                    || cp == 0x11FB0
                            }
                        } else {
                            if cp < 0x13000 {
                                (0x12000 <= cp && cp <= 0x12399)
                                    || (0x12400 <= cp && cp <= 0x1246F)
                                    || (0x12475 <= cp && cp <= 0x12543)
                                    || (0x12550 <= cp && cp <= 0x12686)
                                    || (0x12F90 <= cp && cp <= 0x12FF0)
                            } else {
                                (0x13000 <= cp && cp <= 0x1342F)
                                    || (0x13441 <= cp && cp <= 0x13446)
                                    || (0x13460 <= cp && cp <= 0x143FA)
                                    || (0x14400 <= cp && cp <= 0x14646)
                                    || (0x16100 <= cp && cp <= 0x1611D)
                                    || (0x16800 <= cp && cp <= 0x16A38)
                            }
                        }
                    }
                } else {
                    if cp < 0x1AFF0 {
                        if cp < 0x16F00 {
                            if cp < 0x16B63 {
                                (0x16A40 <= cp && cp <= 0x16A5E)
                                    || (0x16A70 <= cp && cp <= 0x16ABE)
                                    || (0x16AD0 <= cp && cp <= 0x16AED)
                                    || (0x16B00 <= cp && cp <= 0x16B2F)
                                    || (0x16B40 <= cp && cp <= 0x16B43)
                            } else {
                                (0x16B63 <= cp && cp <= 0x16B77)
                                    || (0x16B7D <= cp && cp <= 0x16B8F)
                                    || (0x16D40 <= cp && cp <= 0x16D6C)
                                    || (0x16E40 <= cp && cp <= 0x16E7F)
                                    || (0x16EA0 <= cp && cp <= 0x16EB8)
                                    || (0x16EBB <= cp && cp <= 0x16ED3)
                            }
                        } else {
                            if cp < 0x16FF2 {
                                (0x16F00 <= cp && cp <= 0x16F4A)
                                    || cp == 0x16F50
                                    || (0x16F93 <= cp && cp <= 0x16F9F)
                                    || (0x16FE0 <= cp && cp <= 0x16FE1)
                                    || cp == 0x16FE3
                            } else {
                                (0x16FF2 <= cp && cp <= 0x16FF6)
                                    || (0x17000 <= cp && cp <= 0x18CDA)
                                    || (0x18CFF <= cp && cp <= 0x18D20)
                                    || (0x18D80 <= cp && cp <= 0x18DF2)
                                    || (0x18E00 <= cp && cp <= 0x19191)
                                    || (0x191A0 <= cp && cp <= 0x191D2)
                            }
                        }
                    } else {
                        if cp < 0x1BC80 {
                            if cp < 0x1B150 {
                                (0x1AFF0 <= cp && cp <= 0x1AFF3)
                                    || (0x1AFF5 <= cp && cp <= 0x1AFFB)
                                    || (0x1AFFD <= cp && cp <= 0x1AFFE)
                                    || (0x1B000 <= cp && cp <= 0x1B128)
                                    || cp == 0x1B132
                            } else {
                                (0x1B150 <= cp && cp <= 0x1B152)
                                    || cp == 0x1B155
                                    || (0x1B164 <= cp && cp <= 0x1B168)
                                    || (0x1B170 <= cp && cp <= 0x1B2FB)
                                    || (0x1BC00 <= cp && cp <= 0x1BC6A)
                                    || (0x1BC70 <= cp && cp <= 0x1BC7C)
                            }
                        } else {
                            if cp < 0x1D4A2 {
                                (0x1BC80 <= cp && cp <= 0x1BC88)
                                    || (0x1BC90 <= cp && cp <= 0x1BC99)
                                    || (0x1D400 <= cp && cp <= 0x1D454)
                                    || (0x1D456 <= cp && cp <= 0x1D49C)
                                    || (0x1D49E <= cp && cp <= 0x1D49F)
                            } else {
                                cp == 0x1D4A2
                                    || (0x1D4A5 <= cp && cp <= 0x1D4A6)
                                    || (0x1D4A9 <= cp && cp <= 0x1D4AC)
                                    || (0x1D4AE <= cp && cp <= 0x1D4B9)
                                    || cp == 0x1D4BB
                                    || (0x1D4BD <= cp && cp <= 0x1D4C3)
                            }
                        }
                    }
                }
            } else {
                if cp < 0x1E900 {
                    if cp < 0x1DF90 {
                        if cp < 0x1D6C2 {
                            if cp < 0x1D53B {
                                (0x1D4C5 <= cp && cp <= 0x1D505)
                                    || (0x1D507 <= cp && cp <= 0x1D50A)
                                    || (0x1D50D <= cp && cp <= 0x1D514)
                                    || (0x1D516 <= cp && cp <= 0x1D51C)
                                    || (0x1D51E <= cp && cp <= 0x1D539)
                            } else {
                                (0x1D53B <= cp && cp <= 0x1D53E)
                                    || (0x1D540 <= cp && cp <= 0x1D544)
                                    || cp == 0x1D546
                                    || (0x1D54A <= cp && cp <= 0x1D550)
                                    || (0x1D552 <= cp && cp <= 0x1D6A6)
                                    || (0x1D6A8 <= cp && cp <= 0x1D6C0)
                            }
                        } else {
                            if cp < 0x1D750 {
                                (0x1D6C2 <= cp && cp <= 0x1D6DA)
                                    || (0x1D6DC <= cp && cp <= 0x1D6FA)
                                    || (0x1D6FC <= cp && cp <= 0x1D714)
                                    || (0x1D716 <= cp && cp <= 0x1D734)
                                    || (0x1D736 <= cp && cp <= 0x1D74E)
                            } else {
                                (0x1D750 <= cp && cp <= 0x1D76E)
                                    || (0x1D770 <= cp && cp <= 0x1D788)
                                    || (0x1D78A <= cp && cp <= 0x1D7A8)
                                    || (0x1D7AA <= cp && cp <= 0x1D7C2)
                                    || (0x1D7C4 <= cp && cp <= 0x1D7CB)
                                    || (0x1DF00 <= cp && cp <= 0x1DF81)
                            }
                        }
                    } else {
                        if cp < 0x1E6C0 {
                            if cp < 0x1E14E {
                                (0x1DF90 <= cp && cp <= 0x1DF96)
                                    || (0x1DFCD <= cp && cp <= 0x1DFFF)
                                    || (0x1E030 <= cp && cp <= 0x1E06D)
                                    || (0x1E100 <= cp && cp <= 0x1E12C)
                                    || (0x1E137 <= cp && cp <= 0x1E13D)
                            } else {
                                cp == 0x1E14E
                                    || (0x1E290 <= cp && cp <= 0x1E2AD)
                                    || (0x1E2C0 <= cp && cp <= 0x1E2EB)
                                    || (0x1E4D0 <= cp && cp <= 0x1E4EB)
                                    || (0x1E5D0 <= cp && cp <= 0x1E5ED)
                                    || cp == 0x1E5F0
                            }
                        } else {
                            if cp < 0x1E6FE {
                                (0x1E6C0 <= cp && cp <= 0x1E6DE)
                                    || (0x1E6E0 <= cp && cp <= 0x1E6E2)
                                    || (0x1E6E4 <= cp && cp <= 0x1E6E5)
                                    || (0x1E6E7 <= cp && cp <= 0x1E6ED)
                                    || (0x1E6F0 <= cp && cp <= 0x1E6F4)
                            } else {
                                (0x1E6FE <= cp && cp <= 0x1E6FF)
                                    || (0x1E7E0 <= cp && cp <= 0x1E7E6)
                                    || (0x1E7E8 <= cp && cp <= 0x1E7EB)
                                    || (0x1E7ED <= cp && cp <= 0x1E7EE)
                                    || (0x1E7F0 <= cp && cp <= 0x1E7FE)
                                    || (0x1E800 <= cp && cp <= 0x1E8C4)
                            }
                        }
                    }
                } else {
                    if cp < 0x1EE5F {
                        if cp < 0x1EE42 {
                            if cp < 0x1EE24 {
                                (0x1E900 <= cp && cp <= 0x1E943)
                                    || cp == 0x1E94B
                                    || (0x1EE00 <= cp && cp <= 0x1EE03)
                                    || (0x1EE05 <= cp && cp <= 0x1EE1F)
                                    || (0x1EE21 <= cp && cp <= 0x1EE22)
                            } else {
                                cp == 0x1EE24
                                    || cp == 0x1EE27
                                    || (0x1EE29 <= cp && cp <= 0x1EE32)
                                    || (0x1EE34 <= cp && cp <= 0x1EE37)
                                    || cp == 0x1EE39
                                    || cp == 0x1EE3B
                            }
                        } else {
                            if cp < 0x1EE51 {
                                cp == 0x1EE42
                                    || cp == 0x1EE47
                                    || cp == 0x1EE49
                                    || cp == 0x1EE4B
                                    || (0x1EE4D <= cp && cp <= 0x1EE4F)
                            } else {
                                (0x1EE51 <= cp && cp <= 0x1EE52)
                                    || cp == 0x1EE54
                                    || cp == 0x1EE57
                                    || cp == 0x1EE59
                                    || cp == 0x1EE5B
                                    || cp == 0x1EE5D
                            }
                        }
                    } else {
                        if cp < 0x1EEA5 {
                            if cp < 0x1EE74 {
                                cp == 0x1EE5F
                                    || (0x1EE61 <= cp && cp <= 0x1EE62)
                                    || cp == 0x1EE64
                                    || (0x1EE67 <= cp && cp <= 0x1EE6A)
                                    || (0x1EE6C <= cp && cp <= 0x1EE72)
                            } else {
                                (0x1EE74 <= cp && cp <= 0x1EE77)
                                    || (0x1EE79 <= cp && cp <= 0x1EE7C)
                                    || cp == 0x1EE7E
                                    || (0x1EE80 <= cp && cp <= 0x1EE89)
                                    || (0x1EE8B <= cp && cp <= 0x1EE9B)
                                    || (0x1EEA1 <= cp && cp <= 0x1EEA3)
                            }
                        } else {
                            if cp < 0x2CEB0 {
                                (0x1EEA5 <= cp && cp <= 0x1EEA9)
                                    || (0x1EEAB <= cp && cp <= 0x1EEBB)
                                    || (0x20000 <= cp && cp <= 0x2A6DF)
                                    || (0x2A700 <= cp && cp <= 0x2B81E)
                                    || (0x2B820 <= cp && cp <= 0x2CEAD)
                            } else {
                                (0x2CEB0 <= cp && cp <= 0x2EBE0)
                                    || (0x2EBF0 <= cp && cp <= 0x2EE5D)
                                    || (0x2F800 <= cp && cp <= 0x2FA1D)
                                    || (0x30000 <= cp && cp <= 0x3134A)
                                    || (0x31350 <= cp && cp <= 0x33479)
                                    || (0x3D000 <= cp && cp <= 0x3FC3F)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Membership in Unicode 18.0 XID_Continue, including XID_Start.
pub open spec fn spec_is_xid_continue(ch: char) -> bool {
    spec_is_xid_start(ch) || {
        let cp = (ch as u32) as int;
        if cp < 0xA8FF {
            if cp < 0xD66 {
                if cp < 0xA47 {
                    if cp < 0x816 {
                        if cp < 0x64B {
                            if cp < 0x591 {
                                (0x30 <= cp && cp <= 0x39)
                                    || cp == 0x5F
                                    || cp == 0xB7
                                    || (0x300 <= cp && cp <= 0x36F)
                                    || cp == 0x387
                                    || (0x483 <= cp && cp <= 0x487)
                            } else {
                                (0x591 <= cp && cp <= 0x5BD)
                                    || cp == 0x5BF
                                    || (0x5C1 <= cp && cp <= 0x5C2)
                                    || (0x5C4 <= cp && cp <= 0x5C5)
                                    || (0x5C7 <= cp && cp <= 0x5C9)
                                    || (0x610 <= cp && cp <= 0x61A)
                            }
                        } else {
                            if cp < 0x6F0 {
                                (0x64B <= cp && cp <= 0x669)
                                    || cp == 0x670
                                    || (0x6D6 <= cp && cp <= 0x6DC)
                                    || (0x6DF <= cp && cp <= 0x6E4)
                                    || (0x6E7 <= cp && cp <= 0x6E8)
                                    || (0x6EA <= cp && cp <= 0x6ED)
                            } else {
                                if cp < 0x7A6 {
                                    (0x6F0 <= cp && cp <= 0x6F9)
                                        || cp == 0x711
                                        || (0x730 <= cp && cp <= 0x74A)
                                } else {
                                    (0x7A6 <= cp && cp <= 0x7B0)
                                        || (0x7C0 <= cp && cp <= 0x7C9)
                                        || (0x7EB <= cp && cp <= 0x7F3)
                                        || cp == 0x7FD
                                }
                            }
                        }
                    } else {
                        if cp < 0x966 {
                            if cp < 0x8CA {
                                (0x816 <= cp && cp <= 0x819)
                                    || (0x81B <= cp && cp <= 0x823)
                                    || (0x825 <= cp && cp <= 0x827)
                                    || (0x829 <= cp && cp <= 0x82D)
                                    || (0x859 <= cp && cp <= 0x85B)
                                    || (0x897 <= cp && cp <= 0x89F)
                            } else {
                                (0x8CA <= cp && cp <= 0x8E1)
                                    || (0x8E3 <= cp && cp <= 0x903)
                                    || (0x93A <= cp && cp <= 0x93C)
                                    || (0x93E <= cp && cp <= 0x94F)
                                    || (0x951 <= cp && cp <= 0x957)
                                    || (0x962 <= cp && cp <= 0x963)
                            }
                        } else {
                            if cp < 0x9D7 {
                                (0x966 <= cp && cp <= 0x96F)
                                    || (0x981 <= cp && cp <= 0x983)
                                    || cp == 0x9BC
                                    || (0x9BE <= cp && cp <= 0x9C4)
                                    || (0x9C7 <= cp && cp <= 0x9C8)
                                    || (0x9CB <= cp && cp <= 0x9CD)
                            } else {
                                if cp < 0x9FE {
                                    cp == 0x9D7
                                        || (0x9E2 <= cp && cp <= 0x9E3)
                                        || (0x9E6 <= cp && cp <= 0x9EF)
                                } else {
                                    cp == 0x9FE
                                        || (0xA01 <= cp && cp <= 0xA03)
                                        || cp == 0xA3C
                                        || (0xA3E <= cp && cp <= 0xA42)
                                }
                            }
                        }
                    }
                } else {
                    if cp < 0xBD7 {
                        if cp < 0xAFA {
                            if cp < 0xABC {
                                (0xA47 <= cp && cp <= 0xA48)
                                    || (0xA4B <= cp && cp <= 0xA4D)
                                    || cp == 0xA51
                                    || (0xA66 <= cp && cp <= 0xA71)
                                    || cp == 0xA75
                                    || (0xA81 <= cp && cp <= 0xA83)
                            } else {
                                cp == 0xABC
                                    || (0xABE <= cp && cp <= 0xAC5)
                                    || (0xAC7 <= cp && cp <= 0xAC9)
                                    || (0xACB <= cp && cp <= 0xACD)
                                    || (0xAE2 <= cp && cp <= 0xAE3)
                                    || (0xAE6 <= cp && cp <= 0xAEF)
                            }
                        } else {
                            if cp < 0xB53 {
                                (0xAFA <= cp && cp <= 0xAFF)
                                    || (0xB01 <= cp && cp <= 0xB03)
                                    || cp == 0xB3C
                                    || (0xB3E <= cp && cp <= 0xB44)
                                    || (0xB47 <= cp && cp <= 0xB48)
                                    || (0xB4B <= cp && cp <= 0xB4D)
                            } else {
                                if cp < 0xB82 {
                                    (0xB53 <= cp && cp <= 0xB57)
                                        || (0xB62 <= cp && cp <= 0xB63)
                                        || (0xB66 <= cp && cp <= 0xB6F)
                                } else {
                                    cp == 0xB82
                                        || (0xBBE <= cp && cp <= 0xBC2)
                                        || (0xBC6 <= cp && cp <= 0xBC8)
                                        || (0xBCA <= cp && cp <= 0xBCD)
                                }
                            }
                        }
                    } else {
                        if cp < 0xCC6 {
                            if cp < 0xC4A {
                                cp == 0xBD7
                                    || (0xBE6 <= cp && cp <= 0xBEF)
                                    || (0xC00 <= cp && cp <= 0xC04)
                                    || cp == 0xC3C
                                    || (0xC3E <= cp && cp <= 0xC44)
                                    || (0xC46 <= cp && cp <= 0xC48)
                            } else {
                                if cp < 0xC66 {
                                    (0xC4A <= cp && cp <= 0xC4D)
                                        || (0xC55 <= cp && cp <= 0xC56)
                                        || (0xC62 <= cp && cp <= 0xC63)
                                } else {
                                    (0xC66 <= cp && cp <= 0xC6F)
                                        || (0xC81 <= cp && cp <= 0xC83)
                                        || cp == 0xCBC
                                        || (0xCBE <= cp && cp <= 0xCC4)
                                }
                            }
                        } else {
                            if cp < 0xD00 {
                                (0xCC6 <= cp && cp <= 0xCC8)
                                    || (0xCCA <= cp && cp <= 0xCCD)
                                    || (0xCD5 <= cp && cp <= 0xCD6)
                                    || (0xCE2 <= cp && cp <= 0xCE3)
                                    || (0xCE6 <= cp && cp <= 0xCEF)
                                    || cp == 0xCF3
                            } else {
                                if cp < 0xD46 {
                                    (0xD00 <= cp && cp <= 0xD03)
                                        || (0xD3B <= cp && cp <= 0xD3C)
                                        || (0xD3E <= cp && cp <= 0xD44)
                                } else {
                                    (0xD46 <= cp && cp <= 0xD48)
                                        || (0xD4A <= cp && cp <= 0xD4D)
                                        || cp == 0xD57
                                        || (0xD62 <= cp && cp <= 0xD63)
                                }
                            }
                        }
                    }
                }
            } else {
                if cp < 0x19D0 {
                    if cp < 0xF99 {
                        if cp < 0xEB1 {
                            if cp < 0xDE6 {
                                (0xD66 <= cp && cp <= 0xD6F)
                                    || (0xD81 <= cp && cp <= 0xD83)
                                    || cp == 0xDCA
                                    || (0xDCF <= cp && cp <= 0xDD4)
                                    || cp == 0xDD6
                                    || (0xDD8 <= cp && cp <= 0xDDF)
                            } else {
                                (0xDE6 <= cp && cp <= 0xDEF)
                                    || (0xDF2 <= cp && cp <= 0xDF3)
                                    || cp == 0xE31
                                    || (0xE33 <= cp && cp <= 0xE3A)
                                    || (0xE47 <= cp && cp <= 0xE4E)
                                    || (0xE50 <= cp && cp <= 0xE59)
                            }
                        } else {
                            if cp < 0xF35 {
                                cp == 0xEB1
                                    || (0xEB3 <= cp && cp <= 0xEBC)
                                    || (0xEC8 <= cp && cp <= 0xECE)
                                    || (0xED0 <= cp && cp <= 0xED9)
                                    || (0xF18 <= cp && cp <= 0xF19)
                                    || (0xF20 <= cp && cp <= 0xF29)
                            } else {
                                if cp < 0xF3E {
                                    cp == 0xF35
                                        || cp == 0xF37
                                        || cp == 0xF39
                                } else {
                                    (0xF3E <= cp && cp <= 0xF3F)
                                        || (0xF71 <= cp && cp <= 0xF84)
                                        || (0xF86 <= cp && cp <= 0xF87)
                                        || (0xF8D <= cp && cp <= 0xF97)
                                }
                            }
                        }
                    } else {
                        if cp < 0x1712 {
                            if cp < 0x1062 {
                                (0xF99 <= cp && cp <= 0xFBC)
                                    || cp == 0xFC6
                                    || (0x102B <= cp && cp <= 0x103E)
                                    || (0x1040 <= cp && cp <= 0x1049)
                                    || (0x1056 <= cp && cp <= 0x1059)
                                    || (0x105E <= cp && cp <= 0x1060)
                            } else {
                                if cp < 0x1082 {
                                    (0x1062 <= cp && cp <= 0x1064)
                                        || (0x1067 <= cp && cp <= 0x106D)
                                        || (0x1071 <= cp && cp <= 0x1074)
                                } else {
                                    (0x1082 <= cp && cp <= 0x108D)
                                        || (0x108F <= cp && cp <= 0x109D)
                                        || (0x135D <= cp && cp <= 0x135F)
                                        || (0x1369 <= cp && cp <= 0x1371)
                                }
                            }
                        } else {
                            if cp < 0x17E0 {
                                (0x1712 <= cp && cp <= 0x1715)
                                    || (0x1732 <= cp && cp <= 0x1734)
                                    || (0x1752 <= cp && cp <= 0x1753)
                                    || (0x1772 <= cp && cp <= 0x1773)
                                    || (0x17B4 <= cp && cp <= 0x17D3)
                                    || cp == 0x17DD
                            } else {
                                if cp < 0x18A9 {
                                    (0x17E0 <= cp && cp <= 0x17E9)
                                        || (0x180B <= cp && cp <= 0x180D)
                                        || (0x180F <= cp && cp <= 0x1819)
                                } else {
                                    cp == 0x18A9
                                        || (0x1920 <= cp && cp <= 0x192B)
                                        || (0x1930 <= cp && cp <= 0x193B)
                                        || (0x1946 <= cp && cp <= 0x194F)
                                }
                            }
                        }
                    }
                } else {
                    if cp < 0x200C {
                        if cp < 0x1B80 {
                            if cp < 0x1AB0 {
                                (0x19D0 <= cp && cp <= 0x19DA)
                                    || (0x1A17 <= cp && cp <= 0x1A1B)
                                    || (0x1A55 <= cp && cp <= 0x1A5E)
                                    || (0x1A60 <= cp && cp <= 0x1A7C)
                                    || (0x1A7F <= cp && cp <= 0x1A89)
                                    || (0x1A90 <= cp && cp <= 0x1A99)
                            } else {
                                (0x1AB0 <= cp && cp <= 0x1ABD)
                                    || (0x1ABF <= cp && cp <= 0x1AF0)
                                    || (0x1B00 <= cp && cp <= 0x1B04)
                                    || (0x1B34 <= cp && cp <= 0x1B44)
                                    || (0x1B50 <= cp && cp <= 0x1B59)
                                    || (0x1B6B <= cp && cp <= 0x1B73)
                            }
                        } else {
                            if cp < 0x1C50 {
                                (0x1B80 <= cp && cp <= 0x1B82)
                                    || (0x1BA1 <= cp && cp <= 0x1BAD)
                                    || (0x1BB0 <= cp && cp <= 0x1BB9)
                                    || (0x1BE6 <= cp && cp <= 0x1BF3)
                                    || (0x1C24 <= cp && cp <= 0x1C37)
                                    || (0x1C40 <= cp && cp <= 0x1C49)
                            } else {
                                if cp < 0x1CED {
                                    (0x1C50 <= cp && cp <= 0x1C59)
                                        || (0x1CD0 <= cp && cp <= 0x1CD2)
                                        || (0x1CD4 <= cp && cp <= 0x1CE8)
                                } else {
                                    cp == 0x1CED
                                        || cp == 0x1CF4
                                        || (0x1CF7 <= cp && cp <= 0x1CF9)
                                        || (0x1DC0 <= cp && cp <= 0x1DFF)
                                }
                            }
                        }
                    } else {
                        if cp < 0xA66F {
                            if cp < 0x2CEF {
                                (0x200C <= cp && cp <= 0x200D)
                                    || (0x203F <= cp && cp <= 0x2040)
                                    || cp == 0x2054
                                    || (0x20D0 <= cp && cp <= 0x20DC)
                                    || cp == 0x20E1
                                    || (0x20E5 <= cp && cp <= 0x20F0)
                            } else {
                                if cp < 0x302A {
                                    (0x2CEF <= cp && cp <= 0x2CF1)
                                        || cp == 0x2D7F
                                        || (0x2DE0 <= cp && cp <= 0x2DFF)
                                } else {
                                    (0x302A <= cp && cp <= 0x302F)
                                        || (0x3099 <= cp && cp <= 0x309A)
                                        || cp == 0x30FB
                                        || (0xA620 <= cp && cp <= 0xA629)
                                }
                            }
                        } else {
                            if cp < 0xA80B {
                                cp == 0xA66F
                                    || (0xA674 <= cp && cp <= 0xA67D)
                                    || (0xA69E <= cp && cp <= 0xA69F)
                                    || (0xA6F0 <= cp && cp <= 0xA6F1)
                                    || cp == 0xA802
                                    || cp == 0xA806
                            } else {
                                if cp < 0xA880 {
                                    cp == 0xA80B
                                        || (0xA823 <= cp && cp <= 0xA827)
                                        || cp == 0xA82C
                                } else {
                                    (0xA880 <= cp && cp <= 0xA881)
                                        || (0xA8B4 <= cp && cp <= 0xA8C5)
                                        || (0xA8D0 <= cp && cp <= 0xA8D9)
                                        || (0xA8E0 <= cp && cp <= 0xA8F1)
                                }
                            }
                        }
                    }
                }
            }
        } else {
            if cp < 0x1171D {
                if cp < 0x11000 {
                    if cp < 0xFE20 {
                        if cp < 0xAA7B {
                            if cp < 0xA9E5 {
                                (0xA8FF <= cp && cp <= 0xA909)
                                    || (0xA926 <= cp && cp <= 0xA92D)
                                    || (0xA947 <= cp && cp <= 0xA953)
                                    || (0xA980 <= cp && cp <= 0xA983)
                                    || (0xA9B3 <= cp && cp <= 0xA9C0)
                                    || (0xA9D0 <= cp && cp <= 0xA9D9)
                            } else {
                                cp == 0xA9E5
                                    || (0xA9F0 <= cp && cp <= 0xA9F9)
                                    || (0xAA29 <= cp && cp <= 0xAA36)
                                    || cp == 0xAA43
                                    || (0xAA4C <= cp && cp <= 0xAA4D)
                                    || (0xAA50 <= cp && cp <= 0xAA59)
                            }
                        } else {
                            if cp < 0xAAEB {
                                (0xAA7B <= cp && cp <= 0xAA7D)
                                    || cp == 0xAAB0
                                    || (0xAAB2 <= cp && cp <= 0xAAB4)
                                    || (0xAAB7 <= cp && cp <= 0xAAB8)
                                    || (0xAABE <= cp && cp <= 0xAABF)
                                    || cp == 0xAAC1
                            } else {
                                if cp < 0xABEC {
                                    (0xAAEB <= cp && cp <= 0xAAEF)
                                        || (0xAAF5 <= cp && cp <= 0xAAF6)
                                        || (0xABE3 <= cp && cp <= 0xABEA)
                                } else {
                                    (0xABEC <= cp && cp <= 0xABED)
                                        || (0xABF0 <= cp && cp <= 0xABF9)
                                        || cp == 0xFB1E
                                        || (0xFE00 <= cp && cp <= 0xFE0F)
                                }
                            }
                        }
                    } else {
                        if cp < 0x10A0C {
                            if cp < 0xFF9E {
                                (0xFE20 <= cp && cp <= 0xFE2F)
                                    || (0xFE33 <= cp && cp <= 0xFE34)
                                    || (0xFE4D <= cp && cp <= 0xFE4F)
                                    || (0xFF10 <= cp && cp <= 0xFF19)
                                    || cp == 0xFF3F
                                    || cp == 0xFF65
                            } else {
                                if cp < 0x10376 {
                                    (0xFF9E <= cp && cp <= 0xFF9F)
                                        || cp == 0x101FD
                                        || cp == 0x102E0
                                } else {
                                    (0x10376 <= cp && cp <= 0x1037A)
                                        || (0x104A0 <= cp && cp <= 0x104A9)
                                        || (0x10A01 <= cp && cp <= 0x10A03)
                                        || (0x10A05 <= cp && cp <= 0x10A06)
                                }
                            }
                        } else {
                            if cp < 0x10D40 {
                                (0x10A0C <= cp && cp <= 0x10A0F)
                                    || (0x10A38 <= cp && cp <= 0x10A3A)
                                    || cp == 0x10A3F
                                    || (0x10AE5 <= cp && cp <= 0x10AE6)
                                    || (0x10D24 <= cp && cp <= 0x10D27)
                                    || (0x10D30 <= cp && cp <= 0x10D39)
                            } else {
                                if cp < 0x10ECB {
                                    (0x10D40 <= cp && cp <= 0x10D49)
                                        || (0x10D69 <= cp && cp <= 0x10D6D)
                                        || (0x10EAB <= cp && cp <= 0x10EAC)
                                } else {
                                    (0x10ECB <= cp && cp <= 0x10ECF)
                                        || (0x10EF0 <= cp && cp <= 0x10EFF)
                                        || (0x10F46 <= cp && cp <= 0x10F50)
                                        || (0x10F82 <= cp && cp <= 0x10F85)
                                }
                            }
                        }
                    }
                } else {
                    if cp < 0x11347 {
                        if cp < 0x11173 {
                            if cp < 0x110C2 {
                                (0x11000 <= cp && cp <= 0x11002)
                                    || (0x11038 <= cp && cp <= 0x11046)
                                    || (0x11066 <= cp && cp <= 0x11070)
                                    || (0x11073 <= cp && cp <= 0x11074)
                                    || (0x1107F <= cp && cp <= 0x11082)
                                    || (0x110B0 <= cp && cp <= 0x110BA)
                            } else {
                                cp == 0x110C2
                                    || (0x110F0 <= cp && cp <= 0x110F9)
                                    || (0x11100 <= cp && cp <= 0x11102)
                                    || (0x11127 <= cp && cp <= 0x11134)
                                    || (0x11136 <= cp && cp <= 0x1113F)
                                    || (0x11145 <= cp && cp <= 0x11146)
                            }
                        } else {
                            if cp < 0x1123E {
                                cp == 0x11173
                                    || (0x11180 <= cp && cp <= 0x11182)
                                    || (0x111B3 <= cp && cp <= 0x111C0)
                                    || (0x111C9 <= cp && cp <= 0x111CC)
                                    || (0x111CE <= cp && cp <= 0x111D9)
                                    || (0x1122C <= cp && cp <= 0x11237)
                            } else {
                                if cp < 0x112F0 {
                                    cp == 0x1123E
                                        || cp == 0x11241
                                        || (0x112DF <= cp && cp <= 0x112EA)
                                } else {
                                    (0x112F0 <= cp && cp <= 0x112F9)
                                        || (0x11300 <= cp && cp <= 0x11303)
                                        || (0x1133B <= cp && cp <= 0x1133C)
                                        || (0x1133E <= cp && cp <= 0x11344)
                                }
                            }
                        }
                    } else {
                        if cp < 0x11435 {
                            if cp < 0x113B8 {
                                (0x11347 <= cp && cp <= 0x11348)
                                    || (0x1134B <= cp && cp <= 0x1134D)
                                    || cp == 0x11357
                                    || (0x11362 <= cp && cp <= 0x11363)
                                    || (0x11366 <= cp && cp <= 0x1136C)
                                    || (0x11370 <= cp && cp <= 0x11374)
                            } else {
                                if cp < 0x113C7 {
                                    (0x113B8 <= cp && cp <= 0x113C0)
                                        || cp == 0x113C2
                                        || cp == 0x113C5
                                } else {
                                    (0x113C7 <= cp && cp <= 0x113CA)
                                        || (0x113CC <= cp && cp <= 0x113D0)
                                        || cp == 0x113D2
                                        || (0x113E1 <= cp && cp <= 0x113E2)
                                }
                            }
                        } else {
                            if cp < 0x115B8 {
                                (0x11435 <= cp && cp <= 0x11446)
                                    || (0x11450 <= cp && cp <= 0x11459)
                                    || cp == 0x1145E
                                    || (0x114B0 <= cp && cp <= 0x114C3)
                                    || (0x114D0 <= cp && cp <= 0x114D9)
                                    || (0x115AF <= cp && cp <= 0x115B5)
                            } else {
                                if cp < 0x11650 {
                                    (0x115B8 <= cp && cp <= 0x115C0)
                                        || (0x115DC <= cp && cp <= 0x115DD)
                                        || (0x11630 <= cp && cp <= 0x11640)
                                } else {
                                    (0x11650 <= cp && cp <= 0x11659)
                                        || (0x116AB <= cp && cp <= 0x116B7)
                                        || (0x116C0 <= cp && cp <= 0x116C9)
                                        || (0x116D0 <= cp && cp <= 0x116E3)
                                }
                            }
                        }
                    }
                }
            } else {
                if cp < 0x16B50 {
                    if cp < 0x11CA9 {
                        if cp < 0x119E4 {
                            if cp < 0x1193B {
                                (0x1171D <= cp && cp <= 0x1172B)
                                    || (0x11730 <= cp && cp <= 0x11739)
                                    || (0x1182C <= cp && cp <= 0x1183A)
                                    || (0x118E0 <= cp && cp <= 0x118E9)
                                    || (0x11930 <= cp && cp <= 0x11935)
                                    || (0x11937 <= cp && cp <= 0x11938)
                            } else {
                                (0x1193B <= cp && cp <= 0x1193E)
                                    || cp == 0x11940
                                    || (0x11942 <= cp && cp <= 0x11943)
                                    || (0x11950 <= cp && cp <= 0x11959)
                                    || (0x119D1 <= cp && cp <= 0x119D7)
                                    || (0x119DA <= cp && cp <= 0x119E0)
                            }
                        } else {
                            if cp < 0x11A8A {
                                cp == 0x119E4
                                    || (0x11A01 <= cp && cp <= 0x11A0A)
                                    || (0x11A33 <= cp && cp <= 0x11A39)
                                    || (0x11A3B <= cp && cp <= 0x11A3E)
                                    || cp == 0x11A47
                                    || (0x11A51 <= cp && cp <= 0x11A5B)
                            } else {
                                if cp < 0x11C2F {
                                    (0x11A8A <= cp && cp <= 0x11A99)
                                        || (0x11B60 <= cp && cp <= 0x11B67)
                                        || (0x11BF0 <= cp && cp <= 0x11BF9)
                                } else {
                                    (0x11C2F <= cp && cp <= 0x11C36)
                                        || (0x11C38 <= cp && cp <= 0x11C3F)
                                        || (0x11C50 <= cp && cp <= 0x11C59)
                                        || (0x11C92 <= cp && cp <= 0x11CA7)
                                }
                            }
                        }
                    } else {
                        if cp < 0x11EF3 {
                            if cp < 0x11D50 {
                                (0x11CA9 <= cp && cp <= 0x11CB6)
                                    || (0x11D31 <= cp && cp <= 0x11D36)
                                    || cp == 0x11D3A
                                    || (0x11D3C <= cp && cp <= 0x11D3D)
                                    || (0x11D3F <= cp && cp <= 0x11D45)
                                    || cp == 0x11D47
                            } else {
                                if cp < 0x11D93 {
                                    (0x11D50 <= cp && cp <= 0x11D59)
                                        || (0x11D8A <= cp && cp <= 0x11D8E)
                                        || (0x11D90 <= cp && cp <= 0x11D91)
                                } else {
                                    (0x11D93 <= cp && cp <= 0x11D97)
                                        || (0x11DA0 <= cp && cp <= 0x11DA9)
                                        || (0x11DE0 <= cp && cp <= 0x11DE9)
                                        || cp == 0x11DF0
                                }
                            }
                        } else {
                            if cp < 0x13440 {
                                (0x11EF3 <= cp && cp <= 0x11EF6)
                                    || (0x11F00 <= cp && cp <= 0x11F01)
                                    || cp == 0x11F03
                                    || (0x11F34 <= cp && cp <= 0x11F3A)
                                    || (0x11F3E <= cp && cp <= 0x11F42)
                                    || (0x11F50 <= cp && cp <= 0x11F5A)
                            } else {
                                if cp < 0x16A60 {
                                    cp == 0x13440
                                        || (0x13447 <= cp && cp <= 0x13455)
                                        || (0x1611E <= cp && cp <= 0x16139)
                                } else {
                                    (0x16A60 <= cp && cp <= 0x16A69)
                                        || (0x16AC0 <= cp && cp <= 0x16AC9)
                                        || (0x16AF0 <= cp && cp <= 0x16AF4)
                                        || (0x16B30 <= cp && cp <= 0x16B36)
                                }
                            }
                        }
                    }
                } else {
                    if cp < 0x1DA75 {
                        if cp < 0x1D165 {
                            if cp < 0x16FF0 {
                                (0x16B50 <= cp && cp <= 0x16B59)
                                    || (0x16D70 <= cp && cp <= 0x16D79)
                                    || cp == 0x16F4F
                                    || (0x16F51 <= cp && cp <= 0x16F87)
                                    || (0x16F8F <= cp && cp <= 0x16F92)
                                    || cp == 0x16FE4
                            } else {
                                (0x16FF0 <= cp && cp <= 0x16FF1)
                                    || (0x1BC9D <= cp && cp <= 0x1BC9E)
                                    || (0x1CCF0 <= cp && cp <= 0x1CCF9)
                                    || (0x1CF00 <= cp && cp <= 0x1CF2D)
                                    || (0x1CF30 <= cp && cp <= 0x1CF46)
                                    || (0x1D127 <= cp && cp <= 0x1D128)
                            }
                        } else {
                            if cp < 0x1D250 {
                                (0x1D165 <= cp && cp <= 0x1D169)
                                    || (0x1D16D <= cp && cp <= 0x1D172)
                                    || (0x1D17B <= cp && cp <= 0x1D182)
                                    || (0x1D185 <= cp && cp <= 0x1D18B)
                                    || (0x1D1AA <= cp && cp <= 0x1D1AD)
                                    || (0x1D242 <= cp && cp <= 0x1D244)
                            } else {
                                if cp < 0x1D280 {
                                    (0x1D250 <= cp && cp <= 0x1D252)
                                        || (0x1D25B <= cp && cp <= 0x1D25C)
                                        || cp == 0x1D25F
                                } else {
                                    (0x1D280 <= cp && cp <= 0x1D281)
                                        || (0x1D7CE <= cp && cp <= 0x1D7FF)
                                        || (0x1DA00 <= cp && cp <= 0x1DA36)
                                        || (0x1DA3B <= cp && cp <= 0x1DA6C)
                                }
                            }
                        }
                    } else {
                        if cp < 0x1E2EC {
                            if cp < 0x1E01B {
                                cp == 0x1DA75
                                    || cp == 0x1DA84
                                    || (0x1DA9B <= cp && cp <= 0x1DA9F)
                                    || (0x1DAA1 <= cp && cp <= 0x1DAAF)
                                    || (0x1E000 <= cp && cp <= 0x1E006)
                                    || (0x1E008 <= cp && cp <= 0x1E018)
                            } else {
                                if cp < 0x1E08F {
                                    (0x1E01B <= cp && cp <= 0x1E021)
                                        || (0x1E023 <= cp && cp <= 0x1E024)
                                        || (0x1E026 <= cp && cp <= 0x1E02A)
                                } else {
                                    cp == 0x1E08F
                                        || (0x1E130 <= cp && cp <= 0x1E136)
                                        || (0x1E140 <= cp && cp <= 0x1E149)
                                        || cp == 0x1E2AE
                                }
                            }
                        } else {
                            if cp < 0x1E6EE {
                                (0x1E2EC <= cp && cp <= 0x1E2F9)
                                    || (0x1E4EC <= cp && cp <= 0x1E4F9)
                                    || (0x1E5EE <= cp && cp <= 0x1E5EF)
                                    || (0x1E5F1 <= cp && cp <= 0x1E5FA)
                                    || cp == 0x1E6E3
                                    || cp == 0x1E6E6
                            } else {
                                if cp < 0x1E944 {
                                    (0x1E6EE <= cp && cp <= 0x1E6EF)
                                        || cp == 0x1E6F5
                                        || (0x1E8D0 <= cp && cp <= 0x1E8D6)
                                } else {
                                    (0x1E944 <= cp && cp <= 0x1E94A)
                                        || (0x1E950 <= cp && cp <= 0x1E959)
                                        || (0x1FBF0 <= cp && cp <= 0x1FBF9)
                                        || (0xE0100 <= cp && cp <= 0xE01EF)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Whether the character has the Unicode property XID\_Start.
pub fn is_xid_start(ch: char) -> (result: bool)
    ensures result == spec_is_xid_start(ch),
{
    if ch.is_ascii() {
        proof {
            proofs::lemma_ascii_start(ch);
        }
        return ASCII_START & (1 << ch as u128) != 0;
    }
    proof {
        proofs::lemma_lookup_start(ch);
    }
    let chunk = *TRIE_START
        .0
        .get(ch as usize / 8 / CHUNK)
        .unwrap_or(&TRIE_START.0[ZERO_START]);
    let offset = LEAF_START + chunk as usize * CHUNK / 2 + ch as usize / 8 % CHUNK;
    unsafe { LEAF.0.get_unchecked(offset) }.wrapping_shr(ch as u32 % 8) & 1 != 0
}

/// Whether the character has the Unicode property XID\_Continue.
pub fn is_xid_continue(ch: char) -> (result: bool)
    ensures
        result == spec_is_xid_continue(ch),
{
    if ch.is_ascii() {
        proof {
            proofs::lemma_ascii_continue(ch);
        }
        return ASCII_CONTINUE & (1 << ch as u128) != 0;
    }
    proof {
        proofs::lemma_lookup_continue(ch);
    }
    let chunk = *TRIE_CONTINUE
        .0
        .get(ch as usize / 8 / CHUNK)
        .unwrap_or(&TRIE_CONTINUE.0[ZERO_CONTINUE]);
    let offset = LEAF_CONTINUE + chunk as usize * CHUNK / 2 + ch as usize / 8 % CHUNK;
    unsafe { LEAF.0.get_unchecked(offset) }.wrapping_shr(ch as u32 % 8) & 1 != 0
}

} // verus!
