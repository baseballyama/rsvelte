use std::path::PathBuf;

use rsvelte_kernel::computation::registry::Registry;
use rsvelte_plugin_interface::{CallError, Extension, Settings, TaskKind};
use serde::Deserialize;

use crate::{Configuration, TypeCheckConfiguration};

pub static EXTENSION: Extension = Extension {
    identifier: "vue.check",
    install,
};

const TASK: &str = "vue.check/default";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    /// The installed `vue` package directory.
    vue: PathBuf,
    /// The content mapper executable; by default the one rsvelte ships
    /// ([`rsvelte_typescript_check::content_mapper`]).
    #[serde(default, rename = "contentMapper")]
    content_mapper: Option<String>,
}

fn install(registry: &mut Registry, settings: &mut Settings) -> Result<(), CallError> {
    let runs = settings.runs(TASK, TaskKind::Finish);
    let tsc = rsvelte_typescript_check::type_checker(settings, runs)?;
    let options = settings.options::<Options>(EXTENSION.identifier)?;
    let check = match (tsc, options) {
        (Some(tsc), Some(options)) => {
            let error = |e: std::io::Error| CallError(format!("options of `vue.check`: {e}"));
            let named = options.value.content_mapper.as_deref();
            Some(TypeCheckConfiguration {
                tsc,
                vue: std::path::absolute(options.base.join(options.value.vue)).map_err(error)?,
                content_mapper: rsvelte_typescript_check::content_mapper(
                    settings,
                    named,
                    &options.base,
                )
                .map_err(error)?,
            })
        }
        (None, _) if runs => {
            return Err(settings.missing(TASK, rsvelte_typescript_check::NEEDS_TYPE_CHECKER));
        }
        (_, None) if runs => {
            return Err(
                settings.missing(TASK, "the vue package: `vue` in the options of `vue.check`")
            );
        }
        _ => None,
    };
    crate::register(registry, &Configuration { check });
    Ok(())
}
