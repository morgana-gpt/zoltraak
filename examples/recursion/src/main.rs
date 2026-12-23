//! One timed leaf plus the root over that leaf and the other staged children.
//! Trial zero is a warm-up. Every generated proof is verified outside the timer.
use rcs::programs::aggregate::{AggregateProgram, Claim, NodeProof};
use recursion::{Part, application, fixture, witness};
use std::{error::Error, time::Instant};

#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;

fn component_stats(
    app: &AggregateProgram,
    w: &recursion::Witness,
    st: &rcs::Statement,
    h: &rcs::verifier::Header,
) {
    let rate = st.log_inv_rate;
    eprintln!("log_inv_rate id calls frame_words tiled_words left_slots right_slots");
    for (i, c) in app.verifier.program().components.iter().enumerate() {
        let slots = c.slots;
        let count = st.counts[i];
        if count == 0 {
            continue;
        }
        let frame = w.prepared.execution_frames[i]
            .first()
            .or_else(|| w.prepared.fold_frames[i].first());
        let width = frame.map_or_else(|| w.affine.components[i].stride.witness, Vec::len);
        let used = h
            .tiles
            .iter()
            .filter(|t| t.component as usize == i)
            .map(|t| {
                let bit = c
                    .boolean_words
                    .map_or(c.view == rcs::verifier::View::Bit, |b| {
                        t.local.offset < u64::from(b) * 64
                    });
                1usize << (t.instance_bits + t.local.free_bits - 6 * u8::from(bit))
            })
            .sum::<usize>();
        eprintln!(
            "{rate} {i} {count} {width} {used} {} {}",
            slots[0], slots[1]
        );
    }
}

// Replay only the fold prover on the same verified leaves used by the root.
// Reducing the children and checking the root are outside this timer.
fn fold_stats<'a>(
    app: &AggregateProgram,
    claims: &[Claim],
    leaves: impl Iterator<Item = &'a NodeProof>,
    root: &NodeProof,
) -> rcs::Result<()> {
    let key = &app.verifier;
    let children = leaves
        .map(|leaf| {
            Ok(rcs::verifier::FoldChild {
                inherited: key.empty_matrix_pair()?,
                fresh: key.child_obligations(&leaf.statement, &leaf.header, &leaf.proof)?,
            })
        })
        .collect::<rcs::Result<Vec<_>>>()?;
    let expected = app.verify(claims, root)?;
    let mut times = Vec::new();
    for _ in 0..9 {
        let start = Instant::now();
        let proof = key.prove_child_fold(&children)?;
        times.push(start.elapsed());
        assert_eq!(key.fold_children(&children, &proof)?, expected);
    }
    times.sort_unstable();
    eprintln!(
        "median_fold_prover_ms={:.3}",
        times[times.len() / 2].as_secs_f64() * 1e3
    );
    Ok(())
}

fn measure(
    app: &AggregateProgram,
    claims: &[Claim],
    parts: &[Part<'_>],
    rate: u32,
    minimum: u8,
    trial: Option<usize>,
) -> rcs::Result<(NodeProof, f64)> {
    let start = Instant::now();
    let w = witness(app, claims, parts)?;
    let generated = Instant::now();
    let (st, mut h, words) = app.pack_prepared(claims, &w.prepared, w.images(), rate)?;
    h.word_bits = h.word_bits.max(minimum);
    if trial == Some(0) && std::env::var_os("RECURSION_STATS").is_some() {
        component_stats(app, &w, &st, &h);
    }
    let packed = Instant::now();
    let len = words.len();
    let node = app.prove_packed(st, h, words, w.images())?;
    drop(w);
    let proved = Instant::now();
    app.verify(claims, &node)?;
    let verified = Instant::now();
    let ms = |a: Instant, b: Instant| b.duration_since(a).as_secs_f64() * 1000.;
    let total = ms(start, proved);
    if let Some(t) = trial {
        let kind = if rate == 2 { "leaf" } else { "root" };
        println!(
            "{t},{kind},{},{},{len},{},{},{},{:.3},{:.3},{:.3},{total:.3},{:.3}",
            claims.len(),
            node.header.word_bits,
            node.header.tiles.len(),
            node.statement.counts[rcs::programs::ranges::PERM],
            node.proof.len(),
            ms(start, generated),
            ms(generated, packed),
            ms(packed, proved),
            ms(proved, verified)
        );
    }
    Ok((node, total))
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let settings = args
        .by_ref()
        .take(6)
        .map(|v| v.parse())
        .collect::<Result<Vec<usize>, _>>()?;
    let records_file = args.next();
    let [threads, size, fanout, trials, leaf_bits, root_bits] = settings[..] else {
        return Err("expected THREADS LEAF_ROWS FANOUT TRIALS MIN_LEAF_WORD_BITS MIN_ROOT_WORD_BITS [SIGNERS]".into());
    };
    if threads == 0 || size < 2 || fanout < 2 || trials == 0 {
        return Err("require positive threads and trials, leaf rows and fanout >= 2".into());
    }
    if args.next().is_some() || leaf_bits > 30 || root_bits > 30 {
        return Err("expected at most one signer file and widths <= 30".into());
    }
    let minimum = u8::try_from(leaf_bits)?;
    let root_bits = u8::try_from(root_bits)?;
    parallel::set_num_threads(threads);
    parallel::init();
    #[cfg(feature = "tracing-subscriber")]
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
        .init();
    let app = application()?;
    let count = size.checked_mul(fanout).ok_or("benchmark size overflow")?;
    let records = if let Some(path) = records_file {
        let mut rows = fixture::signers(path.as_ref())?;
        if rows.len() < count {
            return Err("not enough signer records".into());
        }
        rows.truncate(count);
        // Match the canonical within-leaf order of the historical driver.
        for leaf in rows.chunks_mut(size) {
            leaf.sort_by_key(|(c, _)| {
                (
                    lean_xmss::LeanXmssPublicKey::from_bytes(&c.public_key),
                    c.message,
                )
            });
        }
        rows
    } else {
        fixture::batch_from(0, count)
    };
    let claims: Vec<_> = records.iter().map(|(c, _)| c.words()).collect();
    let signatures: Vec<_> = records.iter().map(|(_, s)| Part::Signature(s)).collect();
    let mut staged = Vec::new();
    let p = app.verifier.program();
    eprintln!(
        "threads={threads} fanout={fanout} components={} tensor={} input_bits={} output_bits={}",
        p.components.len(),
        p.tensor.len(),
        p.input_bits,
        p.output_bits
    );
    for i in 1..fanout {
        let r = i * size..(i + 1) * size;
        staged.push(measure(&app, &claims[r.clone()], &signatures[r], 2, minimum, None)?.0);
    }
    println!(
        "trial,kind,rows,bits,words,tiles,keccaks,bytes,witness_ms,pack_ms,prove_ms,total_ms,verify_ms"
    );
    let mut totals = Vec::new();
    for trial in 0..=trials {
        let (first, leaf) = measure(
            &app,
            &claims[..size],
            &signatures[..size],
            2,
            minimum,
            Some(trial),
        )?;
        let children = std::iter::once(&first)
            .chain(&staged)
            .map(Part::Proof)
            .collect::<Vec<_>>();
        let (node, root) = measure(&app, &claims, &children, 1, root_bits, Some(trial))?;
        if trial == 0 && std::env::var_os("RECURSION_STATS").is_some() {
            fold_stats(&app, &claims, std::iter::once(&first).chain(&staged), &node)?;
        }
        if trial > 0 {
            totals.push(leaf + root);
        }
    }
    totals.sort_by(f64::total_cmp);
    let median = (totals[(trials - 1) / 2] + totals[trials / 2]) / 2.;
    eprintln!("median_leaf_plus_root_ms={median:.3}");
    Ok(())
}
