//! Gate result and order: the one rule every view uses (C2, GAT-01, R2).
//!
//! The result table comes from the v0.4 stories: an explicit failure or a non-zero exit fails;
//! `pass` or exit 0 without evidence of failure passes; anything else is unknown.

use serde::{Deserialize, Serialize};

use crate::parse::GateRun;

/// Result of one gate run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum GateOutcome {
    Passed,
    Failed,
    #[default]
    Unknown,
}

/// The result table (GAT-01). `status` is trimmed and compared without case; `""` is absent.
pub fn outcome(status: Option<&str>, exit: Option<i64>) -> GateOutcome {
    let status = status.map(str::trim).filter(|s| !s.is_empty());
    let says = |word: &str| status.is_some_and(|s| s.eq_ignore_ascii_case(word));
    if says("fail") || exit.is_some_and(|e| e != 0) {
        GateOutcome::Failed
    } else if says("pass") || exit == Some(0) {
        GateOutcome::Passed
    } else {
        GateOutcome::Unknown
    }
}

/// Totals for the gates header and filters (GAT-03). Skipped lines are not runs (GAT-02).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GateCounts {
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub runs: usize,
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub passed: usize,
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub failed: usize,
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub unknown: usize,
}

pub fn gate_counts(runs: &[GateRun]) -> GateCounts {
    let mut c = GateCounts {
        runs: runs.len(),
        ..GateCounts::default()
    };
    for r in runs {
        match r.outcome {
            GateOutcome::Passed => c.passed += 1,
            GateOutcome::Failed => c.failed += 1,
            GateOutcome::Unknown => c.unknown += 1,
        }
    }
    c
}

/// R2 order key for runs given in file order: a valid date, inherited by undated runs from the
/// nearest dated run before them (so they stay where they appear), then the file position.
fn order_keys(runs: &[GateRun]) -> Vec<(i128, usize)> {
    let mut last = i128::MIN;
    runs.iter()
        .enumerate()
        .map(|(i, r)| {
            if let Some(t) = r.ts.as_deref().and_then(parse_ts) {
                last = t;
            }
            (last, i)
        })
        .collect()
}

/// Most recent first by R2. `runs` must be in file order, as [`crate::parse::jsonl`] returns them.
pub fn newest_first(runs: &mut Vec<GateRun>) {
    let keys = order_keys(runs);
    let mut paired: Vec<((i128, usize), GateRun)> = keys.into_iter().zip(runs.drain(..)).collect();
    paired.sort_by_key(|p| std::cmp::Reverse(p.0));
    runs.extend(paired.into_iter().map(|(_, r)| r));
}

/// The last gate by R2, optionally within one level (compared without case). `runs` in file order.
pub fn last_gate<'a>(runs: &'a [GateRun], level: Option<&str>) -> Option<&'a GateRun> {
    last_gate_index(runs, level).map(|i| &runs[i])
}

/// [`last_gate`] as a position into `runs` (file order), for callers that keep the line.
pub fn last_gate_index(runs: &[GateRun], level: Option<&str>) -> Option<usize> {
    order_keys(runs)
        .into_iter()
        .zip(runs)
        .filter(|(_, r)| match level {
            None => true,
            Some(l) => r
                .level
                .as_deref()
                .is_some_and(|x| x.trim().eq_ignore_ascii_case(l)),
        })
        .max_by_key(|(k, _)| *k)
        .map(|((_, i), _)| i)
}

/// The last gate of every level by R2, as positions into `runs` (file order), in the order each
/// level first appears. Levels are compared trimmed and without case; runs without a level are a
/// level of their own (`None`).
pub fn last_per_level(runs: &[GateRun]) -> Vec<(Option<String>, usize)> {
    let level_of = |r: &GateRun| {
        r.level
            .as_deref()
            .map(|l| l.trim().to_lowercase())
            .filter(|l| !l.is_empty())
    };
    let mut best: Vec<(Option<String>, (i128, usize))> = Vec::new();
    for (key, run) in order_keys(runs).into_iter().zip(runs) {
        let level = level_of(run);
        match best.iter_mut().find(|(l, _)| *l == level) {
            Some((_, k)) if key > *k => *k = key,
            Some(_) => {}
            None => best.push((level, key)),
        }
    }
    best.into_iter().map(|(l, (_, i))| (l, i)).collect()
}

/// RFC 3339 / ISO 8601 date-time as nanoseconds since the epoch, or `None` when not a valid date.
/// `YYYY-MM-DD[(T| )HH:MM[:SS[.f]]][Z|±HH:MM|±HHMM]`; without offset it is read as UTC.
pub fn parse_ts(s: &str) -> Option<i128> {
    let s = s.trim();
    let b = s.as_bytes();
    let num = |from: usize, len: usize| -> Option<i64> {
        let part = s.get(from..from + len)?;
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if b.len() < 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let (y, mo, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    if !(1..=12).contains(&mo) || d < 1 || d > days_in_month(y, mo) {
        return None;
    }
    let mut secs = days_from_civil(y, mo, d) * 86_400;
    let mut nanos: i64 = 0;
    let mut i = 10;
    if i < b.len() {
        if !matches!(b[i], b'T' | b't' | b' ') {
            return None;
        }
        let (h, mi) = (num(i + 1, 2)?, num(i + 4, 2)?);
        if b.get(i + 3) != Some(&b':') || h > 23 || mi > 59 {
            return None;
        }
        secs += h * 3600 + mi * 60;
        i += 6;
        if b.get(i) == Some(&b':') {
            let sec = num(i + 1, 2)?;
            if sec > 60 {
                return None;
            }
            secs += sec;
            i += 3;
            if b.get(i) == Some(&b'.') {
                let start = i + 1;
                let mut end = start;
                while end < b.len() && b[end].is_ascii_digit() {
                    end += 1;
                }
                if end == start {
                    return None;
                }
                let digits = &s[start..end.min(start + 9)];
                nanos = digits.parse::<i64>().ok()? * 10i64.pow(9 - digits.len() as u32);
                i = end;
            }
        }
        match b.get(i) {
            None => {}
            Some(b'Z' | b'z') if i + 1 == b.len() => {}
            Some(&sign @ (b'+' | b'-')) => {
                let oh = num(i + 1, 2)?;
                let om = match b.get(i + 3) {
                    Some(b':') if i + 6 == b.len() => num(i + 4, 2)?,
                    Some(_) if i + 5 == b.len() => num(i + 3, 2)?,
                    _ => return None,
                };
                if oh > 23 || om > 59 {
                    return None;
                }
                let off = oh * 3600 + om * 60;
                secs -= if sign == b'+' { off } else { -off };
            }
            _ => return None,
        }
    }
    Some(i128::from(secs) * 1_000_000_000 + i128::from(nanos))
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{Jsonl, jsonl};
    use GateOutcome::*;

    #[test]
    fn result_table() {
        // Every row of the stories' table, plus case, spaces and empty status.
        let rows: &[(Option<&str>, Option<i64>, GateOutcome)] = &[
            (Some("fail"), Some(0), Failed),
            (Some("fail"), None, Failed),
            (Some("fail"), Some(3), Failed),
            (Some("pass"), Some(1), Failed),
            (None, Some(2), Failed),
            (Some("weird"), Some(-1), Failed),
            (Some("pass"), Some(0), Passed),
            (Some("pass"), None, Passed),
            (None, Some(0), Passed),
            (None, None, Unknown),
            (Some("weird"), Some(0), Passed),
            (Some("weird"), None, Unknown),
            (Some(" FAIL "), None, Failed),
            (Some("Pass"), None, Passed),
            (Some(""), None, Unknown),
            (Some("  "), Some(0), Passed),
        ];
        for (status, exit, want) in rows {
            assert_eq!(outcome(*status, *exit), *want, "{status:?} {exit:?}");
        }
    }

    #[test]
    fn outcome_is_computed_when_read() {
        let r: Jsonl<GateRun> =
            jsonl("{\"status\":\"pass\",\"exit\":1}\n{\"exit\":\"0\"}\n{\"status\":\"skipped\"}");
        let got: Vec<GateOutcome> = r.items.iter().map(|g| g.outcome).collect();
        assert_eq!(got, [Failed, Passed, Unknown]);
        let c = gate_counts(&r.items);
        assert_eq!(
            (c.runs, c.passed, c.failed, c.unknown),
            (3, 1, 1, 1),
            "{c:?}"
        );
    }

    #[test]
    fn truncated_line_is_out_of_totals_and_counts_once_when_completed() {
        let full = "{\"ts\":\"2026-01-01T00:00:00Z\",\"status\":\"pass\",\"exit\":0}\n";
        let partial = format!("{full}{{\"ts\":\"2026-01-02T00:00:00Z\",\"status\":\"fa");
        let r: Jsonl<GateRun> = jsonl(&partial);
        assert_eq!((r.items.len(), r.skipped_lines.clone()), (1, vec![2]));
        assert_eq!(gate_counts(&r.items).runs, 1);
        assert_eq!(last_gate(&r.items, None).unwrap().outcome, Passed);
        let done = format!("{partial}il\",\"exit\":1}}\n");
        let r: Jsonl<GateRun> = jsonl(&done);
        assert!(r.skipped_lines.is_empty());
        let c = gate_counts(&r.items);
        assert_eq!((c.runs, c.passed, c.failed), (2, 1, 1));
        assert_eq!(last_gate(&r.items, None).unwrap().outcome, Failed);
    }

    fn run(ts: &str, level: &str, cmd: &str) -> GateRun {
        GateRun {
            ts: (!ts.is_empty()).then(|| ts.to_owned()),
            level: (!level.is_empty()).then(|| level.to_owned()),
            cmd: Some(cmd.to_owned()),
            ..GateRun::default()
        }
    }

    fn cmds(runs: &[GateRun]) -> Vec<&str> {
        runs.iter().map(|r| r.cmd.as_deref().unwrap()).collect()
    }

    #[test]
    fn r2_orders_by_valid_date_then_file_position() {
        let file = vec![
            run("2026-01-02T00:00:00Z", "fase", "a"),
            run("not a date", "fase", "b"), // stays after a
            run("2026-01-01T23:00:00-03:00", "final", "c"), // 02T02:00Z, newer than a
            run("2026-01-02T02:00:00Z", "fase", "d"), // ties with c, later in file wins
            run("2026-02-30T00:00:00Z", "fase", "e"), // invalid day: stays after d
            run("2025-12-31T00:00:00Z", "fase", "f"), // older than everything
        ];
        let mut sorted = file.clone();
        newest_first(&mut sorted);
        assert_eq!(cmds(&sorted), ["e", "d", "c", "b", "a", "f"]);
        assert_eq!(last_gate(&file, None).unwrap().cmd.as_deref(), Some("e"));
        assert_eq!(
            last_gate(&file, Some("FINAL")).unwrap().cmd.as_deref(),
            Some("c")
        );
        assert!(last_gate(&file, Some("e2e")).is_none());
    }

    #[test]
    fn last_gate_of_every_level() {
        let file = vec![
            run("2026-01-02T00:00:00Z", "fase", "a"),
            run("2026-01-01T00:00:00Z", " FASE ", "b"), // older: a stays the last fase
            run("", "", "c"),
            run("2026-01-03T00:00:00Z", "final", "d"),
            run("", "", "e"), // undated, after d: the last run without level
        ];
        let got: Vec<(Option<String>, &str)> = last_per_level(&file)
            .into_iter()
            .map(|(l, i)| (l, file[i].cmd.as_deref().unwrap()))
            .collect();
        assert_eq!(
            got,
            [
                (Some("fase".to_owned()), "a"),
                (None, "e"),
                (Some("final".to_owned()), "d")
            ]
        );
        assert!(last_per_level(&[]).is_empty());
    }

    #[test]
    fn r2_without_any_date_is_file_order() {
        let file = vec![run("", "", "a"), run("", "", "b"), run("x", "", "c")];
        let mut sorted = file.clone();
        newest_first(&mut sorted);
        assert_eq!(cmds(&sorted), ["c", "b", "a"]);
    }

    #[test]
    fn parses_dates() {
        let z = parse_ts("2026-01-02T03:04:05Z").unwrap();
        assert_eq!(parse_ts("2026-01-02T03:04:05").unwrap(), z);
        assert_eq!(parse_ts("2026-01-02 00:04:05-03:00").unwrap(), z);
        assert_eq!(parse_ts("2026-01-02T05:04:05+0200").unwrap(), z);
        assert_eq!(parse_ts("2026-01-02T03:04:05.5Z").unwrap(), z + 500_000_000);
        assert_eq!(parse_ts("1970-01-01").unwrap(), 0);
        assert!(parse_ts("2024-02-29").is_some());
        for bad in [
            "",
            "2026",
            "2026-13-01",
            "2023-02-29",
            "2026-01-02T24:00",
            "2026-01-02T03:04:05ZZ",
            "2026-01-02T03:04:05.Z",
            "2026-01-02X03:04",
            "２０２６-01-02",
        ] {
            assert_eq!(parse_ts(bad), None, "{bad}");
        }
    }
}
