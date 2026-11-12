//! Repository checks that the compiler cannot express.
//!
//! - [`layers`] — the crate layering and toolkit-isolation contract;
//! - [`source`] — the source scans behind it: no toolkit import in the domain,
//!   no colour outside the theme.
//!
//! Run them with `cargo run -p pro100r-xtask` (or `cargo xtask` through an
//! alias); `cargo test -p pro100r-xtask` runs the same checks as tests, which
//! is what CI should use.

pub mod layers;
pub mod source;
