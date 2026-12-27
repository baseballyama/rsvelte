use std::sync::Arc;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::plugins::{Dependency, Plugin};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::output::emitter::Emitter;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_check::{
    Check, CheckedDocument, Documents, FileReader, MappedLanguage, MappedLanguages, TypeCheckers,
    TypeScriptDocument, TypeScriptEnv, TypeScriptStandIn, TypeScriptView,
};
use rsvelte_vue_semantic::Resolved;
use rsvelte_vue_syntax::Parsed;

use crate::Configuration;

pub(crate) static PLUGIN: Plugin = Plugin {
    identifier: "vue.check",
    version: env!("CARGO_PKG_VERSION"),
    dependencies: &[
        Dependency {
            identifier: "vue.semantic",
            requirement: concat!("=", env!("CARGO_PKG_VERSION")),
        },
        Dependency {
            identifier: "typescript.check",
            requirement: concat!("=", env!("CARGO_PKG_VERSION")),
        },
    ],
};

pub fn register(reg: &mut Registry, config: &Configuration) {
    reg.plugin(&PLUGIN);
    rsvelte_typescript_check::register_service(reg);
    rsvelte_vue_semantic::register(reg);
    reg.finish_task(Check {
        identifier: "vue.check/default",
        documents: Documents::Matching(rsvelte_vue_syntax::matches),
        tsc: config.check.as_ref().map(|c| c.tsc.clone()),
        stand_in: None,
        imported: None,
        languages: false,
    });
    let env = config
        .check
        .as_ref()
        .map(|c| Arc::new(typescript_env(&c.vue, &c.content_mapper)));
    if let Some(check) = &config.check {
        reg.contribute::<MappedLanguages>(MappedLanguage {
            extension: EXTENSION,
            content_mapper: check.content_mapper.clone(),
            env: env.clone(),
        });
        reg.contribute::<TypeCheckers>(check.tsc.checker.clone());
    }
    reg.provide::<TypeScriptView>("vue", rsvelte_vue_syntax::matches, move |context| {
        typescript_view(context, env.as_ref())
    });
    // A language's own stand-in serves every check, the project-wide one included.
    reg.provide::<TypeScriptStandIn>("vue", rsvelte_vue_syntax::matches, |_| {
        Some(STAND_IN.to_owned())
    });
}

const HELPERS: (&str, &str) = (
    "template-helpers.d.ts",
    include_str!("../vendor/template-helpers.d.ts"),
);

const EXTENSION: &str = ".vue";

/// What the run tells a projection, which a JavaScript component's export reads.
const CHECK_OPTIONS: (&str, &str) = (
    "vue-check-options.d.ts",
    "interface __rsvelte_check_options {}\n",
);

/// What an import of a component the check cannot project reads: a value of any type.
pub(crate) const STAND_IN: &str =
    "declare const __rsvelte_stand_in: any;\nexport default __rsvelte_stand_in;\n";

/// What vue-tsc adds to the project: @vue/language-core's template helpers and the vue package.
/// The checker reads each component through the content mapper, as vue-tsc's language plugin
/// gives TypeScript the virtual code of a `.vue` file.
fn typescript_env(vue: &std::path::Path, content_mapper: &std::path::Path) -> TypeScriptEnv {
    TypeScriptEnv {
        mapped_extension: Some(EXTENSION),
        content_mapper: Some(content_mapper.to_owned()),
        declarations: vec![HELPERS, CHECK_OPTIONS],
        include: Vec::new(),
        replaced: Vec::new(),
        script_modules: Vec::new(),
        // vue-tsc reads the declaration only in place of a JavaScript component, which a list of
        // extensions cannot say.
        declared: Vec::new(),
        notes: Vec::new(),
        readers: vec![FileReader {
            extension: EXTENSION,
            is_javascript: crate::content_mapper::reads_as_javascript,
            imports: crate::content_mapper::imports,
            exports: crate::content_mapper::exports,
        }],
        paths: vec![
            ("vue".to_owned(), vue.join("dist/vue.d.mts")),
            (
                "vue/jsx-runtime".to_owned(),
                vue.join("jsx-runtime/index.d.ts"),
            ),
        ],
    }
}

/// The component as vue-tsc's checker sees it ([`TypeScriptView`]): @vue/language-core's virtual
/// code ([`crate::project`]), which the checker reads through the content mapper.
fn typescript_view(
    context: &DocumentContext<'_>,
    env: Option<&Arc<TypeScriptEnv>>,
) -> Result<TypeScriptDocument, Diagnostic> {
    let c = context.get::<Parsed>().as_ref().map_err(Clone::clone)?;
    let res = context
        .get::<Resolved>()
        .as_ref()
        .expect("a parsed component is resolved");
    let projection = match crate::project::project(c, context.source_text(), res) {
        Ok(projection) => projection,
        // vue-tsc checks JavaScript only with `checkJs`, which was all a JavaScript component
        // could get before it had a projection.
        Err(_) if c.script.is_some() && !c.typescript => {
            return Ok(TypeScriptDocument::Unchecked { env: env.cloned() });
        }
        Err(u) => return Err(u.diagnostic("check_unsupported", Some("the type-check projection"))),
    };
    let env = env.ok_or_else(|| {
        Diagnostic::error(
            "check_unconfigured",
            "vue.check needs the vue package",
            Span::new(0, 0),
        )
    })?;
    let imports = c.script.as_ref().map_or_else(Vec::new, |_| {
        rsvelte_typescript_check::imports(
            c.javascript.get_program(c.program),
            &context.document.text,
        )
    });
    Ok(TypeScriptDocument::Checked(Arc::new(CheckedDocument {
        map_back: Emitter::lookup_overlap,
        env: Arc::clone(env),
        extension: if projection.javascript { ".js" } else { ".ts" },
        projection: Arc::new(projection.emitter),
        imports,
        store_reads: Vec::new(),
        hidden: Vec::new(),
        drops_unmapped: false,
        inserted: Vec::new(),
        component_tags: Vec::new(),
    })))
}
