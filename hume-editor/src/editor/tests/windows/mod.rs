//! Tests that run only on Windows, gated once at the `mod windows;`
//! declaration in the parent: files in here need no `#[cfg]` attributes.
//!
//! A test file with both portable and Windows-only tests is split into a
//! same-named file here holding the Windows-only half.

use super::*;

mod buffer_store;
mod shells;
