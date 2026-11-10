//! ISAAC64 (port of `src/isaac64.c`) and the dice helpers from `src/rnd.c`.
//!
//! The generator is owned by the game and saved with it. Call order does not
//! follow the C binary, so seeds reproduce Rust games, not vanilla ones.

use serde::{Deserialize, Serialize};

const SZ_LOG: u32 = 8;
const SZ: usize = 1 << SZ_LOG;
const SEED_SZ_MAX: usize = SZ << 3;

#[derive(Clone, Serialize, Deserialize)]
pub struct Rng {
    n: usize,
    r: Vec<u64>,
    m: Vec<u64>,
    a: u64,
    b: u64,
    c: u64,
}

impl std::fmt::Debug for Rng {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rng").field("n", &self.n).finish_non_exhaustive()
    }
}

#[inline]
fn lower_bits(x: u64) -> usize {
    ((x & ((SZ as u64 - 1) << 3)) >> 3) as usize
}

#[inline]
fn upper_bits(y: u64) -> usize {
    ((y >> (SZ_LOG + 3)) & (SZ as u64 - 1)) as usize
}

fn mix(x: &mut [u64; 8]) {
    const SHIFT: [u32; 8] = [9, 9, 23, 15, 14, 20, 17, 14];
    let mut i = 0;
    while i < 8 {
        x[i] = x[i].wrapping_sub(x[(i + 4) & 7]);
        x[(i + 5) & 7] ^= x[(i + 7) & 7] >> SHIFT[i];
        x[(i + 7) & 7] = x[(i + 7) & 7].wrapping_add(x[i]);
        i += 1;
        x[i] = x[i].wrapping_sub(x[(i + 4) & 7]);
        x[(i + 5) & 7] ^= x[(i + 7) & 7] << SHIFT[i];
        x[(i + 7) & 7] = x[(i + 7) & 7].wrapping_add(x[i]);
        i += 1;
    }
}

impl Rng {
    /// Seeded like NetHack: the little-endian bytes of the seed.
    pub fn new(seed: u64) -> Rng {
        Rng::from_bytes(&seed.to_le_bytes())
    }

    pub fn from_bytes(seed: &[u8]) -> Rng {
        let mut rng = Rng { n: 0, r: vec![0; SZ], m: vec![0; SZ], a: 0, b: 0, c: 0 };
        rng.reseed(seed);
        rng
    }

    fn reseed(&mut self, seed: &[u8]) {
        let seed = &seed[..seed.len().min(SEED_SZ_MAX)];
        let full = seed.len() >> 3;
        for i in 0..full {
            let mut v = 0u64;
            for j in 0..8 {
                v |= (seed[i << 3 | j] as u64) << (j << 3);
            }
            self.r[i] ^= v;
        }
        let rest = seed.len() - (full << 3);
        if rest > 0 {
            let mut v = 0u64;
            for j in 0..rest {
                v |= (seed[full << 3 | j] as u64) << (j << 3);
            }
            self.r[full] ^= v;
        }
        let mut x = [0x9E37_79B9_7F4A_7C13u64; 8];
        for _ in 0..4 {
            mix(&mut x);
        }
        for i in (0..SZ).step_by(8) {
            for j in 0..8 {
                x[j] = x[j].wrapping_add(self.r[i + j]);
            }
            mix(&mut x);
            self.m[i..i + 8].copy_from_slice(&x);
        }
        for i in (0..SZ).step_by(8) {
            for j in 0..8 {
                x[j] = x[j].wrapping_add(self.m[i + j]);
            }
            mix(&mut x);
            self.m[i..i + 8].copy_from_slice(&x);
        }
        self.update();
    }

    fn update(&mut self) {
        let m = &mut self.m;
        let r = &mut self.r;
        let mut a = self.a;
        self.c = self.c.wrapping_add(1);
        let mut b = self.b.wrapping_add(self.c);
        let half = SZ / 2;
        for (base, other) in [(0usize, half), (half, 0usize)] {
            let mut i = base;
            while i < base + half {
                for step in 0..4 {
                    let x = m[i];
                    a = match step {
                        0 => !(a ^ (a << 21)),
                        1 => a ^ (a >> 5),
                        2 => a ^ (a << 12),
                        _ => a ^ (a >> 33),
                    }
                    .wrapping_add(m[i - base + other]);
                    let y = m[lower_bits(x)].wrapping_add(a).wrapping_add(b);
                    m[i] = y;
                    b = m[upper_bits(y)].wrapping_add(x);
                    r[i] = b;
                    i += 1;
                }
            }
        }
        self.b = b;
        self.a = a;
        self.n = SZ;
    }

    pub fn next_u64(&mut self) -> u64 {
        if self.n == 0 {
            self.update();
        }
        self.n -= 1;
        self.r[self.n]
    }

    /// Uniform in `0..n` without modulo bias (`isaac64_next_uint`).
    pub fn below(&mut self, n: u64) -> u64 {
        assert!(n > 0, "Rng::below(0)");
        loop {
            let r = self.next_u64();
            let v = r % n;
            let d = r - v;
            if d.wrapping_add(n - 1) >= d {
                return v;
            }
        }
    }

    /// `rn2(x)`: 0..x-1. Returns 0 for non-positive `x` like the C guard.
    pub fn rn2(&mut self, x: i32) -> i32 {
        if x <= 0 {
            return 0;
        }
        self.below(x as u64) as i32
    }

    /// `rnd(x)`: 1..x.
    pub fn rnd(&mut self, x: i32) -> i32 {
        if x <= 0 {
            return 1;
        }
        self.rn2(x) + 1
    }

    /// `rn1(x, y)`: y..y+x-1.
    pub fn rn1(&mut self, x: i32, y: i32) -> i32 {
        self.rn2(x) + y
    }

    /// `d(n, x)`: n dice of x sides.
    pub fn d(&mut self, n: i32, x: i32) -> i32 {
        (0..n.max(0)).map(|_| self.rnd(x)).sum()
    }

    /// `rnl(x)`: luck-adjusted rn2; good luck biases toward 0.
    pub fn rnl(&mut self, x: i32, luck: i32) -> i32 {
        if x <= 0 {
            return 0;
        }
        let mut adjustment = luck;
        if x <= 15 {
            adjustment = (luck.abs() + 1) / 3 * luck.signum();
        }
        let mut i = self.rn2(x);
        if adjustment != 0 && self.rn2(37 + adjustment.abs()) != 0 {
            i = (i - adjustment).clamp(0, x - 1);
        }
        i
    }

    /// `rne(x)`: 1 with decreasing chance of larger values, capped by hero level.
    pub fn rne(&mut self, x: i32, hero_level: i32) -> i32 {
        let cap = if hero_level < 15 { 5 } else { hero_level / 3 };
        let mut tmp = 1;
        while tmp < cap && self.rn2(x) == 0 {
            tmp += 1;
        }
        tmp
    }

    /// `rnz(i)`: randomized duration around `i`.
    pub fn rnz(&mut self, i: i32, hero_level: i32) -> i32 {
        let mut x = i as i64;
        let mut tmp = 1000i64 + self.rn2(1000) as i64;
        tmp *= self.rne(4, hero_level) as i64;
        if self.rn2(2) != 0 {
            x = x * tmp / 1000;
        } else {
            x = x * 1000 / tmp;
        }
        x as i32
    }

    /// True with probability `percent`/100.
    pub fn percent(&mut self, percent: i32) -> bool {
        self.rn2(100) < percent
    }

    pub fn choose<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            None
        } else {
            Some(&items[self.rn2(items.len() as i32) as usize])
        }
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.rn2(i as i32 + 1) as usize;
            items.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_stream() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        assert_ne!(Rng::new(1).next_u64(), Rng::new(2).next_u64());
    }

    #[test]
    fn dice_ranges() {
        let mut r = Rng::new(7);
        for _ in 0..2000 {
            assert!((0..6).contains(&r.rn2(6)));
            assert!((1..=6).contains(&r.rnd(6)));
            assert!((3..=18).contains(&r.d(3, 6)));
            assert!((0..10).contains(&r.rnl(10, 13)));
        }
    }

    #[test]
    fn survives_serialization() {
        let mut r = Rng::new(99);
        r.next_u64();
        let mut copy: Rng = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(r.next_u64(), copy.next_u64());
    }
}
