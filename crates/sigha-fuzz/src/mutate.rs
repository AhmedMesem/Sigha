//! The mutator and the seed corpus.
//!
//! An input is a pure function of (seed, index), so any finding can be rebuilt
//! from two numbers, and a run splits into as many children as it likes without
//! changing what it covers.

/// splitmix64: the mixing step, so that neighbouring indices give unrelated
/// streams. Written here because the tree takes no crate for it.
fn splitmix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

/// The input for one iteration: a seed corpus member, then one to six
/// mutations. Deterministic in (seed, index) alone.
pub fn input(seed: u64, index: u64, seeds: &[Vec<u8>]) -> Vec<u8> {
    let mut rng = Rng::new(splitmix(seed ^ splitmix(index)));
    if seeds.is_empty() {
        return Vec::new();
    }
    let mut b = seeds[rng.below(seeds.len())].clone();
    if b.is_empty() {
        b.push(0);
    }
    let rounds = 1 + rng.below(6);
    for _ in 0..rounds {
        match rng.below(9) {
            0 => {
                let p = rng.below(b.len());
                b[p] ^= 1 << rng.below(8);
            }
            1 => {
                let p = rng.below(b.len());
                b[p] = (rng.next() & 0xff) as u8;
            }
            2 => {
                let p = rng.below(b.len());
                b[p] = b[p].wrapping_add(1 + rng.below(4) as u8);
            }
            3 => {
                let p = rng.below(b.len());
                b.insert(p, (rng.next() & 0xff) as u8);
            }
            4 => {
                if b.len() > 1 {
                    let p = rng.below(b.len());
                    b.remove(p);
                }
            }
            5 => {
                let p = rng.below(b.len());
                let n = 1 + rng.below(4.min(b.len() - p));
                let slice = b[p..p + n].to_vec();
                let q = rng.below(b.len());
                for (k, x) in slice.into_iter().enumerate() {
                    b.insert(q + k, x);
                }
            }
            6 => {
                // A length, a count, an offset: the four-byte numbers a reader
                // trusts before it has anything to check them against.
                let p = rng.below(b.len());
                let v: u32 = match rng.below(6) {
                    0 => 0,
                    1 => 1,
                    2 => 0x7fff,
                    3 => 0xffff,
                    4 => 0x8000,
                    _ => rng.next() as u32,
                };
                let by = v.to_le_bytes();
                for k in 0..4.min(b.len() - p) {
                    b[p + k] = by[k];
                }
            }
            7 => {
                let p = rng.below(b.len());
                b.truncate(p.max(1));
            }
            _ => {
                let other = &seeds[rng.below(seeds.len())];
                if !other.is_empty() {
                    let p = rng.below(b.len());
                    let q = rng.below(other.len());
                    let n = 1 + rng.below((other.len() - q).min(16));
                    for (k, x) in other[q..q + n].iter().enumerate() {
                        if p + k < b.len() {
                            b[p + k] = *x;
                        } else {
                            b.push(*x);
                        }
                    }
                }
            }
        }
    }
    b
}
