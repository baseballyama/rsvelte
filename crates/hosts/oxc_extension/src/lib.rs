//! The Svelte formatter and linter as extensions of oxfmt and oxlint, for every host that runs
//! those: the command line, the Node.js addon and the browser.
//!
//! This crate starts no process and reads no file itself, so that it also runs in a browser. A
//! host passes in what needs one: the Tailwind CSS sorter, the JS plugins, and the facts about the
//! files around a document.

use std::any::Any;

pub mod format;
pub mod lint;

fn panic_message(panic: &(dyn Any + Send)) -> &str {
    (panic.downcast_ref::<String>().map(String::as_str))
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("a payload that is not a string")
}
