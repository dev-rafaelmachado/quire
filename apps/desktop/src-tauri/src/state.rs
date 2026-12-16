//! Shared state of the shell: configuration and the index cache.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use quire_core::{Config, ConfigError, Index};

use crate::commands::{CmdError, err};
use crate::start_error::{StartError, StartFailure};

/// Why `config.toml` was not read, and where in it (1-based line and column) when that is known.
#[derive(Debug, Clone)]
pub struct ConfigFailure {
    pub error: CmdError,
    pub at: Option<(usize, usize)>,
}

impl From<ConfigError> for ConfigFailure {
    fn from(e: ConfigError) -> Self {
        Self {
            error: err(e.code(), &e),
            at: e.position(),
        }
    }
}

pub struct AppState {
    pub config: RwLock<Config>,
    pub config_path: Option<PathBuf>,
    /// Set when `config.toml` could not be read; the app runs with defaults and shows it, until
    /// `reload_config` reads the file (MSG-01).
    pub config_error: RwLock<Option<ConfigFailure>>,
    pub index_path: PathBuf,
    /// Connection used by queries; reconciliation opens its own (WAL allows both).
    pub index: Mutex<Index>,
    /// Scan queue and file watcher (T21).
    pub live: crate::live::Live,
    /// Command-line navigation waiting for the index (T22).
    pub cli: crate::cli_delivery::CliState,
    /// Lint counts per copy (LNT-04, LNT-05).
    pub lint: crate::lint_view::LintCache,
    /// Triage of the workspace and the last queue (A2a, A2b).
    pub triage: crate::triage_view::TriageState,
    /// History calls that can be cancelled (HIS-06).
    pub history: crate::history_view::HistoryCalls,
    /// Navigation and "seen" kept between sessions, next to the index (A3a).
    pub user_state: crate::user_state::UserState,
    /// Choices for links out of the worktree, for this session only (C4b).
    pub external: crate::external::Grants,
}

impl AppState {
    /// Loads config and opens the cache. `QUIRE_CONFIG` and `QUIRE_INDEX` override the default
    /// locations (A2), which is how the fixtures and tests run.
    #[cfg_attr(test, allow(dead_code))]
    pub fn load() -> Result<Self, StartFailure> {
        Self::from_env(
            std::env::var_os("QUIRE_CONFIG"),
            std::env::var_os("QUIRE_INDEX"),
        )
    }

    /// `load` with the variables given (TD-21): a relative `QUIRE_CONFIG` leaves the config
    /// unreadable and not editable, so nothing is ever written next to the working directory
    /// (which varies: `tauri dev` runs in `src-tauri`); a relative `QUIRE_INDEX`, or one inside
    /// a `.specs` folder the watcher follows, stops the start before any file is created.
    pub fn from_env(
        config_var: Option<std::ffi::OsString>,
        index_var: Option<std::ffi::OsString>,
    ) -> Result<Self, StartFailure> {
        let (config_path, refused) = match config_var.map(PathBuf::from) {
            Some(p) if !p.is_absolute() => (
                None,
                Some(ConfigFailure {
                    error: err(
                        "config_env_relative",
                        format!("QUIRE_CONFIG must be an absolute path, got {}", p.display()),
                    ),
                    at: None,
                }),
            ),
            Some(p) => (Some(p), None),
            None => (Config::default_path(), None),
        };
        let (config, config_error) = match (refused, config_path.as_deref().map(Config::load)) {
            (Some(e), _) => (Config::default(), Some(e)),
            (None, Some(Ok(c))) => (c, None),
            (None, Some(Err(e))) => (Config::default(), Some(e.into())),
            (None, None) => (Config::default(), None),
        };
        let language = config.language.clone();
        let theme = config.theme.map(|t| t.as_str().to_owned());
        match index_var.map(PathBuf::from) {
            Some(p) => check_index_path(p),
            None => Index::default_path().ok_or(StartError::NoDataDir),
        }
        .and_then(|index_path| Self::new(config, config_path, config_error, index_path))
        .map_err(|error| StartFailure {
            error: Box::new(error),
            language,
            theme,
        })
    }

    pub fn new(
        config: Config,
        config_path: Option<PathBuf>,
        config_error: Option<ConfigFailure>,
        index_path: PathBuf,
    ) -> Result<Self, StartError> {
        let index = Index::open(&index_path).map_err(|e| StartError::IndexOpen {
            path: index_path.clone(),
            message: e.to_string(),
        })?;
        let user_state =
            crate::user_state::UserState::open(&quire_core::userstate::dir_for(&index_path));
        Ok(Self {
            config: RwLock::new(config),
            config_path,
            config_error: RwLock::new(config_error),
            index_path,
            index: Mutex::new(index),
            live: crate::live::Live::default(),
            cli: crate::cli_delivery::CliState::default(),
            lint: crate::lint_view::LintCache::default(),
            triage: crate::triage_view::TriageState::default(),
            history: crate::history_view::HistoryCalls::default(),
            user_state,
            external: crate::external::Grants::default(),
        })
    }

    pub fn config_failure(&self) -> Option<ConfigFailure> {
        self.config_error
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

/// Refuses an index path that is relative or inside a `.specs` folder (TD-21): writing the
/// cache there would make the watcher report the app's own writes.
///
/// The local state goes next to the index and keeps the text of seen versions, so the index,
/// its `user-state` folder and whatever that folder already holds are also checked where they
/// really lead (links followed): none may be inside a git worktree, where a commit could take
/// them along (USR-01). On Windows they must also be inside the user's profile, like the
/// default location; the `user-state` folder and its files then get an access list for the
/// user alone, wherever they are (USR-04, `userstate::ensure_dir`). Nothing is created before
/// these checks.
pub fn check_index_path(path: PathBuf) -> Result<PathBuf, StartError> {
    if !path.is_absolute() {
        return Err(StartError::IndexRelative { path });
    }
    if path.components().any(|c| c.as_os_str() == ".specs") {
        return Err(StartError::IndexInSpecs { path, real: None });
    }
    let state_dir = quire_core::userstate::dir_for(&path);
    let mut targets = vec![path.clone(), state_dir.clone()];
    if let Ok(entries) = std::fs::read_dir(&state_dir) {
        targets.extend(entries.flatten().map(|e| e.path()));
    }
    for target in targets {
        let real = match resolve(&target) {
            Ok(real) => real,
            Err(e) => {
                return Err(StartError::IndexUnresolved {
                    path: target,
                    message: e.to_string(),
                });
            }
        };
        if real.components().any(|c| c.as_os_str() == ".specs") {
            return Err(StartError::IndexInSpecs {
                path,
                real: Some(real),
            });
        }
        if let Some(repository) = git_worktree_of(&real).map(Path::to_path_buf) {
            return Err(StartError::IndexInRepository {
                path,
                real,
                repository,
            });
        }
        #[cfg(windows)]
        if !inside_profile(&real) {
            return Err(StartError::IndexOutsideProfile { path, real });
        }
    }
    Ok(path)
}

/// Where `path` really leads: the deepest part that exists, with every link followed, plus the
/// names still to be created. A link that leads nowhere, or a `..` after a missing folder, is an
/// error, since the place where files would land cannot be told.
fn resolve(path: &Path) -> std::io::Result<PathBuf> {
    let mut missing = Vec::new();
    let mut current = path;
    loop {
        match std::fs::canonicalize(current) {
            Ok(mut real) => {
                real.extend(missing.iter().rev());
                return Ok(real);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if std::fs::symlink_metadata(current).is_ok() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "a link that leads nowhere",
                    ));
                }
                let (Some(name), Some(parent)) = (current.file_name(), current.parent()) else {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "`..` after a folder that does not exist",
                    ));
                };
                missing.push(name);
                current = parent;
            }
            Err(e) => return Err(e),
        }
    }
}

/// The nearest folder above or at `real` with a `.git` folder or file (a repository or a linked
/// worktree).
fn git_worktree_of(real: &Path) -> Option<&Path> {
    real.ancestors()
        .find(|a| std::fs::symlink_metadata(a.join(".git")).is_ok())
}

/// Whether `real` is inside the user's profile folder (resolved too), as the default location
/// is. The local state does not rely on it: its folder and files get their own access list.
#[cfg(windows)]
fn inside_profile(real: &Path) -> bool {
    dirs::home_dir()
        .and_then(|home| std::fs::canonicalize(home).ok())
        .is_some_and(|home| real.starts_with(home))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::AppState;
    use crate::start_error::StartFailure;

    /// Starts the shell on a config in `tmp` and the custom index `index`.
    fn start(tmp: &Path, index: &Path) -> Result<AppState, StartFailure> {
        let cfg = tmp.join("quire.toml");
        fs::write(&cfg, "scan_paths = []\n").unwrap();
        AppState::from_env(
            Some(cfg.into_os_string()),
            Some(index.as_os_str().to_owned()),
        )
    }

    /// The code the window translates and the English text of the terminal.
    fn assert_refused(failure: &StartFailure, code: &str, text: &str) {
        assert_eq!(failure.error.code(), code);
        let said = failure.error.to_string();
        assert!(said.contains(text), "{said}");
    }

    /// A folder with a `.git` folder, as `git init` leaves it.
    fn repo(at: &Path) -> std::path::PathBuf {
        fs::create_dir_all(at.join(".git")).unwrap();
        at.to_path_buf()
    }

    #[test]
    fn a_custom_index_inside_a_git_worktree_is_refused_and_nothing_is_created() {
        // USR-01: a `.git` folder (a repository) and a `.git` file (a linked worktree).
        let tmp = tempfile::tempdir().unwrap();
        let checkout = repo(&tmp.path().join("checkout"));
        let linked = tmp.path().join("linked");
        fs::create_dir_all(&linked).unwrap();
        fs::write(
            linked.join(".git"),
            "gitdir: /elsewhere/.git/worktrees/linked\n",
        )
        .unwrap();
        for root in [&checkout, &linked] {
            let cache = root.join(".cache");
            let err = start(tmp.path(), &cache.join("index.sqlite"))
                .err()
                .unwrap();
            assert_refused(&err, "index_env_in_repository", "git repository");
            assert!(
                !cache.exists(),
                "nothing may be created in {}",
                root.display()
            );
        }
    }

    #[test]
    fn a_relative_index_or_one_inside_specs_is_explained_in_the_language_of_the_config() {
        // MSG-02: what the window needs, and nothing created in the refused place.
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("quire.toml");
        fs::write(&cfg, "language = \"en\"\ntheme = \"light\"\n").unwrap();
        let relative = Path::new("quire-msg-02").join("index.sqlite");
        let specs = tmp.path().join(".specs");
        for (index, code) in [
            (relative.clone(), "index_env_relative"),
            (specs.join("index.sqlite"), "index_env_in_specs"),
        ] {
            let view = AppState::from_env(
                Some(cfg.clone().into_os_string()),
                Some(index.clone().into_os_string()),
            )
            .err()
            .unwrap()
            .view();
            assert_eq!(view.error.code, code);
            assert_eq!(view.path, Some(index.display().to_string()));
            assert_eq!(view.place, None);
            assert_eq!(view.language.as_deref(), Some("en"));
            assert_eq!(view.theme.as_deref(), Some("light"));
        }
        assert!(!specs.exists() && !relative.parent().unwrap().exists());
    }

    #[test]
    fn an_index_that_cannot_be_opened_is_explained_too() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("notes.txt");
        fs::write(&file, "kept").unwrap();
        let index = file.join("index.sqlite");
        let view = AppState::new(Default::default(), None, None, index)
            .err()
            .map(|error| {
                StartFailure {
                    error: Box::new(error),
                    language: None,
                    theme: None,
                }
                .view()
            })
            .unwrap();
        assert_eq!(view.error.code, "index_open");
        assert_eq!(fs::read_to_string(&file).unwrap(), "kept");
    }

    #[test]
    fn a_custom_index_outside_repositories_works() {
        let tmp = tempfile::tempdir().unwrap();
        let index = tmp.path().join("cache").join("index.sqlite");
        let state = start(tmp.path(), &index).unwrap();
        assert_eq!(state.index_path, index);
        assert!(index.exists());
        assert!(tmp.path().join("cache").join("user-state").is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_into_a_repository_is_followed_and_refused() {
        // USR-01 on the resolved paths: the index's folder, the state folder or a file of the
        // state leading into a worktree, and a link that leads nowhere.
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let checkout = repo(&tmp.path().join("checkout"));

        let via_folder = tmp.path().join("via-folder");
        symlink(&checkout, &via_folder).unwrap();
        let err = start(tmp.path(), &via_folder.join("cache").join("index.sqlite"))
            .err()
            .unwrap();
        assert_refused(&err, "index_env_in_repository", "git repository");
        assert!(!checkout.join("cache").exists());

        let via_state = tmp.path().join("via-state");
        fs::create_dir_all(&via_state).unwrap();
        fs::create_dir_all(checkout.join("state")).unwrap();
        symlink(checkout.join("state"), via_state.join("user-state")).unwrap();
        let err = start(tmp.path(), &via_state.join("index.sqlite"))
            .err()
            .unwrap();
        assert_refused(&err, "index_env_in_repository", "git repository");
        assert!(!via_state.join("index.sqlite").exists());
        assert_eq!(fs::read_dir(checkout.join("state")).unwrap().count(), 0);

        let via_file = tmp.path().join("via-file");
        fs::create_dir_all(via_file.join("user-state")).unwrap();
        fs::write(checkout.join("seen.sqlite"), "").unwrap();
        symlink(
            checkout.join("seen.sqlite"),
            via_file.join("user-state").join("seen.sqlite"),
        )
        .unwrap();
        let err = start(tmp.path(), &via_file.join("index.sqlite"))
            .err()
            .unwrap();
        assert_refused(&err, "index_env_in_repository", "git repository");
        assert!(!via_file.join("index.sqlite").exists());

        let dangling = tmp.path().join("dangling");
        fs::create_dir_all(&dangling).unwrap();
        symlink(checkout.join("gone.sqlite"), dangling.join("index.sqlite")).unwrap();
        let err = start(tmp.path(), &dangling.join("index.sqlite"))
            .err()
            .unwrap();
        assert_refused(&err, "index_env_unresolved", "cannot be resolved");
        assert!(!checkout.join("gone.sqlite").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_custom_location_is_as_private_as_the_default_one() {
        // USR-04: `0700` folder and `0600` files at a custom index, even in a folder left open.
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        let dir = cache.join("user-state");
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&cache, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();
        let state = start(tmp.path(), &cache.join("index.sqlite")).unwrap();
        state
            .user_state
            .change_navigation(|nav| {
                nav.zoom = 150;
                true
            })
            .unwrap();
        assert_eq!(mode(&dir), 0o700);
        let files: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        assert!(
            files.iter().any(|f| f.ends_with("seen.sqlite")),
            "{files:?}"
        );
        assert!(
            files.iter().any(|f| f.ends_with("navigation.json")),
            "{files:?}"
        );
        for file in &files {
            assert_eq!(mode(file), 0o600, "{}", file.display());
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_custom_location_is_as_private_as_the_default_one_on_windows() {
        // USR-04: a folder of the profile readable by other users, with a state folder and a
        // file of it already there and open to them too. After the start, the folder and every
        // file (old, new and SQLite's) let in only the user running the app.
        use quire_core::userstate::acl::access_of;
        let grant = |p: &Path, rights: &str| {
            // SIDs (Everyone, Users), so the test does not depend on the system's language.
            let out = std::process::Command::new("icacls")
                .arg(p)
                .args(["/grant", &format!("*S-1-1-0{rights}")])
                .args(["/grant", &format!("*S-1-5-32-545{rights}")])
                .output()
                .unwrap();
            assert!(out.status.success(), "icacls failed: {out:?}");
            assert!(!access_of(p).unwrap().owner_only, "{}", p.display());
        };
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        let dir = cache.join("user-state");
        fs::create_dir_all(&dir).unwrap();
        grant(&cache, ":(OI)(CI)R");
        fs::write(dir.join("notes.txt"), "left by hand").unwrap();
        grant(&dir.join("notes.txt"), ":R");
        let state = start(tmp.path(), &cache.join("index.sqlite")).unwrap();
        state
            .user_state
            .change_navigation(|nav| {
                nav.zoom = 150;
                true
            })
            .unwrap();
        let dir_access = access_of(&dir).unwrap();
        assert!(
            dir_access.protected && dir_access.owner_only && dir_access.entries == 1,
            "{dir_access:?}"
        );
        let files: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        for name in ["seen.sqlite", "navigation.json", "notes.txt"] {
            assert!(files.iter().any(|f| f.ends_with(name)), "{files:?}");
        }
        for file in &files {
            let access = access_of(file).unwrap();
            assert!(
                access.protected && access.owner_only && access.entries == 1,
                "{}: {access:?}",
                file.display()
            );
        }
    }

    /// Users (`S-1-5-32-545`), the group of every ordinary account, as an `icacls` SID.
    #[cfg(windows)]
    const USERS: &str = "*S-1-5-32-545";

    #[cfg(windows)]
    fn icacls(path: &Path, args: &[&str]) -> std::process::Output {
        std::process::Command::new("icacls")
            .arg(path)
            .args(args)
            .output()
            .unwrap()
    }

    #[cfg(windows)]
    fn assert_shared(state: &AppState) {
        let warning = state.user_state.warning().unwrap();
        assert_eq!(warning.code, "user_state_denied");
        assert!(
            warning.message.ends_with(": shared with other users"),
            "{}",
            warning.message
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_custom_location_others_may_change_is_refused_with_a_warning() {
        // A3a: Users may modify the folder of the index, so they could rename or replace
        // `user-state`. The app starts, the state stays off with a warning for the status bar,
        // and nothing of it is written.
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        fs::create_dir_all(&cache).unwrap();
        let out = icacls(&cache, &["/grant", &format!("{USERS}:(OI)(CI)M")]);
        assert!(out.status.success(), "icacls /grant: {out:?}");
        let state = start(tmp.path(), &cache.join("index.sqlite")).unwrap();
        assert_shared(&state);
        assert!(!cache.join("user-state").exists());
    }

    #[cfg(windows)]
    #[test]
    fn an_existing_database_owned_by_another_account_is_left_with_a_warning() {
        // The database made by an earlier start, now owned by Users: refused at the next
        // start, before it is opened; its bytes stay as they were.
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        fs::create_dir_all(&cache).unwrap();
        let index = cache.join("index.sqlite");
        drop(start(tmp.path(), &index).unwrap());
        let db = cache.join("user-state").join("seen.sqlite");
        assert!(db.exists());
        let out = icacls(&db, &["/setowner", USERS]);
        if !out.status.success() {
            // Naming Users as owner needs the restore privilege of an elevated token (the CI).
            let groups = std::process::Command::new("whoami")
                .arg("/groups")
                .output()
                .unwrap();
            let elevated = String::from_utf8_lossy(&groups.stdout).contains("S-1-16-12288");
            assert!(!elevated, "icacls /setowner: {out:?}");
            // The CI never skips it: a pass there means the case ran.
            assert!(
                std::env::var_os("CI").is_none(),
                "the CI must run this case: {out:?}"
            );
            eprintln!("skipped: icacls /setowner needs an elevated token");
            return;
        }
        let before = fs::read(&db).unwrap();
        let state = start(tmp.path(), &index).unwrap();
        assert_shared(&state);
        assert_eq!(fs::read(&db).unwrap(), before);
    }

    /// A junction needs no privilege on Windows, unlike a symbolic link (SCP-06).
    #[cfg(windows)]
    fn junction(target: &Path, at: &Path) {
        // `cmd` reads a `/` in a path as a switch ("Invalid switch - features").
        let win = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let out = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(win(at))
            .arg(win(target))
            .output()
            .unwrap();
        assert!(out.status.success(), "mklink /J failed: {out:?}");
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_into_a_repository_or_a_folder_out_of_the_profile_is_refused() {
        // USR-01 on the resolved path; a custom index must be in the user's profile, like the
        // default one.
        let tmp = tempfile::tempdir().unwrap();
        let checkout = repo(&tmp.path().join("checkout"));
        let via = tmp.path().join("via");
        junction(&checkout, &via);
        let err = start(tmp.path(), &via.join("cache").join("index.sqlite"))
            .err()
            .unwrap();
        assert_refused(&err, "index_env_in_repository", "git repository");
        assert!(!checkout.join("cache").exists());

        let drive = tmp.path().ancestors().last().unwrap();
        let away = drive.join(format!("quire-a3a-{}", std::process::id()));
        let err = start(tmp.path(), &away.join("index.sqlite")).err().unwrap();
        assert_refused(&err, "index_env_outside_profile", "user profile");
        assert!(!away.exists());
    }
}
