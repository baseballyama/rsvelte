use std::path::PathBuf;

use rsvelte_kernel::computation::registry::Registry;
use rsvelte_plugin_interface::{CallError, Extension, Settings, TaskKind, installed_package};
use serde::Deserialize;

use crate::registration::TASK;
use crate::{Configuration, TypeCheckConfiguration};

pub static EXTENSION: Extension = Extension {
    identifier: "svelte.check",
    install,
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    /// The installed `svelte` package directory; by default the one the project resolves.
    svelte: Option<PathBuf>,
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
            let base = &options.base;
            let error = |e: std::io::Error| CallError(format!("options of `svelte.check`: {e}"));
            let named = options.value.content_mapper.as_deref();
            let content_mapper =
                rsvelte_typescript_check::content_mapper(settings, named, base).map_err(error)?;
            let svelte = match options.value.svelte {
                Some(svelte) => Some(std::path::absolute(base.join(svelte)).map_err(error)?),
                None => installed_package("svelte", base).map_err(error)?,
            };
            match svelte {
                Some(svelte) => Some(TypeCheckConfiguration {
                    tsc,
                    content_mapper,
                    svelte,
                }),
                // A project without Svelte has no component to check.
                None if !runs => None,
                None => {
                    return Err(CallError(
                        "options of `svelte.check`: the project does not install `svelte`; name \
                         its directory with `svelte`"
                            .to_owned(),
                    ));
                }
            }
        }
        (None, _) if runs => {
            return Err(settings.missing(TASK, rsvelte_typescript_check::NEEDS_TYPE_CHECKER));
        }
        (_, None) if runs => {
            return Err(settings.missing(
                TASK,
                "the svelte package: the options of `svelte.check`, `{}` to use the project's",
            ));
        }
        _ => None,
    };
    crate::register(registry, &Configuration { check });
    Ok(())
}
