//! splitmix64, written out so the generator needs no dependency and its
//! output cannot change with one.

pub struct Rng(u64);

/// One splitmix64 step's output for `x`; also the hash used to derive
/// independent streams.
pub fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Rng {
    /// A stream for `(seed, a, b)`, independent of every other.
    pub fn stream(seed: u64, a: u64, b: u64) -> Rng {
        Rng(mix(mix(seed ^ 0x5EED_0001).wrapping_add(a)).wrapping_add(mix(b ^ 0x5EED_0002)))
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// In `0..n`; `n` of 0 gives 0.
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next_u64() % n
        }
    }

    /// True `num` times in `den`.
    pub fn chance(&mut self, num: u64, den: u64) -> bool {
        self.below(den) < num
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }

    /// A heavy-tailed length: `P(len > x)` is `base / x` between `base` and
    /// `cap` (median `2 * base`), in integers so every platform agrees.
    pub fn heavy(&mut self, base: u64, cap: u64) -> u64 {
        let u = 1 + self.below(65_536);
        (base * 65_536 / u).min(cap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix_matches_its_published_first_outputs() {
        // The reference splitmix64 stream for seed 0.
        let mut r = Rng(0);
        assert_eq!(r.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(r.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    }

    #[test]
    fn heavy_stays_in_range_and_has_a_tail() {
        let mut r = Rng(1);
        let v: Vec<u64> = (0..10_000).map(|_| r.heavy(200, 100_000)).collect();
        assert!(v.iter().all(|&x| (200..=100_000).contains(&x)));
        assert!(v.iter().any(|&x| x > 20_000));
    }
}
