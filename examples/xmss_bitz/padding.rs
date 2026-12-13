//! Paired GKR timings with the same full domain, witness and transcript.
mod data;
#[path = "../support/profile.rs"]
mod profile;
use zoltraak_bitz::{Workspace, mul};

#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;

fn main() {
    assert_eq!(std::env::var("RAYON_NUM_THREADS").as_deref(), Ok("1"));
    let mut rng = data::Random(0xab264567993015fb);
    println!("calls,domain,dense_gkr_ms,skipping_gkr_ms");
    for live in [511usize, 512, 513, 778, 779, 1023, 1024, 1025, 1537, 2049] {
        let n = live.next_power_of_two();
        let mut times = [vec![], vec![]];
        for pass in 0..16 {
            let mut w = vec![0; 16 * n];
            for i in 0..live {
                for (j, x) in rng.product().into_iter().enumerate() {
                    w[j * n + i] = x;
                }
            }
            let mut run = |arm: usize| {
                let profile = profile::Profile::default();
                let guard = tracing::subscriber::set_default(profile.clone());
                let result = mul::prove_padded(
                    &mut Workspace::default(),
                    &[pass; 32],
                    &w,
                    if arm == 0 { n } else { live },
                )
                .unwrap();
                drop(guard);
                let span = &profile.report()["Prove GKR"];
                assert_eq!(span[0], 1);
                if pass != 0 {
                    times[arm].push(span[1].as_f64().unwrap());
                }
                result
            };
            let first = usize::from(pass % 2);
            let a = run(first);
            let b = run(first ^ 1);
            assert!(a == b, "dense and skipping transcripts differ for {live}");
            assert_eq!(
                mul::verify(&[pass; 32], n.ilog2() as usize, &a.0).as_ref(),
                Some(&a.1)
            );
        }
        for t in &mut times {
            t.sort_by(f64::total_cmp);
        }
        println!("{live},{n},{:.5},{:.5}", times[0][7], times[1][7]);
    }
}
