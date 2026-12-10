//! Tolerant JSONL for the read-only `gates.jsonl` and `lessons.jsonl` (LOG-01..04).
//!
//! Every non-blank line that is not a JSON object of the expected shape is skipped and counted,
//! including a truncated last line written by an agent mid-append. Unknown fields are ignored,
//! and known fields accept close types (a number as a string, a single `tail` string, …).

use serde::de::{DeserializeOwned, Deserializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::gate::GateOutcome;

#[derive(Debug, Clone, PartialEq)]
pub struct Jsonl<T> {
    pub items: Vec<T>,
    /// Non-blank lines that could not be read (LOG-04).
    pub skipped: usize,
    /// 1-based line numbers of the skipped lines.
    pub skipped_lines: Vec<usize>,
}

/// Parses one object per line.
pub fn jsonl<T: DeserializeOwned>(text: &str) -> Jsonl<T> {
    let mut out = Jsonl {
        items: Vec::new(),
        skipped: 0,
        skipped_lines: Vec::new(),
    };
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed = serde_json::from_str::<Value>(line)
            .ok()
            .filter(Value::is_object)
            .and_then(|v| serde_json::from_value::<T>(v).ok());
        match parsed {
            Some(item) => out.items.push(item),
            None => {
                out.skipped += 1;
                out.skipped_lines.push(i + 1);
            }
        }
    }
    out
}

/// One line of `gates.jsonl`. The outcome is computed once, when the line is read, by the single
/// rule of [`crate::gate::outcome`] (GAT-01); no consumer decides pass or fail on its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GateRun {
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub ts: Option<String>,
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub repo: Option<String>,
    /// `fase`, `final` or `e2e`.
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub level: Option<String>,
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub cmd: Option<String>,
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub cwd: Option<String>,
    /// Commit tested; links the run to tasks through the short hash.
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub head: Option<String>,
    #[cfg_attr(feature = "specta", specta(type = Option<i32>))]
    pub exit: Option<i64>,
    /// `pass` or `fail`.
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub status: Option<String>,
    #[cfg_attr(feature = "specta", specta(type = Option<f64>))]
    pub duration_s: Option<f64>,
    /// Last output lines, usually only on failures (LOG-02).
    #[cfg_attr(feature = "specta", specta(type = Vec<String>))]
    pub tail: Vec<String>,
    /// Passed, failed or unknown, from `status` and `exit` (C2).
    pub outcome: GateOutcome,
}

impl<'de> Deserialize<'de> for GateRun {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let r = RawGateRun::deserialize(d)?;
        let mut run = GateRun {
            ts: r.ts,
            repo: r.repo,
            level: r.level,
            cmd: r.cmd,
            cwd: r.cwd,
            head: r.head,
            exit: r.exit,
            status: r.status,
            duration_s: r.duration_s,
            tail: r.tail,
            outcome: GateOutcome::Unknown,
        };
        run.outcome = crate::gate::outcome(run.status.as_deref(), run.exit);
        Ok(run)
    }
}

/// The fields as written; [`GateRun`] adds the outcome.
#[derive(Default, Deserialize)]
#[serde(default)]
struct RawGateRun {
    #[serde(deserialize_with = "lenient_string")]
    pub ts: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub repo: Option<String>,
    /// `fase`, `final` or `e2e`.
    #[serde(deserialize_with = "lenient_string")]
    pub level: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub cmd: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub cwd: Option<String>,
    /// Commit tested; links the run to tasks through the short hash.
    #[serde(deserialize_with = "lenient_string")]
    pub head: Option<String>,
    #[serde(deserialize_with = "lenient_i64")]
    pub exit: Option<i64>,
    /// `pass` or `fail`.
    #[serde(deserialize_with = "lenient_string")]
    pub status: Option<String>,
    #[serde(deserialize_with = "lenient_f64")]
    pub duration_s: Option<f64>,
    /// Last output lines, usually only on failures (LOG-02).
    #[serde(deserialize_with = "lenient_lines")]
    pub tail: Vec<String>,
}

/// One line of `lessons.jsonl` (LOG-03).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Lesson {
    #[serde(deserialize_with = "lenient_string")]
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub ts: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub feature: Option<String>,
    /// `ac_gap`, `gate_fail`, `spec_precision_gap`, …
    #[serde(deserialize_with = "lenient_string")]
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub signal: Option<String>,
    /// `file:line`, a code path or a requirement id.
    #[serde(deserialize_with = "lenient_string")]
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub source: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub text: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub scope: Option<String>,
}

fn lenient_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::String(s) => Some(s),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    })
}

fn lenient_i64<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    })
}

fn lenient_f64<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    })
}

fn lenient_lines<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Array(items) => items
            .into_iter()
            .map(|v| match v {
                Value::String(s) => s,
                other => other.to_string(),
            })
            .collect(),
        Value::String(s) => s.lines().map(str::to_owned).collect(),
        _ => Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_and_truncated_lines_are_skipped_and_counted() {
        let text = "{\"status\":\"pass\",\"exit\":0}\nnot json\n\n[1,2]\n{\"status\":\"fail\",\"exit\":1,\"tail\":[\"x\"]}\n{\"status\":\"pa";
        let r: Jsonl<GateRun> = jsonl(text);
        assert_eq!(r.items.len(), 2);
        assert_eq!(r.skipped, 3);
        assert_eq!(r.skipped_lines, [2, 4, 6]);
        let outcomes: Vec<GateOutcome> = r.items.iter().map(|g| g.outcome).collect();
        assert_eq!(outcomes, [GateOutcome::Passed, GateOutcome::Failed]);
    }

    #[test]
    fn unknown_fields_and_close_types_are_accepted() {
        let r: Jsonl<GateRun> = jsonl(
            r#"{"ts":"t","exit":"2","duration_s":"1.5","tail":"a\nb","level":7,"extra":{"x":1}}"#,
        );
        assert_eq!(r.skipped, 0);
        let g = &r.items[0];
        assert_eq!(
            (g.exit, g.duration_s, g.level.as_deref()),
            (Some(2), Some(1.5), Some("7"))
        );
        assert_eq!(g.tail, ["a", "b"]);
        assert_eq!(g.outcome, GateOutcome::Failed, "no status, non-zero exit");
        let l: Jsonl<Lesson> = jsonl(r#"{"signal":"ac_gap","text":"t","source":null,"new":true}"#);
        assert_eq!(l.items[0].signal.as_deref(), Some("ac_gap"));
        assert_eq!(l.items[0].source, None);
    }

    #[test]
    fn empty_input() {
        let r: Jsonl<Lesson> = jsonl("\n\n");
        assert!(r.items.is_empty());
        assert_eq!(r.skipped, 0);
    }
}
