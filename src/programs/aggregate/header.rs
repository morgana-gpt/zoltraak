//! Canonical statement/header bytes for a guessed child. Producers link
//! consecutive words (bytes in the unaligned tile suffix) by their semantic
//! positions. The sponge can only traverse them in serialization order.
#[path = "header/descriptor.rs"]
mod descriptor;
#[cfg(feature = "prover")]
use super::field::Kernel;
use super::field::{Assembly, Definition};
use super::{
    child,
    field::{Builder, Expr, port, wires},
    fold::Layout,
    sponge,
};
use crate::{E, description::WordSource};
use WordSource::Constant as C;
const ROOT: usize = sponge::END;
const TILE: usize = ROOT + 1;
const EIGHT_TILES: usize = TILE + 1;
const IDLE_SINK: usize = EIGHT_TILES + 1;
const PACK: usize = IDLE_SINK + 1;
pub(super) const END: usize = PACK + 1;
pub(super) use crate::programs::ranges::BOUNDARY;
use crate::programs::ranges::{HASH, ROW_STRIDE, ROWS, WORD};
const BYTE: u64 = u64::from_le_bytes(*b"RCShbyte");
const IDLE: u64 = u64::from_le_bytes(*b"RCShidle");
const WALK: u64 = u64::from_le_bytes(*b"RCShtile");

pub(super) const COUNT: u64 = u64::from_le_bytes(*b"RCSpop01");
pub(super) const DESCRIPTOR: u64 = u64::from_le_bytes(*b"RCStile1");

pub(super) const SHAPE: u64 = u64::from_le_bytes(*b"RCSsize1");
const BEGIN: u64 = 1 << 48;
const COUNTS: u64 = 2 << 48;
const FIXED: u64 = 3 << 48;

const HEAD: u64 = 5 << 48;
const TILES: u64 = 6 << 48;
const LAST: u64 = 7 << 48;
const B_PAD: u64 = 8 << 48;
const W_PAD: u64 = 9 << 48;
fn expr_token(section: u64, index: &WordSource, offset: u64) -> Expr {
    Expr::word(index)
        .scale(E::new(ROW_STRIDE, 0))
        .add(&Expr::lit(E::new(section | offset, 0)))
}
fn token(b: &mut Builder, section: u64, index: &WordSource, offset: u64) -> WordSource {
    b.base(expr_token(section, index, offset))
}
fn mask(b: &mut Builder, flag: &Expr, v: &WordSource) -> WordSource {
    let v = b.mul(flag.clone(), Expr::word(v));
    b.base(v)
}
fn send(
    b: &mut Builder,
    family: u64,
    child: &WordSource,
    from: WordSource,
    to: WordSource,
    val: WordSource,
    flag: Option<&Expr>,
) {
    let values = [child.clone(), from, to, val];
    let tuple = if let Some(f) = flag {
        let t = b.base(
            f.clone()
                .scale(E::new(family ^ IDLE, 0))
                .add(&Expr::lit(E::new(IDLE, 0))),
        );
        std::iter::once(t)
            .chain(values.iter().map(|v| mask(b, f, v)))
            .collect()
    } else {
        port(family, &[&values])
    };
    b.left.push(tuple);
}
fn receive(
    b: &mut Builder,
    family: u64,
    child: &WordSource,
    from: WordSource,
    to: WordSource,
    val: WordSource,
) {
    b.right
        .push(port(family, &[&[child.clone(), from, to, val]]));
}
fn bytes(b: &mut Builder, w: &WordSource, n: usize) -> Vec<WordSource> {
    let bits = b.bits(w, 8 * n);
    bits.chunks_exact(8)
        .map(|v| {
            b.base(v.iter().enumerate().fold(Expr::default(), |acc, (i, x)| {
                acc.add(&x.clone().scale(E::new(1 << i, 0)))
            }))
        })
        .collect()
}
fn data_edges(
    b: &mut Builder,
    family: u64,
    child: &WordSource,
    section: u64,
    index: &WordSource,
    data: &[WordSource],
    end: WordSource,
) {
    let mut prev = token(b, section, index, 0);
    for (j, v) in data.iter().enumerate() {
        let next = if j + 1 == data.len() {
            end.clone()
        } else {
            token(b, section, index, (j + 1) as u64)
        };
        send(b, family, child, prev, next.clone(), v.clone(), None);
        prev = next;
    }
}
fn root(l: Layout, min_y: usize, rate: usize) -> Definition {
    let public = if super::DIRECT {
        1
    } else {
        5 + 2 * (l.tensor() + 24)
    };
    let mut b = Builder::new(public + 1, 0);
    let w = wires(0, public + 1);
    let id = &w[0];
    let n = &w[1];
    b.right.push(port(child::PUBLIC, &[&w]));
    // used counts, D, y, descriptor count, zero words after the delimited
    // suffix, the 4-word header digest, then the fixed per-component counts.
    let a = b.advice(9 + l.components);
    let used = &a[0];
    let d = &a[1];
    let y = &a[2];
    let nt = &a[3];
    let padding = &a[4];
    let digest = &a[5..9];
    let counts = &a[9..];
    let ub = b.bits(
        used,
        leanvm_verifier::multilinear::log2_ceil((l.components + 1) as u64),
    );
    let uu = b.eq_table(&ub);
    b.zero(
        uu[l.components + 1..]
            .iter()
            .fold(Expr::default(), |v, x| v.add(x)),
    );
    let mut last_count = Expr::default();
    send(
        &mut b,
        WORD,
        id,
        C(BEGIN),
        C(BEGIN + 1),
        C(u64::from_le_bytes(*b"RCSST016")),
        None,
    );
    send(
        &mut b,
        WORD,
        id,
        C(BEGIN + 1),
        C(COUNTS),
        used.clone(),
        None,
    );
    for (i, c) in counts.iter().enumerate() {
        let live = uu[i + 1..].iter().fold(Expr::default(), |v, x| v.add(x));
        let v = b.mul(live.clone().plus_one(), Expr::word(c));
        b.zero(v);
        last_count = last_count.add(&b.mul(uu[i + 1].clone(), Expr::word(c)));
        send(
            &mut b,
            WORD,
            id,
            C(COUNTS | ((i as u64) << 16)),
            C(COUNTS | (((i + 1) as u64) << 16)),
            c.clone(),
            Some(&live),
        );
        b.left.push(port(
            COUNT,
            &[&[id.clone(), C(i as u64), c.clone(), y.clone()]],
        ));
    }
    b.nonzero(last_count);
    let loc = token(&mut b, COUNTS, used, 0);
    if super::DIRECT {
        // A standalone statement has exactly n XMSS calls and no entry row.
        send(&mut b, WORD, id, loc, C(ROWS), n.clone(), None);
    } else {
        let left_len = b.increment(n);
        send(&mut b, WORD, id, loc, C(FIXED), left_len, None);
        let mut fixed = vec![C(public as u64 + 2), C(0), C(super::ENTRY.into())];
        fixed.extend_from_slice(&w[1..]);
        data_edges(&mut b, WORD, id, FIXED, &C(0), &fixed, C(ROWS));
    }
    let end_rows = token(&mut b, ROWS, n, 0);
    send(&mut b, WORD, id, end_rows, C(LAST), C(0), None); // empty right side
    send(&mut b, WORD, id, C(LAST), C(HEAD), C(rate as u64), None);
    b.left.push(port(BOUNDARY, &[&[id.clone(), C(0)], &w[1..]]));
    let db = b.bits(d, 5);
    let dy = b.bits(y, 5);
    let dd = b.eq_table(&db);
    let yy = b.eq_table(&dy);
    let min = leanvm_verifier::MIN_STACKED_LOG;
    let max = leanvm_verifier::MAX_STACKED_LOG;
    b.zero(dd[max + 1..].iter().fold(Expr::default(), |v, x| v.add(x)));
    b.zero(
        yy[..min_y]
            .iter()
            .chain(&yy[24 + 1..])
            .fold(Expr::default(), |v, x| v.add(x)),
    );
    let stack = b.base(dd.iter().enumerate().fold(Expr::default(), |v, (i, x)| {
        v.add(&x.clone().scale(E::new(min.max(i) as u64, 0)))
    }));
    b.left.push(port(
        sponge::HEADER,
        &[
            &[
                id.clone(),
                counts[crate::programs::ranges::PERM].clone(),
                stack,
            ],
            digest,
        ],
    ));
    b.left.push(port(
        SHAPE,
        &[&[id.clone(), d.clone(), y.clone(), nt.clone()]],
    ));
    b.left.push(port(
        super::common::SIZE,
        &[&[
            id.clone(),
            d.clone(),
            y.clone(),
            counts[crate::programs::ranges::PERM].clone(),
        ]],
    ));
    let mut prefix = crate::verifier::shape::HEADER_DOMAIN
        .iter()
        .map(|&v| C(v.into()))
        .collect::<Vec<_>>();
    prefix.extend([d.clone(), y.clone()]);
    // Serialize the 32-bit tile count in its canonical eight-byte slot.
    let octets = bytes(&mut b, nt, 4);
    prefix.extend(octets);
    prefix.extend(vec![C(0); 4]);
    data_edges(&mut b, BYTE, id, HEAD, &C(0), &prefix, C(TILES));
    b.left
        .push(port(WALK, &[&[id.clone(), C(0), d.clone(), y.clone()]]));
    b.right.push(port(
        WALK,
        &[&[id.clone(), nt.clone(), d.clone(), y.clone()]],
    ));
    let end_tiles = token(&mut b, TILES, nt, 0);
    send(&mut b, BYTE, id, end_tiles, C(B_PAD), C(1), None);
    let low = b.bits(nt, 32);
    let residues = b.eq_table(&low[..3]);
    let pad = |tiles| {
        (8 - (crate::verifier::shape::HEADER_DOMAIN.len() + 11 + descriptor::BYTES * tiles) % 8) % 8
    };
    let byte_count: Vec<_> = (0..8)
        .map(|n| {
            residues
                .iter()
                .enumerate()
                .filter(|(tiles, _)| pad(*tiles) == n)
                .fold(Expr::default(), |value, (_, flag)| value.add(flag))
        })
        .collect();
    let pb = b.base(
        byte_count
            .iter()
            .enumerate()
            .fold(Expr::default(), |value, (n, flag)| {
                value.add(&flag.clone().scale(E::new(n as u64, 0)))
            }),
    );
    for j in 0..7 {
        let flag = byte_count[j + 1..]
            .iter()
            .fold(Expr::default(), |v, x| v.add(x));
        send(
            &mut b,
            BYTE,
            id,
            C(B_PAD | j as u64),
            C(B_PAD | (j + 1) as u64),
            C(0),
            Some(&flag),
        );
    }
    let wb = b.bits(padding, 5);
    let wx = b.eq_table(&wb);
    b.zero(wx[17..].iter().fold(Expr::default(), |v, x| v.add(x)));
    let end_bytes = b.base(Expr::word(&pb).add(&Expr::lit(E::new(B_PAD, 0))));
    for j in 0..16 {
        let live = wx[j + 1..].iter().fold(Expr::default(), |v, x| v.add(x));
        let prev = if j == 0 {
            end_bytes.clone()
        } else {
            C(W_PAD | j as u64)
        };
        send(
            &mut b,
            WORD,
            id,
            prev,
            C(W_PAD | (j + 1) as u64),
            C(0),
            Some(&live),
        );
    }
    let pn = Expr::word(padding).add(&Expr::lit(E::new(W_PAD, 0)));
    let delta = b.mul(wx[0].clone(), pn.clone().add(&Expr::word(&end_bytes)));
    let last = b.base(pn.add(&delta));
    b.left.push(port(
        HASH,
        &[&[id.clone(), C(0), C(BEGIN)], &vec![C(0); 25]],
    ));
    b.right.push(port(
        HASH,
        &[&[id.clone(), C(1), last], digest, &vec![C(0); 21]],
    ));
    b.finish(None, vec![])
}
fn pack() -> Definition {
    let mut b = Builder::new(18, 0);
    let w = wires(0, 18); // child, 9 cursors, 8 bytes
    let mut v = Expr::default();
    for j in 0..8 {
        receive(
            &mut b,
            BYTE,
            &w[0],
            w[1 + j].clone(),
            w[2 + j].clone(),
            w[10 + j].clone(),
        );
        v = v.add(&Expr::word(&w[10 + j]).scale(E::new(1u64 << (8 * j), 0)));
    }
    let v = b.base(v);
    send(&mut b, WORD, &w[0], w[1].clone(), w[9].clone(), v, None);
    b.finish(None, vec![])
}
#[cfg(feature = "prover")]
struct EdgeSource {
    id: usize,
    kernel: Kernel,
}
pub(super) struct Heading {
    #[cfg(feature = "prover")]
    root: EdgeSource,

    #[cfg(feature = "prover")]
    descriptors: [Kernel; 2],
    #[cfg(feature = "prover")]
    pack: EdgeSource,
}
impl Heading {
    pub fn build(p: &mut Assembly, l: Layout, min_y: usize, rate: usize) -> crate::Result<Self> {
        assert_eq!(p.len(), ROOT);

        let root = p.add("header.root", root(l, min_y, rate));

        let descriptors = [1, descriptor::BATCH].map(|n| {
            p.add(
                if n == 1 {
                    "header.descriptor"
                } else {
                    "header.descriptor_batch"
                },
                descriptor::component(n),
            )
        });
        // Only disabled optional root emissions send IDLE. Its sink can consume
        // any number of these and cannot match a real byte or word.
        p.idle(IDLE);
        let pack = p.add("header.pack", pack());

        #[cfg(feature = "prover")]
        let (root, pack) = (
            EdgeSource {
                id: ROOT,
                kernel: root,
            },
            EdgeSource {
                id: PACK,
                kernel: pack,
            },
        );
        #[cfg(not(feature = "prover"))]
        let _ = (root, descriptors, pack);
        Ok(Self {
            #[cfg(feature = "prover")]
            root,

            #[cfg(feature = "prover")]
            descriptors,
            #[cfg(feature = "prover")]
            pack,
        })
    }
}

#[cfg(feature = "prover")]
impl Heading {
    pub fn frames(
        &self,
        out: &mut [Vec<Vec<u64>>],
        ordinal: usize,
        node: &super::NodeProof,
    ) -> crate::Result<Vec<[u64; 35]>> {
        use crate::{Error, Result};
        use std::collections::BTreeMap;
        type Edges = BTreeMap<u64, (u64, u64)>;
        let st = &node.statement;
        let h = &node.header;
        let id = ordinal as u64;
        let used = st.counts.iter().rposition(|&v| v != 0).map_or(0, |i| i + 1);
        let byte_len = st.transcript_bytes().len()
            + crate::verifier::shape::HEADER_DOMAIN.len()
            + 10
            + descriptor::BYTES * h.tiles.len();
        let padded_words = (byte_len + 1).div_ceil(8);
        let zeroes = (17 - padded_words % 17) % 17;
        let digest = h.digest(st).words();
        let advice = [
            vec![
                used as u64,
                u64::from(h.word_bits),
                u64::from(h.instance_bits),
                h.tiles.len() as u64,
                zeroes as u64,
            ],
            digest.to_vec(),
            st.counts.iter().map(|&n| u64::from(n)).collect(),
        ]
        .concat();
        let mut words = Edges::new();
        let mut bytes = Edges::new();
        let emit = |source: &EdgeSource,
                    args: &[u64],
                    advice: &[u64],
                    words: &mut Edges,
                    bytes: &mut Edges,
                    out: &mut [Vec<Vec<u64>>]|
         -> Result<()> {
            let (frame, _) = source.kernel.run(args, advice, |_, _| unreachable!())?;
            for (p, physical) in source.kernel.messages(&frame) {
                let set = match p[0].evaluate(physical) {
                    WORD => &mut *words,
                    BYTE => &mut *bytes,
                    IDLE => {
                        out[IDLE_SINK].push(vec![0]);
                        continue;
                    }
                    _ => continue,
                };
                let from = p[2].evaluate(physical);
                let edge = (p[3].evaluate(physical), p[4].evaluate(physical));
                if set.insert(from, edge).is_some() {
                    return Err(Error::Statement("duplicate child serialization position"));
                }
            }
            frame.emit(source.id, out);
            Ok(())
        };
        emit(
            &self.root,
            &if super::DIRECT {
                vec![id, st.left.len() as u64]
            } else {
                [vec![id], st.left[0][2..].to_vec()].concat()
            },
            &advice,
            &mut words,
            &mut bytes,
            out,
        )?;
        // The affine range walk supplies these exact edges on the word bus.
        for (i, cell) in st.left[usize::from(!super::DIRECT)..].iter().enumerate() {
            let start = ROWS + (i as u64) * ROW_STRIDE;
            for (j, v) in std::iter::once(cell.len() as u64)
                .chain(cell.iter().copied())
                .enumerate()
            {
                let next = if j == cell.len() {
                    ROW_STRIDE
                } else {
                    j as u64 + 1
                };
                words.insert(start + j as u64, (start + next, v));
            }
        }
        let mut i = 0;
        while i < h.tiles.len() {
            let batch = h.tiles.len() - i >= descriptor::BATCH;
            let n = if batch { descriptor::BATCH } else { 1 };
            let args = [id, i as u64, h.word_bits.into(), h.instance_bits.into()]
                .into_iter()
                .chain(h.tiles[i..i + n].iter().flat_map(|t| {
                    [
                        t.component.into(),
                        t.instance_bits.into(),
                        t.local.free_bits.into(),
                        t.local.offset,
                        t.source_offset,
                    ]
                }))
                .collect::<Vec<_>>();
            let (f, values) =
                self.descriptors[usize::from(batch)].run(&args, &[], |_, _| unreachable!())?;
            for (edge, (begin, end)) in values.iter().zip(descriptor::edges(n)) {
                let from = descriptor::position(i, begin);
                let to = descriptor::position(i, end);
                let positions = if end - begin == 8 {
                    &mut words
                } else {
                    &mut bytes
                };
                positions.insert(from, (to, *edge));
            }
            f.emit(if batch { EIGHT_TILES } else { TILE }, out);
            i += n;
        }
        fn take<const N: usize>(
            edges: &mut Edges,
            cursor: &mut u64,
        ) -> Result<(Vec<u64>, Vec<u64>)> {
            let mut chain = vec![*cursor];
            let mut values = Vec::with_capacity(N);
            for _ in 0..N {
                let (next, value) = edges
                    .remove(cursor)
                    .ok_or(Error::Statement("incomplete child serialization block"))?;
                chain.push(next);
                values.push(value);
                *cursor = next;
            }
            Ok((chain, values))
        }
        let mut pos = HEAD;
        while !bytes.is_empty() {
            if let Some(&(next, _)) = words.get(&pos) {
                // Complete words from a batch already occupy this part of the stream.
                pos = next;
                continue;
            }
            let (chain, data) = take::<8>(&mut bytes, &mut pos)?;
            emit(
                &self.pack,
                &[vec![id], chain, data].concat(),
                &[],
                &mut words,
                &mut bytes,
                out,
            )?;
        }
        let mut pos = BEGIN;
        let mut blocks = Vec::with_capacity(words.len() / 17);
        while !words.is_empty() {
            let (chain, data) = take::<17>(&mut words, &mut pos)?;
            let mut block = [0; 35];
            block[..18].copy_from_slice(&chain);
            block[18..].copy_from_slice(&data);
            blocks.push(block);
        }
        Ok(blocks)
    }
}
