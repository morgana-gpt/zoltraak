use bitz_cli::{
    ProjectBigIntToField,
    end_to_end::{CircuitProofSystem, CircuitStatement, Error},
};
use circuit::{
    Circuit,
    p256::{VERIFY_DIGEST_INPUT_BITS, verify_digest_circuit},
};
use num_bigint::{BigInt, BigUint};
use pcs::SecurityLevel;
use std::time::Instant;

#[derive(Clone)]
struct Verify(Vec<u8>);
fn bits(bytes: &[u8]) -> impl Iterator<Item = bool> + '_ {
    bytes
        .iter()
        .rev()
        .flat_map(|x| (0..8).map(move |b| x >> b & 1 == 1))
}
fn public(x: &[u8]) -> impl Iterator<Item = bool> + '_ {
    // EIP-7951 wire order is digest,r,s,x,y. The standalone circuit uses digest,x,y,r,s.
    [0usize, 3, 4, 1, 2]
        .into_iter()
        .flat_map(move |i| bits(&x[32 * i..][..32]))
}
impl Verify {
    fn inputs(&self) -> Vec<bool> {
        let order = BigUint::parse_bytes(
            b"ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551",
            16,
        )
        .unwrap();
        let mut out = Vec::with_capacity(self.input_bits());
        for msg in self.0.chunks_exact(160) {
            out.extend(public(msg));
            for scalar in msg[32..96].chunks_exact(32) {
                let inv = BigUint::from_bytes_be(scalar).modinv(&order).unwrap();
                out.extend((0..256).map(|i| inv.bit(i)));
            }
        }
        out
    }
}
impl CircuitStatement for Verify {
    fn domain(&self) -> &'static [u8] {
        b"standalone-p256-prehash-v1"
    }
    fn public_bytes(&self) -> Vec<u8> {
        self.0.clone()
    }
    fn input_bits(&self) -> usize {
        self.0.len() / 160 * VERIFY_DIGEST_INPUT_BITS
    }
    fn synthesize<C: Circuit>(&self, cs: &mut C, inputs: &[C::Bool]) -> Result<(), Error> {
        assert_eq!(inputs.len(), self.input_bits());
        for (row, msg) in inputs
            .chunks_exact(VERIFY_DIGEST_INPUT_BITS)
            .zip(self.0.chunks_exact(160))
        {
            // Use the CLI's per-bit public input convention, keeping both auxiliary inverses private.
            for (wire, want) in row.iter().zip(public(msg)) {
                let x = cs.bitz::<1>(wire.clone());
                let scalar = |v: u32| C::Z::<1>::from(C::Coefficient::<1>::from(v));
                cs.assert_r1c::<1>(scalar(1), x, scalar(want.into()));
            }
            verify_digest_circuit(
                cs,
                row.try_into()
                    .map_err(|_| Error::Input("p256 input length"))?,
            );
        }
        Ok(())
    }
}
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}
fn main() {
    std::thread::Builder::new()
        .stack_size(128 << 20)
        .spawn(run)
        .unwrap()
        .join()
        .unwrap();
}
fn run() {
    let mut args = std::env::args().skip(1);
    let bytes = std::fs::read(args.next().unwrap()).unwrap();
    let trials: usize = args.next().unwrap().parse().unwrap();
    let level = if std::env::var_os("BITS128").is_some() {
        SecurityLevel::Bits128
    } else {
        SecurityLevel::Bits100
    };
    for arg in args {
        let n: usize = arg.parse().unwrap();
        let v = Verify(bytes[..160 * n].to_vec());
        let t = Instant::now();
        let system = CircuitProofSystem::<_, field::DynField, BigInt, ProjectBigIntToField>::new(
            v.clone(),
            level,
        )
        .unwrap();
        eprintln!("size={n} setup_ms={:.4} {:?}", ms(t), system.stats());
        for trial in 0..=trials {
            let full = Instant::now();
            let w = system.witness(&v.inputs()).unwrap();
            let wg = ms(full);
            let t = Instant::now();
            let c = system.commit(&w).unwrap();
            let commit = ms(t);
            let proof = system.prove(w, c).unwrap();
            let p = ms(t);
            let t = Instant::now();
            system.verify(&proof).unwrap();
            let verify = ms(t);
            println!(
                "bitz,{n},{trial},{wg:.6},{commit:.6},{p:.6},{verify:.6},{:.6}",
                ms(full)
            );
        }
    }
}
