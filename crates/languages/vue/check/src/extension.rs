use std::path::PathBuf;

use rsvelte_kernel::computation::registry::Registry;
use rsvelte_plugin_interface::{CallError, Extension, Settings, TaskKind, installed_package};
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
    /// The installed `vue` package directory; by default the one the project resolves.
    vue: Option<PathBuf>,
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
            let error = |e: std::io::Error| CallError(format!("options of `vue.check`: {e}"));
            let vue = match options.value.vue {
                Some(vue) => Some(std::path::absolute(base.join(vue)).map_err(error)?),
                None => installed_package("vue", base).map_err(error)?,
            };
            let named = options.value.content_mapper.as_deref();
            match vue {
                Some(vue) => Some(TypeCheckConfiguration {
                    tsc,
                    vue,
                    content_mapper: rsvelte_typescript_check::content_mapper(settings, named, base)
                        .map_err(error)?,
                }),
                // A project without Vue has no component to check.
                None if !runs => None,
                None => {
                    return Err(CallError(
                        "options of `vue.check`: the project does not install `vue`; name its \
                         directory with `vue`"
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
                "the vue package: the options of `vue.check`, `{}` to use the project's",
            ));
        }
        _ => None,
    };
    crate::register(registry, &Configuration { check });
    Ok(())
}
