//! Root CREATE's bounded empty-initcode domain, using actual existing kernels.
//! P is before the CREATE sender bump. The bump and admission-prewarmed target
//! lie outside the constructor journal; all birth/value effects are undoable.
use super::{Builder, RootStart, account_key, invalid, require, unique};
impl Builder<'_> {
    pub(super) fn create_empty(&mut self, packet: &[u64]) -> crate::Result<(RootStart, [u64; 3])> {
        require(
            packet.len() == 28
                && packet[..2] == [91, 3]
                && packet[6] == 1
                && packet[10..13] == [0; 3]
                && packet[20] == 0
                && self.owned_packet(91, 28)? == packet,
            "empty CREATE requires actual createSender91/empty immutable input",
        )?;
        let caller = self.prelude.admission.caller;
        let metadata = self.current_account(caller, 2)?;
        let mut inputs = packet[1..].to_vec();
        inputs.extend_from_slice(&metadata[11..15]);
        inputs.push(metadata[10]);
        if self.prelude.admission.value == [0; 4] {
            inputs.extend([0; 5]);
        } else {
            let b = self.current_account(caller, 0)?;
            inputs.extend_from_slice(&b[11..15]);
            inputs.push(b[10]);
        }
        let messages = self.kernel("root_create_sender", inputs, None)?;
        require(
            unique(&messages.receives, 91)? == packet,
            "CREATE sender consumed another owned prefix",
        )?;
        let pending = unique(&messages.sends, 91)?;
        let address_request = unique(&messages.sends, 41)?;
        require(
            address_request.len() == 15
                && address_request[3] == 0
                && address_request[8..] == [0; 7]
                && address_request[4..7] == caller
                && address_request[7] == metadata[11],
            "CREATE address request changed the old authenticated nonce",
        )?;
        let after = self.current_account(caller, 2)?;
        require(
            after[10] == packet[5]
                && after[11]
                    == metadata[11]
                        .checked_add(1)
                        .ok_or_else(|| invalid("CREATE sender nonce overflow"))?
                && after[12..15] == metadata[12..15],
            "CREATE did not preserve the nonrevertible sender nonce increment",
        )?;
        // Propose the short canonical RLP preimage through the existing pure
        // keccak_final. The real address worker repeats/binds that exact call.
        let mut address = [0u8; 20];
        address[..4].copy_from_slice(&(caller[2] as u32).to_be_bytes());
        address[4..12].copy_from_slice(&caller[1].to_be_bytes());
        address[12..].copy_from_slice(&caller[0].to_be_bytes());
        let nonce = metadata[11];
        let nonce_be = nonce.to_be_bytes();
        let mut nonce_rlp = vec![];
        if nonce == 0 {
            nonce_rlp.push(0x80);
        } else if nonce < 128 {
            nonce_rlp.push(nonce as u8);
        } else {
            let first = nonce_be.iter().position(|byte| *byte != 0).unwrap();
            nonce_rlp.push(0x80 + (8 - first) as u8);
            nonce_rlp.extend_from_slice(&nonce_be[first..]);
        }
        let mut bytes = vec![0xc0 + 21 + nonce_rlp.len() as u8, 0x94];
        bytes.extend(address);
        bytes.extend(nonce_rlp);
        let mut rate = [0u8; 136];
        rate[..bytes.len()].copy_from_slice(&bytes);
        let mut hash_args = vec![0; 25];
        hash_args.extend(
            rate.chunks_exact(8)
                .map(|chunk| u64::from_le_bytes(chunk.try_into().unwrap())),
        );
        hash_args.push(bytes.len() as u64);
        let hash_id = self
            .names
            .iter()
            .position(|name| name == "keccak_final")
            .ok_or_else(|| invalid("CREATE address requires existing keccak_final"))?;
        let hashed = self.program.run(hash_id as u32, &hash_args, |_, _, _, _| {
            Err(invalid("unexpected CREATE address hash advice"))
        })?;
        crate::programs::evm::validate::local_frames(&self.program.source, &hashed.frames)?;
        require(
            hashed.outputs.len() == 4,
            "CREATE address native result arity",
        )?;
        let mut inputs = address_request[1..3].to_vec();
        inputs.extend_from_slice(&caller);
        inputs.push(nonce);
        inputs.extend(hashed.outputs);
        let messages = self.kernel("helper_CREATE_0xF0_address", inputs, None)?;
        require(
            unique(&messages.receives, 41)? == address_request,
            "CREATE address worker consumed another request",
        )?;
        let address_result = unique(&messages.sends, 42)?;
        require(address_result.len() == 6, "CREATE address result schema")?;
        let target: [u64; 3] = address_result[3..6].try_into().unwrap();
        let mut inputs = pending[1..].to_vec();
        inputs.extend(target);
        let messages = self.kernel("root_create_address_join", inputs, None)?;
        let pending = unique(&messages.sends, 91)?;
        let metadata = self.current_account(target, 2)?;
        let hash = self.current_account(target, 1)?;
        let warm = self
            .current_kv
            .get(&account_key(
                14,
                target,
                self.prelude.admission.generation,
                0,
            ))
            .ok_or_else(|| invalid("CREATE target requires a genuine admitted warmth provider"))?
            .clone();
        require(
            warm[11..15] == [1, 0, 0, 0],
            "CREATE target must be canonically prewarmed by admitted auxiliary input",
        )?;
        let empty_hash = [
            0x7bfad8045d85a470,
            0xe500b653ca82273b,
            0x927e7db2dcc703c0,
            0xc5d2460186f7233c,
        ];
        let collision = metadata[11] != 0 || (hash[11..15] != [0; 4] && hash[11..15] != empty_hash);
        let mut inputs = pending[1..].to_vec();
        inputs.extend_from_slice(&metadata[11..15]);
        inputs.extend_from_slice(&hash[11..15]);
        inputs.extend([metadata[10], hash[10], warm[10]]);
        let messages = self.kernel(
            if collision {
                "root_create_collision"
            } else {
                "root_create_target"
            },
            inputs,
            None,
        )?;
        if collision {
            return Ok((
                RootStart::ExecutionResult(unique(&messages.sends, 71)?),
                target,
            ));
        }
        let pending = unique(&messages.sends, 91)?;
        let metadata = self.current_account(target, 2)?;
        require(
            metadata[11] == 0,
            "CREATE birth requires actual zero target nonce",
        )?;
        self.fresh_lifecycle(target, 0)?;
        let head = self.owned_packet(21, 4)?;
        require(
            head[..2] == [21, packet[2]] && head[3] == 0,
            "CREATE birth lost the fresh owned journal head",
        )?;
        let transfers = self.prelude.admission.value != [0; 4];
        let mut inputs = pending[1..].to_vec();
        inputs.extend_from_slice(&metadata[11..15]);
        inputs.push(metadata[10]);
        if transfers {
            let sender = self.current_account(caller, 0)?;
            let recipient = self.current_account(target, 0)?;
            inputs.extend_from_slice(&sender[11..15]);
            inputs.extend_from_slice(&recipient[11..15]);
            inputs.extend([sender[10], recipient[10]]);
        }
        inputs.push(head[2]);
        let birth_clock = pending[5];
        let messages = self.kernel(
            if transfers {
                "root_create_birth_value"
            } else {
                "root_create_birth_zero"
            },
            inputs,
            None,
        )?;
        let pending = unique(&messages.sends, 91)?;
        let next_head = self.owned_packet(21, 4)?;
        let top = if transfers { 4 } else { 2 };
        require(
            next_head == [21, packet[2], pending[5], top],
            "CREATE birth journal frontier differs",
        )?;
        let demand = self.owned_packet(24, 4)?;
        require(
            demand[1] == packet[2] && top <= demand[2] && birth_clock <= demand[3],
            "CREATE birth exceeds actual journal demand",
        )?;
        for index in 0..top {
            for space in 8..=10 {
                let row = self
                    .prelude
                    .memory
                    .get(&(space, packet[2], index))
                    .ok_or_else(|| invalid("CREATE birth lost a source-produced journal cell"))?;
                require(
                    row[4] == birth_clock,
                    "CREATE birth journal cell stamp differs",
                )?;
            }
        }
        let messages = self.kernel("root_create_initcode_empty", pending[1..].to_vec(), None)?;
        let pending = unique(&messages.sends, 91)?;
        let messages = self.kernel("root_frame_create", pending[1..].to_vec(), None)?;
        let pending = unique(&messages.sends, 91)?;
        let lease = unique(&messages.sends, 92)?;
        require(
            lease
                == [
                    92, packet[2], packet[3], packet[4], target[0], target[1], target[2],
                ],
            "CREATE frame emitted another constructor token",
        )?;
        let messages = self.kernel("root_launch_empty", pending[1..].to_vec(), None)?;
        Ok((RootStart::EmptyHalt(unique(&messages.sends, 16)?), target))
    }
}
