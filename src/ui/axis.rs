//! Axis ticks and number formatting for the charts.

use crate::data::{Day, date};

/// "Nice" tick values (1, 2, 2.5, 5 × 10ⁿ) covering `min..=max`, at most
/// about `target` of them.
pub fn nice_ticks(min: f64, max: f64, target: usize) -> Vec<f64> {
    let span = max - min;
    if !(span.is_finite() && span > 0.0) || target == 0 {
        return vec![min];
    }
    let raw = span / target as f64;
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .into_iter()
        .map(|m| m * magnitude)
        .find(|s| span / s <= target as f64)
        .unwrap_or(10.0 * magnitude);
    let first = (min / step).ceil() * step;
    let mut ticks = Vec::new();
    let mut value = first;
    while value <= max + step * 1e-9 {
        ticks.push(value);
        value += step;
    }
    ticks
}

/// Grid steps for a date axis.
#[derive(Clone, Copy)]
enum Step {
    Days(i32),
    Months(u32),
    Years(i32),
}

impl Step {
    const LADDER: [Self; 12] = [
        Self::Days(1),
        Self::Days(2),
        Self::Days(7),
        Self::Days(14),
        Self::Months(1),
        Self::Months(2),
        Self::Months(3),
        Self::Months(6),
        Self::Years(1),
        Self::Years(2),
        Self::Years(5),
        Self::Years(10),
    ];

    fn approx_days(self) -> f64 {
        match self {
            Self::Days(d) => f64::from(d),
            Self::Months(m) => f64::from(m) * 30.44,
            Self::Years(y) => f64::from(y) * 365.25,
        }
    }
}

/// Tick positions on calendar boundaries (month starts, year starts, ...)
/// between two day numbers, with the step size in days for labelling.
pub fn date_ticks(min: f64, max: f64, max_labels: usize) -> (Vec<f64>, f64) {
    let span = max - min;
    let max_labels = max_labels.max(2) as f64;
    let Some(step) = Step::LADDER
        .into_iter()
        .find(|s| span / s.approx_days() <= max_labels)
    else {
        let ticks = nice_ticks(min, max, max_labels as usize);
        return (ticks, 3650.0);
    };
    let step_size = step.approx_days();
    let (min_day, max_day) = (Day::from_f64(min.ceil()), Day::from_f64(max.floor()));
    let (mut y, mut m, _) = min_day.ymd();
    let mut marks = Vec::new();
    let mut push = |day: Option<Day>| {
        if let Some(day) = day.filter(|d| *d >= min_day && *d <= max_day) {
            marks.push(day.as_f64());
        }
    };
    match step {
        Step::Days(n) => {
            let first = min_day.0 - min_day.0.rem_euclid(n);
            (first..=max_day.0)
                .step_by(n as usize)
                .for_each(|d| push(Some(Day(d))));
        }
        Step::Months(n) => {
            m = ((m - 1) / n) * n + 1;
            while Day::from_ymd(y, m, 1).is_some_and(|d| d <= max_day) {
                push(Day::from_ymd(y, m, 1));
                m += n;
                if m > 12 {
                    m -= 12;
                    y += 1;
                }
            }
        }
        Step::Years(n) => {
            let mut year = y - y.rem_euclid(n);
            while Day::from_ymd(year, 1, 1).is_some_and(|d| d <= max_day) {
                push(Day::from_ymd(year, 1, 1));
                year += n;
            }
        }
    }
    (marks, step_size)
}

pub fn format_date_tick(value: f64, step_size: f64) -> String {
    let (y, m, d) = Day::from_f64(value).ymd();
    if step_size >= 365.0 {
        format!("{y}")
    } else if step_size >= 28.0 {
        format!("{} {y}", date::month_abbrev(m))
    } else {
        format!("{d} {} {y}", date::month_abbrev(m))
    }
}

/// Compact axis numbers: 950, 25k, 1.5M.
pub fn format_si(value: f64) -> String {
    let magnitude = value.abs();
    let (scaled, suffix) = if magnitude >= 1e9 {
        (value / 1e9, "G")
    } else if magnitude >= 1e6 {
        (value / 1e6, "M")
    } else if magnitude >= 1e4 {
        (value / 1e3, "k")
    } else {
        (value, "")
    };
    let mut text = format!("{scaled:.2}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text + suffix
}

/// 1234567 -> "1.23M", 45600 -> "45.6k".
pub fn compact(value: f64) -> String {
    if value >= 1e6 {
        format!("{:.2}M", value / 1e6)
    } else if value >= 1e3 {
        format!("{:.1}k", value / 1e3)
    } else {
        format!("{value:.0}")
    }
}

/// Values in tables: whole numbers once large, else two decimals.
pub fn format_value(value: f64) -> String {
    // Running sums (smoothing) leave float residue such as -1e-13 where a
    // series drops to zero; it must not print as "-0.00".
    let value = if value.abs() < 0.005 { 0.0 } else { value };
    if value >= 100_000.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_never_show_negative_zero() {
        assert_eq!(format_value(-1e-13), "0.00");
        assert_eq!(format_value(-0.001), "0.00");
        assert_eq!(format_value(12.345), "12.35");
        assert_eq!(format_value(250_000.4), "250000");
    }

    #[test]
    fn nice_ticks_cover_range() {
        assert_eq!(
            nice_ticks(0.0, 100.0, 5),
            vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0]
        );
        assert_eq!(nice_ticks(0.0, 7.0, 4), vec![0.0, 2.0, 4.0, 6.0]);
        assert_eq!(nice_ticks(0.0, 0.0, 4), vec![0.0]);
    }

    #[test]
    fn date_ticks_fall_on_year_starts() {
        let from = Day::from_ymd(1936, 1, 1).unwrap().as_f64();
        let to = Day::from_ymd(1945, 6, 1).unwrap().as_f64();
        let (ticks, step) = date_ticks(from, to, 10);
        assert!(step >= 365.0);
        assert_eq!(format_date_tick(ticks[0], step), "1936");
        assert_eq!(ticks.len(), 10);
    }

    #[test]
    fn si_is_compact() {
        assert_eq!(format_si(950.0), "950");
        assert_eq!(format_si(25_000.0), "25k");
        assert_eq!(format_si(1_500_000.0), "1.5M");
    }
}
