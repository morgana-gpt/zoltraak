//! Components whose relation and internal witness are owned by the backend.
//! The DSL describes discovery and the frame passed to the backend only.
use super::*;

/// Adding a variant requires both a frame ABI and a verifier relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomComponent {
    /// `Keccak-f[1600]`. The Hashcaster2 prover derives its own round witnesses.
    Keccak,
    /// BitZ binds the full product of two little-endian 256-bit operands.
    Mul256,
}

/// Keep the backend relation visible even in exports with empty DSL maps.
pub(super) fn declaration(kind: Option<CustomComponent>) -> &'static str {
    match kind {
        None => "None",
        Some(CustomComponent::Mul256) => "Some(rcs::dsl::build::CustomComponent::Mul256)",
        Some(CustomComponent::Keccak) => "Some(rcs::dsl::build::CustomComponent::Keccak)",
    }
}

impl CustomComponent {
    pub(super) fn check(self, c: &BuiltComponent) {
        assert!(
            c.witnesses().next().is_none(),
            "custom component has DSL witnesses"
        );
        assert!(
            c.boolean.rows.is_empty() && c.field.rows.is_empty(),
            "custom component has DSL gates"
        );
        assert!(
            c.permutation.iter().all(|s| s.tuples.is_empty()),
            "custom component has DSL tuples"
        );
        match self {
            Self::Mul256 => {
                assert!(
                    c.ir.inputs.iter().map(|x| x.bits()).eq([512])
                        && c.ir.outputs.iter().map(|x| x.bits()).eq([512]),
                    "expected a Mul256 input and output"
                );
            }
            Self::Keccak => {
                assert!(
                    c.ir.inputs.iter().map(|x| x.bits()).eq([1600]),
                    "expected a Keccak input state"
                );
                assert!(
                    c.ir.outputs.iter().map(|x| x.bits()).eq([1600]),
                    "expected a Keccak output state"
                );
            }
        }
    }
}

impl BuiltComponent {
    pub fn custom(&self) -> Option<CustomComponent> {
        self.custom
    }

    /// Ordinary WG2 emits W. A custom frame carries just the boundary values.
    pub fn frame_words(&self) -> usize {
        match self.custom {
            Some(CustomComponent::Keccak) => 50,
            Some(CustomComponent::Mul256) => 16,
            None => self.witness.stride_words,
        }
    }
}

impl<C: Config> Builder<'_, C> {
    /// Finish an explicit WG1 implementation. The backend supplies the relation,
    /// including the incoming tuple. Use raw executor inputs for this component.
    pub fn custom_return<const N: usize>(&mut self, kind: CustomComponent, results: [Val; N]) {
        assert!(
            self.incoming.is_none(),
            "custom component uses unconstr_inputs"
        );
        assert!(
            self.data.custom.replace(kind).is_none(),
            "duplicate custom return"
        );
        self.unconstr_return(results);
    }

    /// Invoke the fixed Keccak port. This relation has its own wire format
    /// independent of the program's ordinary CallConvention.
    pub fn keccak_f(&mut self, target: AffineUN, input: AffineUN) -> AffineUN {
        assert_eq!(input.bits(), 1600, "expected a Keccak input state");
        self.fixed_call(target, input, keccak::ID)
    }

    /// Constrain a × b = low + 2^256 × high in one BitZ invocation.
    pub fn mul256(&mut self, target: AffineUN, a: AffineUN, b: AffineUN) -> (AffineUN, AffineUN) {
        assert_eq!((a.bits(), b.bits()), (256, 256), "Mul256 operands");
        let input = self.apply(primitives::join, (a, b));
        let product = self.fixed_call(target, input, mul256::ID);
        self.apply(primitives::split, (product, 256))
    }

    fn fixed_call(&mut self, target: AffineUN, input: AffineUN, symbol: &'static str) -> AffineUN {
        assert!(
            C::COMPONENT_ID_BITS <= 64,
            "custom target exceeds the ABI word"
        );
        // The verifier's fixed port uses the dense component index. Keep the
        // dispatch ID in WG1, including when the registry has gaps or aliases.
        let expr = self.data.expression(target);
        let id = if expr.terms.is_empty() {
            expr.constant.first().copied().unwrap_or(0) as usize
        } else {
            let id = crate::dsl::registry::linked_component_id(symbol);
            self.assert_and(target, target, crate::dsl::registry::bound_id(id));
            id
        };
        let index = crate::dsl::registry::port_index(id);
        let [result] = self.invoke(target, &[input.into()], [input.bits()], SiteKind::Custom);
        let output = self.to_wtns(result);
        let tag = self.constant(64, &[0]);
        let port = self.constant(64, &[index as u64]);
        self.left(&[tag, port, input, output]);
        output
    }
}

// Stateful advice records the result once in WG1. WG2 only copies the two
// boundary states, in output/input order, into the prover frame.
#[doc(hidden)]
#[advice(stateful)]
pub fn evaluate_keccak<T>(_: &mut T, input: U<1600>) -> U<1600> {
    let mut state = input.words();
    keccak256::keccak_f(&mut state);
    U::from_words(state)
}

#[component(unconstr_inputs = [1600])]
pub fn keccak<C: Config>(b: &mut Builder<C>) {
    let input = b.unconstr_input(0);
    let output = evaluate_keccak::apply(b, [input]);
    b.custom_return(CustomComponent::Keccak, output);
}

// Native WG1 only. Each accumulation fits 128 bits including both carries.
#[doc(hidden)]
#[advice(stateful)]
pub fn evaluate_mul256<T>(_: &mut T, input: U<512>) -> U<512> {
    let words = input.words();
    let (a, b) = words.split_at(4);
    let mut product = [0; 8];
    for (i, &x) in a.iter().enumerate() {
        let mut carry = 0;
        for (j, &y) in b.iter().enumerate() {
            let t = u128::from(x) * u128::from(y) + u128::from(product[i + j]) + carry;
            product[i + j] = t as u64;
            carry = t >> 64;
        }
        product[i + 4] = carry as u64;
    }
    U::from_words(product)
}

#[component(unconstr_inputs = [512])]
pub fn mul256<C: Config>(b: &mut Builder<C>) {
    let input = b.unconstr_input(0);
    let output = evaluate_mul256::apply(b, [input]);
    b.custom_return(CustomComponent::Mul256, output);
}
