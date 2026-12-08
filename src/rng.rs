//! Random helpers on top of `mapf_rs::base::Rng` (SplitMix64).

pub use mapf_rs::base::Rng;

/// Uniform sample in `[0, 1)`.
pub fn unit_f64(rng: &mut Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

/// `k` distinct elements of `items` in random order (all of them, shuffled,
/// if `k >= items.len()`).
pub fn sample<T: Copy>(rng: &mut Rng, items: &[T], k: usize) -> Vec<T> {
    let mut pool = items.to_vec();
    let k = k.min(pool.len());
    for i in 0..k {
        let j = i + rng.below(pool.len() - i);
        pool.swap(i, j);
    }
    pool.truncate(k);
    pool
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_is_distinct_and_clamped() {
        let mut rng = Rng::new(7);
        let items: Vec<usize> = (0..20).collect();
        for k in [0, 1, 5, 20, 30] {
            let mut s = sample(&mut rng, &items, k);
            assert_eq!(s.len(), k.min(20));
            s.sort_unstable();
            s.dedup();
            assert_eq!(s.len(), k.min(20));
        }
    }

    #[test]
    fn unit_f64_in_range() {
        let mut rng = Rng::new(0);
        for _ in 0..10_000 {
            let x = unit_f64(&mut rng);
            assert!((0.0..1.0).contains(&x));
        }
    }
}
