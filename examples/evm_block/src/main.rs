//! The block is a raw RLP file. The execution witness is a JSON object
//! with hex arrays named state, codes and headers. Older headers come first.
//! Supply parent and child hashes independently, including at verification.
use evm_block::{BlockProof, Key};
use std::{env, error::Error, fs};

#[cfg(feature = "proof")]
fn prove(
    parent: [u8; 32],
    child: [u8; 32],
    rlp: &str,
    preimages: &str,
    out: &str,
) -> Result<(), Box<dyn Error>> {
    use evm_block::{Input, decode_witness};
    use std::io::Write;
    let witness = decode_witness(&fs::read(preimages)?)?;
    let input = Input::from_rlp(&fs::read(rlp)?, witness)
        .map_err(|err| format!("invalid block RLP in {rlp:?} ({err})"))?;
    #[cfg(feature = "timings")]
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
        .init();
    let workers = std::thread::available_parallelism()?.get();
    let key = Key::build()?;
    #[cfg(feature = "timings")]
    if let Some(path) = env::var_os("EVM_BLOCK_STATS") {
        let stats = serde_json::to_vec(&key.program_stats()?)?;
        fs::File::create_new(path)?.write_all(&stats)?;
    }
    let proof = key.prove(parent, child, input, workers)?;
    let encoded = serde_json::to_vec(&proof)?;
    fs::File::create_new(out)?.write_all(&encoded)?;
    println!(
        "Verified block and wrote {} proof bytes to {out}",
        proof.proof.len()
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let hash = |s: &str| const_hex::decode_to_array::<_, 32>(s);
    match args.as_slice() {
        #[cfg(feature = "proof")]
        [action, parent, child, block, witness, out] if action == "prove" => {
            prove(hash(parent)?, hash(child)?, block, witness, out)
        }
        [action, parent, child, path] if action == "verify" => {
            let proof: BlockProof = serde_json::from_slice(&fs::read(path)?)?;
            let (parent, child) = (hash(parent)?, hash(child)?);
            Key::build()?.verify(parent, child, &proof)?;
            println!("Verified block 0x{}", const_hex::encode(child));
            Ok(())
        }
        _ => Err(concat!(
            "Use evm-block verify PARENT CHILD PROOF.json\n",
            "With --features proof use evm-block prove PARENT CHILD BLOCK.rlp WITNESS.json PROOF.json"
        ).into()),
    }
}
