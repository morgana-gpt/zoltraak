//! Native cryptographic advice and the matching independent receipt check.
//! Input bytes come from current component RAM, never native trace identities.
use anyhow::{ensure, Context, Result};
use rcs::programs::evm::{
    message_witness::MessageClaim,
    native_receipt::{NativeOutputV2, NativeReceiptV1, NativeReceiptV2},
    witness::resources::Ledger,
};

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

/// Execute the registered pinned Osaka precompile on exact argument bytes.
/// A native halt burns all supplied gas; an unrecoverable library error aborts
/// the caller instead of becoming an invented failed EVM result. Current
/// standard precompiles do not revert; that extension is rejected explicitly.
fn osaka_output(address: [u64; 3], gas_in: u64, input: &[u8]) -> Result<NativeOutputV2> {
    use revm::precompile::{PrecompileSpecId, Precompiles};
    ensure!(
        address[2] <= u64::from(u32::MAX),
        "native address exceeds160 bits"
    );
    ensure!(
        gas_in <= u64::from(u32::MAX),
        "native gas exceeds source profile"
    );
    let mut raw = [0u8; 20];
    raw[..4].copy_from_slice(&(address[2] as u32).to_be_bytes());
    raw[4..12].copy_from_slice(&address[1].to_be_bytes());
    raw[12..20].copy_from_slice(&address[0].to_be_bytes());
    let address = alloy_primitives::Address::from(raw);
    let precompile = Precompiles::new(PrecompileSpecId::OSAKA)
        .get(&address)
        .context("native address is not registered for Osaka")?;
    let result = precompile
        .execute(input, gas_in, 0)
        .map_err(|error| anyhow::anyhow!("fatal native library error: {error:?}"))?;
    ensure!(
        result.gas_refunded == 0 && result.state_gas_used == 0 && result.reservoir == 0,
        "native result uses a later-fork gas model"
    );
    if result.is_success() {
        Ok(NativeOutputV2 {
            status: 1,
            gas_out: gas_in
                .checked_sub(result.gas_used)
                .context("native gas underflow")?,
            output: result.bytes.to_vec(),
        })
    } else if result.is_halt() {
        ensure!(result.bytes.is_empty(), "native halt has unexpected output");
        Ok(NativeOutputV2 {
            status: 0,
            gas_out: 0,
            output: vec![],
        })
    } else {
        anyhow::bail!("native Revert is outside receipt V2's success/halt domain")
    }
}

/// Advice callback for the actual generic native frontend. That frontend has
/// already read the real descriptor/RAM and passes the exact byte slice here.
/// The independent public receipt check below is still mandatory.
pub(crate) fn output_v2(
    address: [u64; 3],
    gas_in: u64,
    input: &[u8],
) -> rcs::Result<NativeOutputV2> {
    osaka_output(address, gas_in, input).map_err(|error| {
        rcs::Error::new(
            rcs::ErrorPath::Witness,
            rcs::ErrorType::ProofRejected,
            format!("native V2 advice failed: {error:#}"),
        )
    })
}

pub(crate) fn check_receipts_v2(receipts: &[NativeReceiptV2]) -> Result<()> {
    for receipt in receipts {
        receipt.check_shape()?;
        let expected = osaka_output(receipt.address, receipt.gas_in, &receipt.input_bytes()?)?;
        ensure!(
            expected.status == receipt.status
                && expected.gas_out == receipt.gas_out
                && expected.output == receipt.output_bytes()?,
            "public native V2 status/gas/output differs from pinned Osaka precompile"
        );
    }
    Ok(())
}

/// Both public obligation versions, with the claim's literal ownership bounds.
pub(crate) fn check_message_receipts(claim: &MessageClaim) -> Result<()> {
    claim.check_native_receipts()?;
    check_receipts(&claim.native_receipts)?;
    check_receipts_v2(&claim.native_receipts_v2)
}
