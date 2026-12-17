//! DG-4a: nearest-rank percentiles with censoring, order-statistic intervals and means, in integers (contract rule
//! 13, test 11). The committed tables were computed offline with exact big-integer and 80-digit decimal arithmetic.

use goals::stats::{Bound, Estimate, Summary, isqrt_u128, mean, percentile, ranks};

fn data(name: &str) -> Vec<Vec<i64>> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows = Vec::new();
    for line in text.lines().skip(1) {
        let cells = line.split(',').map(|c| c.trim());
        rows.push(
            cells
                .map(|c| c.parse().unwrap_or(i64::from(c.as_bytes()[0])))
                .collect(),
        );
    }
    rows
}

#[test]
fn ranks_match_the_offline_table() {
    let rows = data("percentile_ranks.csv");
    assert!(rows.len() >= 81);
    for r in rows {
        let (n, p) = (r[0] as u32, r[1] as u32);
        assert_eq!(ranks(n, p), (r[2] as u32, r[3], r[4]), "n {n} p {p}");
    }
}

fn reached(values: &[i64]) -> Vec<Option<i64>> {
    values.iter().map(|v| Some(*v)).collect()
}

#[test]
fn percentiles_and_censoring() {
    // n = 16, values 10, 20, ..., 160 shuffled: p50 is rank 8 (80), interval ranks 4 and 13.
    let mut v: Vec<i64> = (1..=16).map(|i| i * 10).collect();
    v.reverse();
    let s = percentile(&reached(&v), 50, true);
    assert_eq!(s.estimate, Estimate::At(80));
    assert_eq!(s.interval, [Bound::At(40), Bound::At(130)]);
    assert_eq!((s.runs, s.censored, s.missing), (16, 0, 0));
    // The 5th percentile's lower rank is below 1: Open.
    let s = percentile(&reached(&v), 5, true);
    assert_eq!(s.estimate, Estimate::At(10));
    assert_eq!(s.interval, [Bound::Open, Bound::At(40)]);
    // The 95th's upper rank is 18 > 16: Open without censoring, NotReached for a time-to with a censored run.
    let s = percentile(&reached(&v), 95, true);
    assert_eq!(s.estimate, Estimate::At(160));
    assert_eq!(s.interval, [Bound::At(130), Bound::Open]);
    let mut censored = reached(&v[..15]);
    censored.push(None);
    let s = percentile(&censored, 95, true);
    assert_eq!(
        s.estimate,
        Estimate::NotReached,
        "rank 16 is the censored run"
    );
    assert_eq!(s.interval, [Bound::At(140), Bound::NotReached]);
    assert_eq!((s.runs, s.censored, s.missing), (16, 1, 0));
    // An upper rank among censored runs is NotReached; so is a lower one.
    let mut half: Vec<Option<i64>> = reached(&[5, 6, 7, 8, 9, 10, 11, 12]);
    half.extend([None; 8]);
    let s = percentile(&half, 50, true);
    assert_eq!(s.estimate, Estimate::At(12));
    assert_eq!(s.interval, [Bound::At(8), Bound::NotReached]);
    let s = percentile(&half, 90, true);
    assert_eq!(s.estimate, Estimate::NotReached);
    assert_eq!(s.interval, [Bound::NotReached, Bound::NotReached]);
    // For other metrics, nothing is missing: left out and counted.
    let mut missing = reached(&v);
    missing.extend([None, None, None]);
    let s = percentile(&missing, 50, false);
    assert_eq!(s.estimate, Estimate::At(80));
    assert_eq!((s.runs, s.censored, s.missing), (16, 0, 3));
    let s = percentile(&[None, None], 50, false);
    assert_eq!(s.estimate, Estimate::NoData);
    assert_eq!(s.interval, [Bound::Open, Bound::Open]);
    assert_eq!((s.runs, s.missing), (0, 2));
    let s = percentile(&[None, None], 50, true);
    assert_eq!(s.estimate, Estimate::NotReached);
    // n = 100 and 10,000 against the rank table.
    for n in [100u32, 10_000] {
        let v: Vec<Option<i64>> = (0..n).rev().map(|i| Some(i64::from(i) * 3 + 1)).collect();
        for p in [1, 25, 50, 99] {
            let (k, l, u) = ranks(n, p);
            let at = |rank: i64| Bound::At((rank - 1) * 3 + 1);
            let lower = if l < 1 { Bound::Open } else { at(l) };
            let upper = if u > i64::from(n) { Bound::Open } else { at(u) };
            let s = percentile(&v, p, false);
            assert_eq!(
                s.estimate,
                Estimate::At((i64::from(k) - 1) * 3 + 1),
                "n {n} p {p}"
            );
            assert_eq!(s.interval, [lower, upper], "n {n} p {p}");
        }
    }
}

fn series(kind: i64, n: i64) -> Vec<Option<i64>> {
    (0..n)
        .map(|i| {
            Some(match kind as u8 {
                b'a' => (i * 7919) % 1009 - 500,
                b'b' => (1 << 40) - i % 7,
                b'c' => -(1 << 40) + 3 * i,
                _ => i * i,
            })
        })
        .collect()
}

#[test]
fn means_match_the_offline_table() {
    let rows = data("means.csv");
    assert_eq!(rows.len(), 20);
    for r in rows {
        let s: Summary = mean(&series(r[0], r[1])).unwrap();
        assert_eq!(s.estimate, Estimate::At(r[2]), "{r:?}");
        assert_eq!(s.interval, [Bound::At(r[3]), Bound::At(r[4])], "{r:?}");
        assert_eq!(s.runs, r[1] as u32);
    }
    let one = mean(&[Some(5), None]).unwrap();
    assert_eq!(one.estimate, Estimate::At(5));
    assert_eq!(one.interval, [Bound::Open, Bound::Open], "n < 2");
    assert_eq!(one.missing, 1);
    assert_eq!(mean(&[None]).unwrap().estimate, Estimate::NoData);
    assert_eq!(
        mean(&[Some(-7), Some(-8)]).unwrap().estimate,
        Estimate::At(-8),
        "floor"
    );
    assert_eq!(mean(&[Some(1), Some(1 << 40), Some((1 << 40) + 1)]), Err(2));
    assert_eq!(mean(&[Some(-(1 << 40) - 1)]), Err(0));
}

#[test]
fn integer_square_root() {
    for x in [
        0u128,
        1,
        2,
        3,
        4,
        15,
        16,
        17,
        1 << 100,
        (1 << 122) + 12345,
        u128::MAX,
    ] {
        let r = isqrt_u128(x);
        assert!(r * r <= x, "{x}");
        assert!((r + 1).checked_mul(r + 1).is_none_or(|sq| sq > x), "{x}");
    }
}
