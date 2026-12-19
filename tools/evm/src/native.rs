//! Native cryptographic advice and the matching independent receipt check.
//! Input bytes come from current component RAM, never native trace identities.
use anyhow::{Context, Result, ensure};
use rcs::programs::evm::{native_receipt::NativeReceiptV1, witness::resources::Ledger};

fn rejected(reason: &'static str) -> rcs::Error {
    rcs::Error::new(
        rcs::ErrorPath::Witness,
        rcs::ErrorType::ProofRejected,
        reason,
    )
}

fn decode_word(limbs: &[u64], out: &mut [u8]) {
    for (&limb, bytes) in limbs.iter().rev().zip(out.chunks_exact_mut(8)) {
        bytes.copy_from_slice(&limb.to_be_bytes());
    }
}

/// The current source service accepts aligned 128-byte successful ECRECOVER.
/// Its source worker, descriptor and receipt retain their own shape checks.
pub(crate) fn output(packet: &[u64], ledger: &Ledger) -> rcs::Result<[u64; 4]> {
    if !matches!(packet.len(), 9 | 11)
        || packet[0] != 30
        || packet[4..7] != [1, 0, 0]
        || packet[8..].iter().any(|word| *word != 0)
    {
        return Err(rejected(
            "native advice requires the existing ECRECOVER service",
        ));
    }
    let descriptor = ledger.read(4, packet[2], 0x100)?;
    if descriptor[5] == 0
        || descriptor[6] % 32 != 0
        || descriptor[6]
            .checked_add(128)
            .is_none_or(|end| end >= 1 << 26)
        || descriptor[7..9] != [128, 0]
    {
        return Err(rejected(
            "native advice requires the actual aligned 128-byte descriptor",
        ));
    }
    let mut input = [0u8; 128];
    for (index, bytes) in input.chunks_exact_mut(32).enumerate() {
        let row = ledger.read(0, descriptor[5], descriptor[6] / 32 + index as u64)?;
        decode_word(&row[5..9], bytes);
    }
    let result = revm::precompile::secp256k1::ec_recover_run(&input, packet[7]).map_err(|_| {
        rejected("native ECRECOVER gas failure needs a different source conformation")
    })?;
    if result.bytes.len() != 32 || result.gas_used != 3_000 {
        return Err(rejected(
            "empty or failed ECRECOVER needs a different source conformation",
        ));
    }
    Ok(std::array::from_fn(|index| {
        let start = 24 - 8 * index;
        u64::from_be_bytes(result.bytes[start..start + 8].try_into().unwrap())
    }))
}

/// Discharge every public recovery obligation with the established precompile
/// library. Local component validation alone does not perform this check.
pub(crate) fn check_receipts(receipts: &[NativeReceiptV1]) -> Result<()> {
    for receipt in receipts {
        receipt.check_shape()?;
        let result =
            revm::precompile::secp256k1::ec_recover_run(&receipt.input_bytes(), receipt.gas_in)
                .map_err(|error| {
                    anyhow::anyhow!("public ECRECOVER obligation failed: {error:?}")
                })?;
        ensure!(
            result.bytes.as_ref() == receipt.output_bytes()
                && receipt
                    .gas_in
                    .checked_sub(result.gas_used)
                    .context("native receipt gas underflow")?
                    == receipt.gas_out,
            "public ECRECOVER output or gas differs"
        );
    }
    Ok(())
}
