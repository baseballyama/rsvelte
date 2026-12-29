//! Loads a JavaScript or TypeScript oxfmt or oxlint configuration file with Node.js, as their
//! Node.js command lines load it.

use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

/// Prints the configuration in the file named by the first argument as JSON: its default export, as
/// oxfmt's and oxlint's `importJsConfig` takes it, or under Vite+, the field of it the second
/// argument names, as their `loadViteConfigField` does with the project's own `vite-plus`.
const LOADER: &str = r#"
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";

const [, file, field] = process.argv;
const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

async function defaultExport() {
	const { default: config } = await import(pathToFileURL(file).href);
	if (config === undefined) throw new Error("Configuration file has no default export.");
	if (!isObject(config))
		throw new Error("Configuration file must have a default export that is an object.");
	return config;
}

async function viteField() {
	const loader = createRequire(file).resolve("vite-plus/config");
	const { loadUserConfig } = await import(pathToFileURL(loader).href);
	const loaded = await loadUserConfig({ configFile: file, fields: [field] });
	if (!loaded || !(field in loaded.config)) return null;
	const config = loaded.config[field];
	if (!isObject(config))
		throw new Error(`The \`${field}\` field in the default export must be an object.`);
	return config;
}

// The answer is this process's output; anything the configuration logs goes to the errors.
console.log = console.error;
try {
	const config = await (process.env.VP_VERSION ? viteField() : defaultExport());
	process.stdout.write(JSON.stringify(config));
} catch (error) {
	process.stderr.write(String(error?.message ?? error));
	process.exitCode = 1;
}
"#;

pub(super) struct Node;

impl oxfmt::HostConfigLoader for Node {
    fn load(&self, path: &Path) -> Result<Value, String> {
        load(path, "fmt")
    }
}

impl oxlint::cli::HostConfigLoader for Node {
    fn load(&self, path: &Path) -> Result<Value, String> {
        load(path, "lint")
    }
}

fn load(path: &Path, vite_field: &str) -> Result<Value, String> {
    let output = Command::new("node")
        .args(["--input-type=module", "--eval", LOADER])
        .arg(path)
        .arg(vite_field)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| {
            format!("a JavaScript or TypeScript configuration needs `node`: {error}")
        })?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim_end()
            .to_owned());
    }
    serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())
}
