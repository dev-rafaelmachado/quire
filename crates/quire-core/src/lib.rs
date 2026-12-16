//! Core library for Quire: scanning, parsing and indexing spec folders.
//!
//! This crate must not depend on Tauri, so it can be tested on its own.
//!
//! No `unsafe`, on every system: the Win32 calls that make the local state private on Windows
//! live in `crates/quire-win-acl` (TD-07 of the v0.4 design), reached through `userstate::acl`.

#![forbid(unsafe_code)]

pub mod config;
pub mod context;
pub mod criteria;
pub mod error;
pub mod evidence;
pub mod fingerprint;
pub mod fs_kind;
pub mod gate;
pub mod git;
mod gitcmd;
pub mod history;
pub mod index;
pub mod inspect;
pub mod lint;
pub mod model;
pub mod parse;
pub mod preset;
pub mod redact;
pub mod reference_index;
pub mod refs;
pub mod reqdiff;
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
pub use error::{ConfigError, GitError, IndexError, InvalidReason, ScanError, WatchError};
pub use index::Index;
