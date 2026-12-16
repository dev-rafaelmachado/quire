//! Why the app could not start, said in a window in the app's language (MSG-02).
//!
//! The reason always goes to the terminal too. The window is the app's own webview with an error
//! screen instead of the app: no state, index, watcher or command of the app exists behind it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Serialize;
use specta::Type;

use crate::commands::{CmdError, err};

/// What stopped the start. The text is the English one of the terminal; the window translates
/// `code()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    IndexRelative {
        path: PathBuf,
    },
    /// `real` is where `path` leads, when only the resolved path is inside `.specs`.
    IndexInSpecs {
        path: PathBuf,
        real: Option<PathBuf>,
    },
    IndexUnresolved {
        path: PathBuf,
        message: String,
    },
    IndexInRepository {
        path: PathBuf,
        real: PathBuf,
        repository: PathBuf,
    },
    /// Windows only: the profile's permissions keep the local state private.
    #[cfg_attr(not(windows), allow(dead_code))]
    IndexOutsideProfile {
        path: PathBuf,
        real: PathBuf,
    },
    NoDataDir,
    IndexOpen {
        path: PathBuf,
        message: String,
    },
}

impl StartError {
    /// Stable code, translated under `errors.<code>`.
    pub fn code(&self) -> &'static str {
        match self {
            Self::IndexRelative { .. } => "index_env_relative",
            Self::IndexInSpecs { .. } => "index_env_in_specs",
            Self::IndexUnresolved { .. } => "index_env_unresolved",
            Self::IndexInRepository { .. } => "index_env_in_repository",
            Self::IndexOutsideProfile { .. } => "index_env_outside_profile",
            Self::NoDataDir => "no_data_dir",
            Self::IndexOpen { .. } => "index_open",
        }
    }

    /// The path in question, and the place it leads to or is in when that is what is wrong.
    fn paths(&self) -> (Option<&Path>, Option<&Path>) {
        match self {
            Self::IndexRelative { path }
            | Self::IndexUnresolved { path, .. }
            | Self::IndexOpen { path, .. } => (Some(path), None),
            Self::IndexInSpecs { path, real } => (Some(path), real.as_deref()),
            Self::IndexInRepository {
                path, repository, ..
            } => (Some(path), Some(repository)),
            Self::IndexOutsideProfile { path, real } => (Some(path), Some(real)),
            Self::NoDataDir => (None, None),
        }
    }
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IndexRelative { path } => write!(
                f,
                "QUIRE_INDEX must be an absolute path, got {}",
                path.display()
            ),
            Self::IndexInSpecs { path, real: None } => write!(
                f,
                "QUIRE_INDEX must not be inside a .specs folder: {}",
                path.display()
            ),
            Self::IndexInSpecs {
                path,
                real: Some(real),
            } => write!(
                f,
                "QUIRE_INDEX must not be inside a .specs folder: {} leads to {}",
                path.display(),
                real.display()
            ),
            Self::IndexUnresolved { path, message } => write!(
                f,
                "QUIRE_INDEX cannot be resolved: {}: {message}",
                path.display()
            ),
            Self::IndexInRepository {
                real, repository, ..
            } => write!(
                f,
                "QUIRE_INDEX must not be inside a git repository, where a commit could take the \
                 local state (copies of the specs you read) along: {} is inside {}",
                real.display(),
                repository.display()
            ),
            Self::IndexOutsideProfile { real, .. } => write!(
                f,
                "QUIRE_INDEX must be inside your user profile folder, whose permissions keep the \
                 local state private: {}",
                real.display()
            ),
            Self::NoDataDir => f.write_str("no data directory for the index cache"),
            // The message of the index already names the path.
            Self::IndexOpen { message, .. } => f.write_str(message),
        }
    }
}

/// A start that failed, with the language and the theme of the config, which is read before the
/// index is checked (both `None` when it has none or could not be read).
#[derive(Debug, Clone)]
pub struct StartFailure {
    /// Boxed: with three paths in one variant it is the large part of a `Result` that nearly
    /// always succeeds, and a path is larger on Windows.
    pub error: Box<StartError>,
    pub language: Option<String>,
    pub theme: Option<String>,
}

/// What the window shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StartErrorView {
    pub error: CmdError,
    /// The index path in question.
    pub path: Option<String>,
    /// Where that path leads, or the repository it is in, when that is what is wrong.
    pub place: Option<String>,
    /// As in `config.toml`; `null` follows the system.
    pub language: Option<String>,
    pub theme: Option<String>,
}

impl StartFailure {
    #[cfg_attr(test, allow(dead_code))]
    pub fn view(&self) -> StartErrorView {
        let (path, place) = self.error.paths();
        StartErrorView {
            error: err(self.error.code(), &self.error),
            path: path.map(shown),
            place: place.map(shown),
            language: self.language.clone(),
            theme: self.theme.clone(),
        }
    }
}

/// Whether the reason also opens a window. `quire open` is a command of the terminal and says it
/// only there, except on Windows, where the app has no terminal to write to.
#[cfg_attr(test, allow(dead_code))]
pub fn opens_window(args: &[OsString], has_display: bool) -> bool {
    has_display && (cfg!(windows) || args.get(1).is_none_or(|a| a != "open"))
}

/// Whether there is a display to open a window on; without one GTK would abort the process.
#[cfg(not(test))]
pub fn has_display() -> bool {
    !cfg!(target_os = "linux")
        || ["WAYLAND_DISPLAY", "DISPLAY"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

/// Shows `view` in a window and returns once it is closed. The window has the label of the app's
/// own, whose capability lets the page close it, and the page gets `view` before it loads.
#[cfg(not(test))]
pub fn show(view: &StartErrorView, context: tauri::Context) -> Result<(), String> {
    let json = serde_json::to_string(view).map_err(|e| e.to_string())?;
    let app = tauri::Builder::default()
        .build(context)
        .map_err(|e| e.to_string())?;
    tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .title("Quire")
        .inner_size(640.0, 440.0)
        .initialization_script(format!("window.__QUIRE_START_ERROR__ = {json};"))
        .build()
        .map_err(|e| e.to_string())?;
    app.run_return(|_, _| {});
    Ok(())
}

/// A path as the user would write it, without the `\\?\` that Windows adds when resolving.
fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => rest.to_owned(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn failure(error: StartError) -> StartFailure {
        StartFailure {
            error: Box::new(error),
            language: Some("en".into()),
            theme: Some("light".into()),
        }
    }

    #[test]
    fn every_failure_has_its_own_code_and_names_its_path() {
        let path = PathBuf::from("/home/dev/acme/index.sqlite");
        let real = PathBuf::from("/srv/acme/index.sqlite");
        let repository = PathBuf::from("/srv/acme");
        let message = "x".to_owned();
        let cases = [
            (
                StartError::IndexRelative { path: path.clone() },
                "index_env_relative",
                None,
            ),
            (
                StartError::IndexInSpecs {
                    path: path.clone(),
                    real: Some(real.clone()),
                },
                "index_env_in_specs",
                Some("/srv/acme/index.sqlite"),
            ),
            (
                StartError::IndexUnresolved {
                    path: path.clone(),
                    message: message.clone(),
                },
                "index_env_unresolved",
                None,
            ),
            (
                StartError::IndexInRepository {
                    path: path.clone(),
                    real: real.clone(),
                    repository,
                },
                "index_env_in_repository",
                Some("/srv/acme"),
            ),
            (
                StartError::IndexOutsideProfile {
                    path: path.clone(),
                    real,
                },
                "index_env_outside_profile",
                Some("/srv/acme/index.sqlite"),
            ),
            (StartError::IndexOpen { path, message }, "index_open", None),
        ];
        for (error, code, place) in cases {
            let view = failure(error).view();
            assert_eq!(view.error.code, code);
            assert_eq!(view.path.as_deref(), Some("/home/dev/acme/index.sqlite"));
            assert_eq!(view.place.as_deref(), place, "{code}");
            assert_eq!(view.language.as_deref(), Some("en"));
            assert_eq!(view.theme.as_deref(), Some("light"));
        }
        let view = failure(StartError::NoDataDir).view();
        assert_eq!((view.error.code.as_str(), view.path), ("no_data_dir", None));
    }

    #[test]
    fn a_resolved_windows_path_is_shown_as_the_user_writes_it() {
        let shown = |p: &str| shown(Path::new(p));
        assert_eq!(shown(r"\\?\C:\acme\index.sqlite"), r"C:\acme\index.sqlite");
        assert_eq!(
            shown(r"\\?\UNC\nas\acme\index.sqlite"),
            r"\\nas\acme\index.sqlite"
        );
        assert_eq!(shown("/srv/acme"), "/srv/acme");
    }

    #[test]
    fn the_window_opens_for_the_app_and_not_for_a_command_of_the_terminal() {
        let args = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        for call in [&["quire"][..], &["quire", "."], &["quire", "/srv/acme"]] {
            assert!(opens_window(&args(call), true), "{call:?}");
        }
        // Windows gives the app no terminal, so there only a window can say it.
        let open = args(&["quire", "open", "ACME-142"]);
        assert_eq!(opens_window(&open, true), cfg!(windows));
        // No display to open it on: the terminal is all there is.
        assert!(!opens_window(&args(&["quire"]), false));
    }
}
