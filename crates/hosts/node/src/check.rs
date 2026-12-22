//! `check()` of `@rsvelte/rsvelte/check`: a type check, which runs a type checker's process, so it
//! runs on a thread of Node.js's pool.

use std::path::PathBuf;

/// One document to check in the project in `directory`.
#[derive(Debug)]
pub struct Check {
    pub directory: PathBuf,
    pub file_name: String,
    pub source: String,
}

impl napi::Task for Check {
    type JsValue = String;
    type Output = String;

    fn compute(&mut self) -> napi::Result<String> {
        rsvelte_command_line::check_document(&self.directory, &self.file_name, &self.source)
            .map_err(napi::Error::from_reason)
    }

    fn resolve(&mut self, _: napi::Env, output: String) -> napi::Result<String> {
        Ok(output)
    }
}
