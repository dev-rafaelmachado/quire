//! Severities from `config.toml` (LNT-03): preset → project → spec, each table optional. An
//! unknown rule or level is ignored with a warning; it never invalidates the file.

use std::collections::BTreeMap;

use serde::Serialize;

use super::{Rule, Severity};
use crate::config::Config;

/// A `config.toml` entry the lint ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LintWarning {
    /// Where, as written in TOML, e.g. `projects.acme_gateway.lint`.
    pub scope: String,
    pub key: String,
    /// `unknown_rule` or `unknown_level`; for the `state` tables, `unknown_state_key` or
    /// `invalid_phrase` (STA-15). For the old name of `sdd` (T33), which is read, not ignored:
    /// `legacy_preset_name` in a `preset` or `extends`, `legacy_preset_table` for a
    /// `[presets.<old name>]` table (scope `presets`, key `sdd`), `legacy_preset_table_ignored`
    /// when `[presets.sdd]` also exists. These carry no value: the old name is never repeated.
    pub code: String,
    /// The value, when it is text.
    pub value: Option<String>,
}

/// The level of every rule for one spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Levels(BTreeMap<Rule, Severity>);

impl Default for Levels {
    fn default() -> Self {
        Self(
            Rule::ALL
                .into_iter()
                .map(|r| (r, r.default_severity()))
                .collect(),
        )
    }
}

impl Levels {
    pub fn of(&self, rule: Rule) -> Severity {
        self.0
            .get(&rule)
            .copied()
            .unwrap_or_else(|| rule.default_severity())
    }

    /// Applies one TOML table of `rule = "level"`; `skip` lists keys that are not rules there.
    fn apply(
        &mut self,
        scope: &str,
        table: &BTreeMap<String, toml::Value>,
        skip: &[&str],
        warnings: &mut Vec<LintWarning>,
    ) {
        for (key, value) in table {
            if skip.contains(&key.as_str()) {
                continue;
            }
            let text = value.as_str().map(str::to_owned);
            let warn = |code: &str| LintWarning {
                scope: scope.to_owned(),
                key: key.clone(),
                code: code.to_owned(),
                value: text.clone(),
            };
            let Some(rule) = Rule::from_name(key) else {
                warnings.push(warn("unknown_rule"));
                continue;
            };
            match text.as_deref().and_then(Severity::parse) {
                Some(level) => {
                    self.0.insert(rule, level);
                }
                None => warnings.push(warn("unknown_level")),
            }
        }
    }

    /// The levels of spec folder `folder` of project `project`, read with preset `preset`, and
    /// the entries that were ignored.
    pub fn resolve(
        config: &Config,
        project: &str,
        preset: &str,
        folder: &str,
    ) -> (Self, Vec<LintWarning>) {
        let mut levels = Self::default();
        let mut warnings = Vec::new();
        let lint = &config.lint;
        if let Some(t) = lint.presets.get(preset) {
            levels.apply(&format!("presets.{preset}.lint"), t, &[], &mut warnings);
        }
        if let Some(t) = lint.projects.get(project) {
            levels.apply(
                &format!("projects.{project}.lint"),
                t,
                &["specs"],
                &mut warnings,
            );
            match t.get("specs") {
                None => {}
                Some(toml::Value::Table(specs)) => {
                    if let Some(toml::Value::Table(spec)) = specs.get(folder) {
                        let spec: BTreeMap<String, toml::Value> =
                            spec.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                        levels.apply(
                            &format!("projects.{project}.lint.specs.\"{folder}\""),
                            &spec,
                            &[],
                            &mut warnings,
                        );
                    }
                }
                Some(_) => warnings.push(LintWarning {
                    scope: format!("projects.{project}.lint"),
                    key: "specs".into(),
                    code: "unknown_level".into(),
                    value: None,
                }),
            }
        }
        warnings.extend(crate::state::warnings_for(config, project, preset));
        warnings.extend(
            config
                .legacy_preset_names
                .iter()
                .filter(|l| {
                    l.project.as_deref() == Some(project) || l.preset.as_deref() == Some(preset)
                })
                .map(legacy_warning),
        );
        (levels, warnings)
    }

    /// Every ignored entry of the whole configuration, for the Preferences (LNT-03).
    pub fn warnings(config: &Config) -> Vec<LintWarning> {
        let mut warnings = Vec::new();
        let mut scratch = Self::default();
        for (preset, t) in &config.lint.presets {
            scratch.apply(&format!("presets.{preset}.lint"), t, &[], &mut warnings);
        }
        for (project, t) in &config.lint.projects {
            scratch.apply(
                &format!("projects.{project}.lint"),
                t,
                &["specs"],
                &mut warnings,
            );
            if let Some(toml::Value::Table(specs)) = t.get("specs") {
                for (folder, spec) in specs {
                    if let toml::Value::Table(spec) = spec {
                        let spec: BTreeMap<String, toml::Value> =
                            spec.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                        scratch.apply(
                            &format!("projects.{project}.lint.specs.\"{folder}\""),
                            &spec,
                            &[],
                            &mut warnings,
                        );
                    }
                }
            }
        }
        warnings.extend(crate::state::all_warnings(config));
        warnings.extend(config.legacy_preset_names.iter().map(legacy_warning));
        warnings
    }
}

/// The old name of the `sdd` preset, said where it is written (T33), without repeating it: the
/// scope and key name the entry to update, and the code says what to do.
fn legacy_warning(l: &crate::config::LegacyPresetName) -> LintWarning {
    use crate::config::LegacyKind;
    LintWarning {
        scope: l.scope.clone(),
        key: l.key.clone(),
        code: match l.kind {
            LegacyKind::Reference => "legacy_preset_name",
            LegacyKind::Table => "legacy_preset_table",
            LegacyKind::IgnoredTable => "legacy_preset_table_ignored",
        }
        .into(),
        value: None,
    }
}
