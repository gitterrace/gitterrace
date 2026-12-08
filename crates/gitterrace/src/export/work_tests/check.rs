//! The two judgments on a run's counts: drift from the checked-in baseline, and growth of the
//! work per unit between scenarios of different size. Pure, so a red case feeds them numbers.

use std::collections::BTreeMap;

/// Scenario name, then counter name, then the count.
pub(super) type Counts = BTreeMap<String, BTreeMap<String, u64>>;

/// How far work per unit may grow from the smallest scenario to a larger one, in percent. Linear
/// work holds it at 100. A scan that reads every earlier page again for each new one, or every
/// earlier byte of a page for each new link, climbs past it by a multiple the size steps make.
const BAND_PERCENT: u128 = 125;

fn count(now: &Counts, scenario: &str, counter: &str) -> u64 {
    now.get(scenario).and_then(|c| c.get(counter)).copied().unwrap_or(0)
}

/// One line per count that differs from `baseline`, naming the scenario and the counter, and per
/// scenario or counter present on one side only. Counts are exact: they hold no clock.
pub(super) fn drift(baseline: &Counts, now: &Counts) -> Vec<String> {
    let mut out = Vec::new();
    for (scenario, counters) in now {
        let Some(base) = baseline.get(scenario) else {
            out.push(format!("{scenario}: run now, absent from the baseline"));
            continue;
        };
        for (name, n) in counters {
            match base.get(name) {
                Some(b) if b == n => {}
                Some(b) => out.push(format!(
                    "{scenario} {name}: baseline {b}, now {n} ({:+})",
                    i128::from(*n) - i128::from(*b)
                )),
                None => out.push(format!("{scenario} {name}: now {n}, absent from the baseline")),
            }
        }
        for name in base.keys().filter(|k| !counters.contains_key(*k)) {
            out.push(format!("{scenario} {name}: in the baseline, not counted now"));
        }
    }
    for scenario in baseline.keys().filter(|s| !now.contains_key(*s)) {
        out.push(format!("{scenario}: in the baseline, not run now"));
    }
    out
}

/// Zero where something must have been counted: the feature is off, or a hook went missing.
fn uncounted(now: &Counts, scenarios: &[String], counters: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for s in scenarios {
        for c in counters {
            if count(now, s, c) == 0 {
                out.push(format!("{s} {c}: zero, nothing was counted"));
            }
        }
    }
    out
}

/// `num` per `den` must stay flat from the first scenario to each later one: the scenarios are
/// one page growing, so work per byte of it is the same at every size.
pub(super) fn flat(now: &Counts, scenarios: &[String], num: &str, den: &str) -> Vec<String> {
    let missing = uncounted(now, scenarios, &[num, den]);
    let Some((first, rest)) = scenarios.split_first().filter(|_| missing.is_empty()) else {
        return missing;
    };
    let (n0, d0) = (u128::from(count(now, first, num)), u128::from(count(now, first, den)));
    let mut out = Vec::new();
    for s in rest {
        let (n, d) = (u128::from(count(now, s, num)), u128::from(count(now, s, den)));
        if n * d0 * 100 > n0 * d * BAND_PERCENT {
            out.push(format!(
                "{num} per {den} grew from {:.2} in {first} to {:.2} in {s} (band {BAND_PERCENT}%)",
                n0 as f64 / d0 as f64,
                n as f64 / d as f64
            ));
        }
    }
    out
}

/// What each added unit costs must stay flat: `num` gained per `den` gained between two sizes.
/// The scenarios share a fixed part (the insights pages, the root) that has no `den` of its
/// own, so the totals' ratio drifts with size even for linear work. The difference between two
/// sizes leaves the fixed part out, and a scan that revisits earlier pages shows as a slope that
/// rises with each size.
pub(super) fn marginal(now: &Counts, scenarios: &[String], num: &str, den: &str) -> Vec<String> {
    let missing = uncounted(now, scenarios, &[num, den]);
    if !missing.is_empty() || scenarios.len() < 3 {
        return missing;
    }
    let step = |a: &String, b: &String| {
        (
            count(now, b, num).checked_sub(count(now, a, num)),
            count(now, b, den).checked_sub(count(now, a, den)),
        )
    };
    let mut out = Vec::new();
    let Some(lo) = scenarios.windows(2).next().map(|w| step(&w[0], &w[1])) else {
        return out;
    };
    let (Some(lo_n), Some(lo_d)) = (lo.0.filter(|n| *n > 0), lo.1.filter(|d| *d > 0)) else {
        return vec![format!("{} to {}: {num} or {den} did not grow", scenarios[0], scenarios[1])];
    };
    for w in scenarios.windows(2).skip(1) {
        let (n, d) = step(&w[0], &w[1]);
        let (Some(n), Some(d)) = (n.filter(|n| *n > 0), d.filter(|d| *d > 0)) else {
            out.push(format!("{} to {}: {num} or {den} did not grow", w[0], w[1]));
            continue;
        };
        if u128::from(n) * u128::from(lo_d) * 100 > u128::from(lo_n) * u128::from(d) * BAND_PERCENT
        {
            out.push(format!(
                "{num} per added {den} rose from {:.2} ({} to {}) to {:.2} ({} to {}) (band \
                 {BAND_PERCENT}%)",
                lo_n as f64 / lo_d as f64,
                scenarios[0],
                scenarios[1],
                n as f64 / d as f64,
                w[0],
                w[1]
            ));
        }
    }
    out
}

/// The scenario names a size list makes, `pages-8`.
pub(super) fn names(prefix: &str, sizes: &[usize], suffix: &str) -> Vec<String> {
    sizes.iter().map(|n| format!("{prefix}{n}{suffix}")).collect()
}

#[cfg(test)]
mod tests {
    use super::{Counts, drift, flat, marginal, names};
    use crate::export::work_tests::scenarios::{PAGE_SIZES, links_page};

    fn row(pairs: &[(&str, u64)]) -> std::collections::BTreeMap<String, u64> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
    }

    /// Three commits' worth of pages at each size, over a fixed part of 40 pages of 5000 bytes
    /// each, with `per_commit(n)` the link-scan bytes the commits cost.
    fn export_counts(per_commit: impl Fn(u64) -> u64) -> Counts {
        PAGE_SIZES
            .iter()
            .map(|&n| {
                let n = n as u64;
                let counts =
                    [("pages_rendered", 40 + 3 * n), ("link_scan_steps", 200_000 + per_commit(n))];
                (format!("pages-{n}"), row(&counts))
            })
            .collect()
    }

    /// The scan before the fix, counted the way the counter counts it: every marker searched from
    /// the scan position at every target, each search paying the bytes it examined.
    fn rescan_steps(html: &str) -> u64 {
        let (mut pos, mut steps) = (0, 0);
        loop {
            let mut first: Option<(usize, usize)> = None;
            for m in crate::export::relative::MARKERS {
                let rest = &html[pos..];
                steps += rest.find(m).map_or(rest.len(), |i| i + m.len()) as u64;
                if let Some(i) = rest.find(m) {
                    first = first.filter(|(best, _)| *best <= i).or(Some((i, m.len())));
                }
            }
            let Some((at, len)) = first else { return steps };
            let end = html[pos + at + len..].find('"').map_or(html.len(), |e| pos + at + len + e);
            steps += (end - pos - at - len + 1) as u64;
            pos = end;
        }
    }

    fn link_counts(steps: impl Fn(&str) -> u64) -> Counts {
        crate::export::work_tests::scenarios::LINK_SIZES
            .iter()
            .map(|&x| {
                let html = links_page(x);
                let counts =
                    [("link_scan_steps", steps(&html)), ("bytes_scanned", html.len() as u64)];
                (format!("links-{x}x"), row(&counts))
            })
            .collect()
    }

    /// Guard class: work per page that grows with the page count. Linear work, whatever its
    /// fixed part, passes; a scan that rereads every earlier commit's pages for each new commit
    /// is red, and so is one that is 3x the cost at every size but still linear only when the
    /// fixed part is left out (the slope, not the total, is judged).
    #[test]
    fn work_that_grows_faster_than_the_page_count_is_refused() {
        let pages = names("pages-", &PAGE_SIZES, "");
        let linear = export_counts(|n| 3 * n * 4000);
        assert_eq!(
            marginal(&linear, &pages, "link_scan_steps", "pages_rendered"),
            Vec::<String>::new()
        );
        let rereads = export_counts(|n| 3 * n * 4000 + n * n * 4000);
        let red = marginal(&rereads, &pages, "link_scan_steps", "pages_rendered");
        assert_eq!(red.len(), 1, "{red:?}");
        assert!(red[0].contains("pages-24") && red[0].contains("pages-72"), "{red:?}");
    }

    /// Guard class: the work on one page that grows with the page's own links. The scan as it
    /// was written first, counted by the counter's rule, is red on a page that doubles and
    /// doubles again. A cost proportional to the bytes is green.
    #[test]
    fn work_that_grows_faster_than_one_pages_size_is_refused() {
        let links = names("links-", &crate::export::work_tests::scenarios::LINK_SIZES, "x");
        let red = flat(&link_counts(rescan_steps), &links, "link_scan_steps", "bytes_scanned");
        assert_eq!(red.len(), 2, "both larger pages cost more per byte: {red:?}");
        let ideal = link_counts(|html| 3 * html.len() as u64);
        assert_eq!(flat(&ideal, &links, "link_scan_steps", "bytes_scanned"), Vec::<String>::new());
    }

    /// Guard class: a check that passes because nothing was counted (the feature off, a hook
    /// removed): zero fails whatever it is compared with.
    #[test]
    fn a_counter_that_stayed_zero_is_refused() {
        let pages = names("pages-", &PAGE_SIZES, "");
        let mut none = export_counts(|n| n);
        none.get_mut("pages-8").expect("scenario").insert("pages_rendered".into(), 0);
        let red = marginal(&none, &pages, "link_scan_steps", "pages_rendered");
        assert_eq!(red, vec!["pages-8 pages_rendered: zero, nothing was counted".to_owned()]);
    }

    #[test]
    fn drift_names_each_scenario_and_counter_that_moved() {
        let base: Counts = [
            ("a".to_owned(), row(&[("x", 10), ("y", 5), ("gone", 1)])),
            ("b".to_owned(), row(&[("x", 1)])),
        ]
        .into();
        let now: Counts = [
            ("a".to_owned(), row(&[("x", 10), ("y", 7), ("new", 2)])),
            ("c".to_owned(), row(&[("x", 1)])),
        ]
        .into();
        assert_eq!(
            drift(&base, &now),
            [
                "a new: now 2, absent from the baseline",
                "a y: baseline 5, now 7 (+2)",
                "a gone: in the baseline, not counted now",
                "c: run now, absent from the baseline",
                "b: in the baseline, not run now",
            ]
        );
        assert_eq!(drift(&base, &base).len(), 0);
    }
}
