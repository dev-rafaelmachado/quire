//! Core library for Quire: scanning, parsing and indexing spec folders.
//!
//! This crate must not depend on Tauri, so it can be tested on its own.
//!
//! No `unsafe` outside `userstate::acl`, which exists only on Windows (TD-07 of the v0.4
//! design); every other build of this crate forbids it, so no module can allow it back.

#![cfg_attr(not(windows), forbid(unsafe_code))]

pub mod config;
pub mod error;
pub mod evidence;
pub mod fingerprint;
pub mod fs_kind;
pub mod gate;
pub mod git;
pub mod history;
pub mod index;
pub mod lint;
pub mod model;
pub mod parse;
pub mod preset;
pub mod reference_index;
pub mod refs;
pub mod scan;
pub mod scope;
pub mod search;
pub mod state;
pub mod status;
pub mod tasks_edit;
pub mod template;
pub mod triage;
pub mod userstate;
pub mod watch;
pub mod write;

pub use config::Config;
pub use error::{ConfigError, GitError, IndexError, ScanError, WatchError};
pub use index::Index;
