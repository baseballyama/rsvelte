//! `lint()` of `@rsvelte/rsvelte/lint`: a lint, which can wait for the process that runs JS
//! plugins, so it runs on a thread of Node.js's pool.

/// One document to lint with `configuration`, the text of an `.oxlintrc.json`.
#[derive(Debug)]
pub struct Lint {
    pub file_name: String,
    pub source: String,
    pub configuration: String,
}

impl napi::Task for Lint {
    type JsValue = String;
    type Output = String;

    fn compute(&mut self) -> napi::Result<String> {
        rsvelte_command_line::lint_document(
            self.file_name.as_ref(),
            &self.source,
            &self.configuration,
        )
        .map_err(|error| napi::Error::from_reason(error.to_string()))
    }

    fn resolve(&mut self, _: napi::Env, output: String) -> napi::Result<String> {
        Ok(output)
    }
}
