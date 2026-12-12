//! Product-neutral code that several products share as a synced copy.
//!
//! Each module is independent and sits behind the feature of the same name, so a product pays only
//! for what it enables. No module names a product or takes a product's types.
//!
//! See the common crate table in `README.md` for the features and modules.

#[cfg(feature = "buildinfo")]
pub mod buildinfo;
#[cfg(feature = "fsx")]
pub mod fsx;
#[cfg(feature = "localtime")]
pub mod localtime;
#[cfg(feature = "log")]
pub mod log;
#[cfg(feature = "out")]
pub mod out;
#[cfg(feature = "page")]
pub mod page;
#[cfg(feature = "width")]
pub mod width;
#[cfg(feature = "xtask")]
pub mod xtask;
