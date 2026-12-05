//! Ranking countries by output on one date.

use crate::data::{Dataset, Metric};

/// One ranked country.
#[derive(Debug, PartialEq)]
pub struct Ranked {
    pub row: usize,
    pub value: f64,
    pub share: f64,
}

/// Countries with a positive value on `day`, largest first. `window` = 0 ranks
/// the running total up to `day`; otherwise the average of the last `window`
/// days (1 = that day alone). `metrics` are added together.
pub fn rank(dataset: &Dataset, metrics: &[Metric], day: usize, window: usize) -> Vec<Ranked> {
    if dataset.dates().is_empty() {
        return Vec::new();
    }
    let day = day.min(dataset.dates().len() - 1);
    let start = if window == 0 {
        0
    } else {
        (day + 1).saturating_sub(window)
    };
    let days = (day + 1 - start) as f64;
    let mut ranked: Vec<Ranked> = (0..dataset.tags().len())
        .map(|row| {
            let sum: f64 = metrics
                .iter()
                .map(|&m| dataset.row(m, row)[start..=day].iter().sum::<f64>())
                .sum();
            let value = if window == 0 { sum } else { sum / days };
            Ranked {
                row,
                value,
                share: 0.0,
            }
        })
        .filter(|r| r.value > 0.0)
        .collect();
    let world: f64 = ranked.iter().map(|r| r.value).sum();
    for r in &mut ranked {
        r.share = r.value / world * 100.0;
    }
    ranked.sort_by(|a, b| b.value.total_cmp(&a.value));
    ranked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Accumulator;

    #[test]
    fn ranks_by_day_average_and_total() {
        let mut acc = Accumulator::new();
        acc.ingest(
            b"1:00, 1 Jan, 1936 GER MIL 1 10.0\n1:00, 1 Jan, 1936 SOV MIL 1 30.0\n\
              1:00, 2 Jan, 1936 GER MIL 1 50.0\n1:00, 2 Jan, 1936 SOV MIL 1 10.0\n\
              1:00, 2 Jan, 1936 SOV CIV 1 100.0\n",
        );
        let ds = acc.to_dataset();
        let tag = |r: &Ranked| ds.tags()[r.row].to_string();

        let day2 = rank(&ds, &[Metric::Mil], 1, 1);
        assert_eq!(day2.iter().map(tag).collect::<Vec<_>>(), ["GER", "SOV"]);
        assert_eq!((day2[0].value, day2[0].share.round()), (50.0, 83.0));

        let avg = rank(&ds, &[Metric::Mil], 1, 2);
        assert_eq!((tag(&avg[0]), avg[0].value), ("GER".into(), 30.0));
        assert_eq!(avg[1].value, 20.0);

        let total = rank(&ds, &[Metric::Mil], 1, 0);
        assert_eq!((total[0].value, total[1].value), (60.0, 40.0));

        let all = rank(&ds, &Metric::ALL, 1, 1);
        assert_eq!((tag(&all[0]), all[0].value), ("SOV".into(), 110.0));
        assert!(rank(&ds, &[Metric::Nav], 1, 1).is_empty());
    }
}
