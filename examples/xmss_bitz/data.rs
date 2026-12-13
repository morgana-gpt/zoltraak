//! Deterministic benchmark inputs.
pub struct Random(pub u64);
impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn product(&mut self) -> [u64; 16] {
        let mut row = [0; 16];
        for x in &mut row[..8] {
            *x = self.next();
        }
        for a in 0..4 {
            let mut carry = 0;
            for b in 0..4 {
                let x = row[a] as u128 * row[4 + b] as u128 + row[8 + a + b] as u128 + carry;
                row[8 + a + b] = x as u64;
                carry = x >> 64;
            }
            row[12 + a] = carry as u64;
        }
        row
    }
}
