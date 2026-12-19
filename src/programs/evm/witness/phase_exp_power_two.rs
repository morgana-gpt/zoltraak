//! Witness proposal for the existing direct EXP power-of-two conformation.
//! This adds no authority, circuit rows, resource provider or transition. The
//! caller must run the named ACTUAL kernel, validate local frames, and perform
//! its complete control/resource-ledger audit before changing any history.
//! Exact source ABI: [Exponentiation.lean:78–144](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/Exponentiation.lean#L78-L144).
use super::super::inputs::{GatheredInputs, MatchedRead, ResourceKey};
use crate::programs::evm::control::ExecutionControl;
use crate::{Error, ErrorPath, ErrorType, Result};

pub const COMPONENT: &str = "opcode_EXP_0x0A_power_two";

fn memory_key(namespace: u64, owner: u64, index: u64) -> ResourceKey {
    ResourceKey::Memory {
        namespace,
        owner,
        index,
    }
}

fn read(
    key: &ResourceKey,
    lookup: &mut impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Option<Vec<u64>>> {
    let Some(row) = lookup(key)? else {
        return Ok(None);
    };
    let ResourceKey::Memory {
        namespace,
        owner,
        index,
    } = key
    else {
        unreachable!("EXP proposal requests only RAM histories");
    };
    if row.len() != 9 || row[..4] != [1, *namespace, *owner, *index] {
        return Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            "EXP proposal callback supplied a different RAM key/schema",
        ));
    }
    Ok(Some(row))
}

/// Returns no proposal outside the funded successful one-hot-base / one-byte
/// exponent domain, or when a needed current history is absent or non-strict.
/// No missing row is replaced by zero. A malformed callback row is an error.
///
/// `control.pc` is already the successor-fetch position in the original hot
/// ABI. The ROM row is therefore at pc/32, NOT (pc-1)/32; its fetched byte need
/// not be EXP. The actual kernel determines/guards the successor dispatch.
///
/// The returned read indices are the exact original receive order: exponent
/// 1, ROM 2, base 3. Hot control is bound by the 18 inputs and remains an actual
/// owned receive checked separately by the caller. This function neither runs
/// the kernel nor authorizes using its proposal as accepted witness material.
pub fn propose(
    control: &ExecutionControl,
    mut lookup: impl FnMut(&ResourceKey) -> Result<Option<Vec<u64>>>,
) -> Result<Option<GatheredInputs>> {
    control.to_tuple()?;
    if control.dispatch != 0x0a
        || !(2..=1024).contains(&control.height)
        || control.gas < 60
        || control.clock == 0
        || control.clock.checked_add(1).is_none()
        || control.pc.checked_add(1).is_none()
    {
        return Ok(None);
    }
    let height = u64::from(control.height);
    let exponent_key = memory_key(3, control.frame, height - 2);
    let rom_key = memory_key(5, control.code, control.pc / 32);
    let base_key = memory_key(3, control.frame, height - 1);
    let Some(exponent) = read(&exponent_key, &mut lookup)? else {
        return Ok(None);
    };
    let Some(rom) = read(&rom_key, &mut lookup)? else {
        return Ok(None);
    };
    let Some(base) = read(&base_key, &mut lookup)? else {
        return Ok(None);
    };
    if [&exponent, &rom, &base]
        .into_iter()
        .any(|row| row[4] >= control.clock)
        || !(2..=255).contains(&exponent[5])
        || exponent[6..9] != [0; 3]
        || base[5..9].iter().map(|word| word.count_ones()).sum::<u32>() != 1
    {
        return Ok(None);
    }
    // Exactly one bit in the full little-endian 256-bit base: index is 0..255.
    // This is witness advice; the actual source reconstructs 1<<index and its
    // emitted full stack receive must match this very row in the caller audit.
    let limb = base[5..9].iter().position(|&word| word != 0).unwrap();
    let index = (limb as u64) * 64 + u64::from(base[5 + limb].trailing_zeros());
    let mut inputs = vec![
        control.run,
        control.frame,
        control.code,
        control.clock,
        control.pc,
        u64::from(control.gas),
        height,
        control.code_size,
    ];
    inputs.extend_from_slice(&rom[5..9]);
    inputs.extend([
        index,
        exponent[5],
        base[4],
        exponent[4],
        rom[4],
        u64::from(control.memory_words),
    ]);
    // raw18 = hot8, ROM4, index, exponent, baseTS, exponentTS, ROMTS, paid.
    debug_assert_eq!(inputs.len(), 18);
    Ok(Some(GatheredInputs {
        inputs,
        reads: vec![
            MatchedRead {
                receive_index: 1,
                key: exponent_key,
                tuple: exponent,
            },
            MatchedRead {
                receive_index: 2,
                key: rom_key,
                tuple: rom,
            },
            MatchedRead {
                receive_index: 3,
                key: base_key,
                tuple: base,
            },
        ],
        owned_reads: vec![],
        canonical_zero_bits: vec![],
        canceled_pairs: vec![],
        canonical_choices: vec![],
    }))
}
