//! The types every gitterrace crate shares: the values a user sets or reads (config enums, git
//! kinds) and, as they move here, the shapes of the JSON API. One definition each, so a value
//! is spelled, parsed and documented in one place. A type used inside one crate stays there.
//!
//! Dependencies stay light (serde and schemars), so any later binding of these types adds a
//! feature, not a rewrite.

pub mod api;
pub mod codec;
pub mod config;
pub mod git;
pub mod home;
pub mod markup;
pub mod repo_id;
pub mod spawn;
pub mod work;

#[cfg(test)]
mod registry_tests;

pub use codec::{ParseError, StringEnum};
pub use config::{ColorScheme, DateStyle, DiffPalette, LinkStyle, Period, SettingsFile};
pub use git::{
    AnchorBasis, AnchorStatus, ChangeKind, LineKind, RefKind, TreeEntryKind, WorktreeScope,
};
pub use markup::{esc, esc_text};
pub use repo_id::{LINK_SCHEME, REPO_ID_LEN, is_repo_id};

// The codec macro names serde through this path, so a crate using it needs no serde of its own.
#[doc(hidden)]
pub use schemars as __schemars;
#[doc(hidden)]
pub use serde as __serde;
