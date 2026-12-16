//! Host recipe for the distinguished full256 integer product.

pub fn frame(arguments: [u64; 8]) -> [u64; 16] {
    let mut frame = [0u64; 16];
    frame[..8].copy_from_slice(&arguments);
    for first in 0..4 {
        let mut carry = 0u128;
        for second in 0..4 {
            // This sum is at most2^128-1, so no host carry is discarded.
            let value = u128::from(arguments[first]) * u128::from(arguments[4 + second])
                + u128::from(frame[8 + first + second])
                + carry;
            frame[8 + first + second] = value as u64;
            carry = value >> 64;
        }
        frame[12 + first] = carry as u64;
    }
    frame
}
