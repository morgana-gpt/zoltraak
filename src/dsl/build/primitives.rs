//! Standard affine helpers for native widths. These use the same extraction,
//! specialization and call mechanism as a program's own helpers.
macro_rules! lane {
    ($module:ident,$ty:ty $(,$half:ty)?) => {
        pub mod $module {
            use zoltraak_dsl_macros::affine;

            #[affine]
            pub fn xor(x:$ty, y:$ty)->$ty { x ^ y }

            #[affine]
            pub fn not(x:$ty)->$ty { !x }

            #[affine]
            pub fn shift_up(x:$ty, #[constant] k:usize)->$ty {
                if k >= <$ty>::BITS as usize {0} else {x << k}
            }

            #[affine]
            pub fn shift_down(x:$ty, #[constant] k:usize)->$ty {
                if k >= <$ty>::BITS as usize {0} else {x >> k}
            }

            $(
                #[affine]
                pub fn split(x:$ty)->($half,$half) {
                    (x as $half,(x >> <$half>::BITS) as $half)
                }
                #[affine]
                pub fn join(lo:$half,hi:$half)->$ty {
                    (lo as $ty) | ((hi as $ty) << <$half>::BITS)
                }
                #[affine]
                pub fn zero_ext_high(x:$half)->$ty {x as $ty}
                #[affine]
                pub fn zero_ext_low(x:$half)->$ty {(x as $ty) << <$half>::BITS}
            )?
        }
    };
}
lane!(bits8, u8);
lane!(bits16, u16, u8);
lane!(bits32, u32, u16);
lane!(bits64, u64, u32);
lane!(bits128, u128, u64);
