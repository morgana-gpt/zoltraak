//! The account leaf binds four 256-bit histories. Image handles are local
//! to execution, never stored as account fields.
use crate::{Bits, Context, Kv, Slot, Table, Wire, code::SealedImage, storage::Local};
use rcs::dsl::build::{Builder, CallConvention, Config, Dag, helpers::*, primitives::*};

/// Keccak-256 of an empty byte string in stack limb order.
pub const EMPTY_CODE_HASH: crate::Word = [
    0x7bfad8045d85a470,
    0xe500b653ca82273b,
    0x927e7db2dcc703c0,
    0xc5d2460186f7233c,
];

pub fn empty_code_hash(b: &mut Builder<impl Config>) -> Wire {
    b.constant(256, &EMPTY_CODE_HASH)
}

/// The first four histories are persisted. The creation marker is local
/// to the block. Each field has one slot and one logical width, even though
/// the storage channel always carries a complete word.
pub(crate) struct Field<const N: usize>(u64);

pub(crate) const PRESENT: Field<1> = Field(0);
pub(crate) const NONCE: Field<64> = Field(1);
pub(crate) const BALANCE: Field<256> = Field(2);
pub(crate) const CODE_HASH: Field<256> = Field(3);
pub(crate) const CREATION_TX: Field<24> = Field(4);

/// Account histories cleared on deletion. The block-local creation
/// marker survives so a later read still selects the emptied fresh trie.
pub(crate) const PERSISTED_FIELDS: [u64; 4] = [
    PRESENT.index(),
    NONCE.index(),
    BALANCE.index(),
    CODE_HASH.index(),
];

impl<const N: usize> Field<N> {
    pub(crate) const fn index(self) -> u64 {
        self.0
    }

    fn slot(self, b: &mut Builder<impl Config>, address: Bits<160>) -> Slot {
        Table::Account.at(address.untyped(), b.literal::<256>(self.index()).untyped())
    }
}

#[derive(Clone, Copy)]
pub struct Account {
    pub address: Bits<160>,
    pub present: Bits<1>,
    pub nonce: Bits<64>,
    pub balance: Bits<256>,
    pub code_hash: Bits<256>,
}

/// Bare account code. This step never follows a delegation or charges
/// access. Those rules belong to the caller that chose the address.
#[derive(Clone, Copy)]
pub(crate) struct StoredCode {
    present: Bits<1>,
    hash: Bits<256>,
}

impl StoredCode {
    fn empty(self, b: &mut Builder<impl Config>) -> Bits<1> {
        let empty = empty_code_hash(b);
        let has_code = self.hash.equals(b, b.typed(empty)).not(b);
        self.present.and(b, has_code).not(b)
    }

    pub fn load(self, ctx: &mut Context<impl CallConvention>) -> Option<SealedImage> {
        let empty = self.empty(ctx.b);
        if empty.branch(ctx.b) {
            return None;
        }
        Some(ctx.load_advised_code(self.hash.untyped()))
    }
}

impl Account {
    pub(crate) fn code(self) -> StoredCode {
        StoredCode {
            present: self.present,
            hash: self.code_hash,
        }
    }

    pub fn empty_code(self, b: &mut Builder<impl Config>) -> Wire {
        self.code().empty(b).untyped()
    }

    pub fn deployable(self, b: &mut Builder<impl Config>) -> Wire {
        let empty = self.code().empty(b);
        let unused = self.nonce.is_zero(b);
        empty.and(b, unused).untyped()
    }

    pub fn dead(self, b: &mut Builder<impl Config>) -> Wire {
        let empty = self.deployable(b);
        let no_funds = self.balance.is_zero(b);
        b.and(empty, no_funds.untyped())
    }
}

impl<C: Config> Context<'_, '_, C> {
    pub(crate) fn account_field<const N: usize>(
        &mut self,
        address: Bits<160>,
        field: Field<N>,
    ) -> Bits<N> {
        let slot = field.slot(self.b, address);
        let word = self.get(slot);
        self.b.typed::<256>(word).checked_narrow(self.b)
    }

    pub(crate) fn set_account_field<const N: usize>(
        &mut self,
        address: Bits<160>,
        field: Field<N>,
        value: Bits<N>,
    ) {
        let word = value.zero_extend::<256>(self.b);
        let slot = field.slot(self.b, address);
        self.set(slot, word.untyped());
    }

    /// EXTCODESIZE and EXTCODECOPY need only presence and the stored digest.
    pub(crate) fn stored_code(&mut self, address: Wire) -> StoredCode {
        let address = self.b.typed(address);
        StoredCode {
            present: self.account_field(address, PRESENT),
            hash: self.account_field(address, CODE_HASH),
        }
    }

    pub fn account(&mut self, address: Wire) -> Account {
        let address = self.b.typed(address);
        Account {
            address,
            present: self.account_field(address, PRESENT),
            nonce: self.account_field(address, NONCE),
            balance: self.account_field(address, BALANCE),
            code_hash: self.account_field(address, CODE_HASH),
        }
    }

    /// Credit the current balance, materializing an absent account only
    /// for a nonzero payment. Consecutive payments may alias.
    pub fn credit(&mut self, address: Wire, amount: Wire) {
        let amount = self.b.typed::<256>(amount);
        let empty = amount.is_zero(self.b);
        if empty.branch(self.b) {
            return;
        }
        let to = self.account(address);
        self.credit_balance(to, amount);
    }

    fn credit_balance(&mut self, to: Account, amount: Bits<256>) {
        let total = to.balance.checked_add(self.b, amount);
        self.set_account_field(to.address, BALANCE, total);
        let present = self.b.literal(1);
        self.set_account_field(to.address, PRESENT, present);
        let empty = empty_code_hash(self.b);
        let hash = to.present.select(self.b, to.code_hash, self.b.typed(empty));
        self.set_account_field(to.address, CODE_HASH, hash);
    }

    /// Transfer a nonzero balance between distinct addresses. For CALL,
    /// suspend the parent first so a child failure unwinds the transfer.
    pub fn transfer_call_value(&mut self, from: Wire, to: Account, value: Wire) {
        let b = &mut *self.b;
        let from = b.typed::<160>(from);
        let value = b.typed::<256>(value);
        let alias = from.equals(b, to.address);
        let empty = value.is_zero(b);
        let clear = b.literal(0);
        alias.assert_equal(b, clear);
        empty.assert_equal(b, clear);
        let balance = self.account_field(from, BALANCE);
        let left = balance.checked_sub(self.b, value);
        self.set_account_field(from, BALANCE, left);
        self.credit_balance(to, value);
    }

    /// Apply SELFDESTRUCT in a writable frame. The caller checks static
    /// mode and stack height, then exits immediately on either outcome.
    /// A false return means insufficient gas and requires a fault.
    #[must_use]
    pub fn selfdestruct(&mut self, beneficiary: Wire) -> bool {
        let writable = zero(self.b, 1);
        assert_equal(self.b, self.hot().read_only(), writable);
        let owner = self.frame_account();
        let warm = self.touch_account(beneficiary);
        let balance = self.account_field(self.b.typed(owner), BALANCE);
        let to = self.account(beneficiary);
        let dead = to.dead(self.b);
        let pays = balance.is_zero(self.b).not(self.b).untyped();
        let opening = self.b.and(dead, pays);
        let fee = crate::opcodes::gas::destruction(self.b, warm, opening);
        if !self.try_charge(fee) {
            return false;
        }
        let created = self.created_in_transaction(owner);
        let alias = equals(self.b, owner, beneficiary);
        let distinct = self.b.apply(not, alias);
        let transfer = self.b.and(distinct, pays);
        if self.b.branch(transfer) {
            self.transfer_call_value(owner, to, balance.untyped());
        }
        if self.b.branch(created) {
            // Execution can still reach this account again before settlement.
            // In the self-beneficiary case only a new account burns its funds.
            let clear = zero(self.b, 256);
            if self.b.branch(alias) {
                self.set_account_field(self.b.typed(owner), BALANCE, self.b.typed(clear));
            }
            let domain = Local::Deleted.domain(self.b, self.hot().transaction());
            let one = self.b.constant(256, &[1, 0, 0, 0]);
            self.write_key(domain, owner, clear, one);
        }
        true
    }
}
