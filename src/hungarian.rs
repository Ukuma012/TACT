//! Dense linear sum assignment (Hungarian algorithm with potentials,
//! O(rows^2 * cols)).

/// Minimum-cost assignment of every row to a distinct column.
///
/// Returns the total cost and, for each row, its assigned column. Requires
/// `rows <= cols` and a rectangular matrix.
pub fn kuhn_munkres_min(cost: &[Vec<i64>]) -> (i64, Vec<usize>) {
    let n = cost.len();
    let m = cost.first().map_or(0, Vec::len);
    assert!(n <= m, "kuhn_munkres_min needs rows <= cols ({n} > {m})");
    assert!(cost.iter().all(|row| row.len() == m), "ragged cost matrix");

    // 1-indexed; index 0 is the virtual row / column.
    let mut u = vec![0i64; n + 1];
    let mut v = vec![0i64; m + 1];
    let mut row_of = vec![0usize; m + 1];
    let mut way = vec![0usize; m + 1];

    for i in 1..=n {
        row_of[0] = i;
        let mut j0 = 0;
        let mut minv = vec![i64::MAX; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            used[j0] = true;
            let i0 = row_of[j0];
            let mut delta = i64::MAX;
            let mut j1 = 0;
            for j in 1..=m {
                if used[j] {
                    continue;
                }
                let cur = cost[i0 - 1][j - 1] - u[i0] - v[j];
                if cur < minv[j] {
                    minv[j] = cur;
                    way[j] = j0;
                }
                if minv[j] < delta {
                    delta = minv[j];
                    j1 = j;
                }
            }
            for j in 0..=m {
                if used[j] {
                    u[row_of[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if row_of[j0] == 0 {
                break;
            }
        }
        while j0 != 0 {
            let j1 = way[j0];
            row_of[j0] = row_of[j1];
            j0 = j1;
        }
    }

    let mut assignment = vec![0usize; n];
    for j in 1..=m {
        if row_of[j] != 0 {
            assignment[row_of[j] - 1] = j - 1;
        }
    }
    let total = assignment.iter().enumerate().map(|(i, &j)| cost[i][j]).sum();
    (total, assignment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn brute_force(cost: &[Vec<i64>]) -> i64 {
        fn go(cost: &[Vec<i64>], i: usize, used: &mut Vec<bool>) -> i64 {
            if i == cost.len() {
                return 0;
            }
            let mut best = i64::MAX;
            for j in 0..used.len() {
                if !used[j] {
                    used[j] = true;
                    best = best.min(cost[i][j] + go(cost, i + 1, used));
                    used[j] = false;
                }
            }
            best
        }
        go(cost, 0, &mut vec![false; cost.first().map_or(0, Vec::len)])
    }

    #[test]
    fn matches_brute_force() {
        let mut rng = Rng::new(1);
        for _ in 0..500 {
            let n = 1 + rng.below(5);
            let m = n + rng.below(4);
            let cost: Vec<Vec<i64>> = (0..n)
                .map(|_| (0..m).map(|_| rng.below(50) as i64).collect())
                .collect();
            let (total, assignment) = kuhn_munkres_min(&cost);
            assert_eq!(total, brute_force(&cost));
            let mut cols = assignment.clone();
            cols.sort_unstable();
            cols.dedup();
            assert_eq!(cols.len(), n, "columns must be distinct");
            assert!(assignment.iter().all(|&j| j < m));
        }
    }

    #[test]
    fn empty() {
        assert_eq!(kuhn_munkres_min(&[]), (0, vec![]));
    }
}
