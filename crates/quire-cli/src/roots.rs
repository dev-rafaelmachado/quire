//! The folders `quire status` and `quire mcp` may read, fixed when the command starts
//! (CLJ-01, CLJ-07, MCP-03), and how a path under them is printed.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use quire_core::scope::Pin;

use crate::lint::{self, Asked, Env, Fail, display};
use crate::scrub::Scrub;

/// The paths of the command line, resolved.
#[derive(Debug, Clone)]
pub(crate) struct Roots {
    /// Each path inside its project, resolved at the start, in the order given. A link inside
    /// `.specs` stays as typed, so one that leads out of the project is refused, not followed
    /// to the other one (ESC-01).
    asked: Vec<PathBuf>,
    /// Those that can hold a spec, as they were found at the start.
    pub(crate) located: Vec<Asked>,
    /// Where each of them led at the start.
    real: Vec<Option<PathBuf>>,
    /// Which folders they and their bases were at the start. While these live, nothing under
    /// them is opened from another folder.
    pins: Vec<Arc<Pin>>,
    /// What the printed paths are relative to: the path itself or, for one inside `.specs`,
    /// the folder that holds `.specs`.
    bases: Vec<PathBuf>,
}

impl Roots {
    /// Resolves `paths` (the working directory when empty). One that cannot be read fails with
    /// the exit code 3; the message names it as typed, through `scrub`.
    pub(crate) fn open(paths: &[PathBuf], env: &Env) -> Result<Self, Fail> {
        let typed: Vec<PathBuf> = if paths.is_empty() {
            vec![PathBuf::from(".")]
        } else {
            paths.to_vec()
        };
        let (mut asked, mut bases) = (Vec::new(), Vec::new());
        let (mut located, mut pins) = (Vec::new(), Vec::new());
        for (i, p) in typed.iter().enumerate() {
            match open_one(&env.cwd.join(p)) {
                Ok(one) => {
                    asked.push(one.at);
                    bases.push(one.base);
                    located.extend(one.located);
                    pins.extend(one.pins);
                }
                Err(e) => {
                    return Err((
                        3,
                        format!("cannot read path {} ({}): {e}", i + 1, p.display()),
                    ));
                }
            }
        }
        // Several paths of one repository are one root.
        if bases.iter().all(|b| b == &bases[0]) {
            bases.truncate(1);
        }
        let real = asked.iter().map(|a| a.canonicalize().ok()).collect();
        Ok(Self {
            asked,
            located,
            real,
            pins,
            bases,
        })
    }

    /// The name of the base `i`: nothing when there is only one.
    fn mark(&self, i: usize) -> Option<String> {
        (self.bases.len() > 1).then(|| format!("r{}", i + 1))
    }

    /// `p` relative to its root, with `/`; with several roots, after `r1/`, `r2/`… (the
    /// position on the command line). A path under no root, which nothing here should print,
    /// gives `<path>`.
    pub(crate) fn show(&self, p: &Path) -> String {
        let Some(i) = self.bases.iter().position(|b| p.starts_with(b)) else {
            return "<path>".to_owned();
        };
        let rel = display(p, &self.bases[i]);
        match self.mark(i) {
            None => rel,
            Some(mark) if rel == "." => mark,
            Some(mark) => format!("{mark}/{rel}"),
        }
    }

    /// Whether `p`, already resolved, is under one of the roots.
    pub(crate) fn hold(&self, p: &Path) -> bool {
        self.bases.iter().any(|b| p.starts_with(b))
    }

    /// Whether everything at or below `p` was asked.
    pub(crate) fn cover(&self, p: &Path) -> bool {
        self.asked.iter().any(|a| p.starts_with(a))
    }

    /// Starts a new reading: a change seen in the last one, and undone since, does not count.
    pub(crate) fn renew(&self) {
        self.pins.iter().for_each(|p| p.renew());
    }

    /// Whether every root still resolves to the place it did at the start, is the same folder,
    /// and was so for every read since [`Roots::renew`]: one replaced by a link or by another
    /// folder is refused instead of followed (MCP-03).
    pub(crate) fn unchanged(&self) -> bool {
        self.pins.iter().all(|p| p.kept())
            && self
                .asked
                .iter()
                .zip(&self.real)
                .all(|(a, real)| &a.canonicalize().ok() == real)
    }

    /// The filter of the answers and diagnostics about these roots.
    pub(crate) fn scrub(&self, config: Option<&Path>, env: &Env) -> Scrub {
        let mut places: Vec<(PathBuf, String)> = self
            .bases
            .iter()
            .enumerate()
            .map(|(i, b)| (b.clone(), self.mark(i).unwrap_or_else(|| ".".to_owned())))
            .collect();
        places.extend(config_place(config, env));
        Scrub::new(&places)
    }
}

/// One path of the command line, resolved.
struct One {
    /// The path inside its project.
    at: PathBuf,
    /// What its printed paths are relative to.
    base: PathBuf,
    located: Option<Asked>,
    pins: Vec<Arc<Pin>>,
}

fn open_one(path: &Path) -> std::io::Result<One> {
    let Some(asked) = lint::locate(path)? else {
        // A file outside `.specs` holds no spec.
        let real = path.canonicalize()?;
        return Ok(One {
            at: real.clone(),
            base: real,
            located: None,
            pins: Vec::new(),
        });
    };
    let mut pins = vec![Pin::new(&asked.root)?];
    if asked.refused.is_none() && asked.at.is_dir() {
        std::fs::read_dir(&asked.at)?;
        if asked.at != asked.root {
            pins.push(Pin::new(&asked.at)?);
        }
    }
    Ok(One {
        at: asked.at.clone(),
        base: asked.root.clone(),
        located: Some(asked),
        pins,
    })
}

/// The filter for what goes wrong before there are roots.
pub(crate) fn early_scrub(config: Option<&Path>, env: &Env) -> Scrub {
    Scrub::new(&config_place(config, env).into_iter().collect::<Vec<_>>())
}

fn config_place(config: Option<&Path>, env: &Env) -> Option<(PathBuf, String)> {
    lint::config_path(config, env).map(|p| (p, "<config>".to_owned()))
}
