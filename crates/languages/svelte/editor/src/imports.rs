//! The module names a script imports, and each relative one written again after a file moves, as
//! the official Svelte language server updates them when the editor renames a file.

use std::path::{Component as PathComponent, Path, PathBuf};

use oxc_ast::ast::{
    ExportAllDeclaration, ExportFromDeclaration, Expression, ImportDeclaration,
    ImportDeclarationSpecifier, ImportExpression, Program, StringLiteral,
};
use oxc_ast_visit::Visit;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::Component;

/// A module name as the script writes it.
#[derive(Debug, PartialEq, Eq)]
pub struct Specifier<'t> {
    /// The text between the quotes.
    pub span: Span,
    pub text: &'t str,
    /// The name a default import binds, as `A` in `import A from` and `import { default as A }`.
    pub default: Option<Span>,
}

/// The names that start with `./` or `../` in the component's imports, exports and `import()`s,
/// in source order.
#[must_use]
pub fn relative<'t>(component: &Component, text: &'t str) -> Vec<Specifier<'t>> {
    let mut names = of_component(component, text);
    names.retain(|name| {
        let text = name.text;
        [".", ".."].contains(&text) || text.starts_with("./") || text.starts_with("../")
    });
    names
}

/// Each name in the component's imports, exports and `import()`s, in source order. A name
/// written with an escape is left out, as its text is not its value.
#[must_use]
pub fn of_component<'t>(component: &Component, text: &'t str) -> Vec<Specifier<'t>> {
    let mut found = Found {
        text,
        names: Vec::new(),
    };
    for script in component.scripts() {
        found.visit_program(component.javascript.get_program(script.program));
    }
    found.names.sort_by_key(|name| name.span.start_offset);
    found.names
}

/// [`of_component`] of a script `text` that `program` is parsed from.
#[must_use]
pub fn of_program<'t>(program: &Program<'_>, text: &'t str) -> Vec<Specifier<'t>> {
    let mut found = Found {
        text,
        names: Vec::new(),
    };
    found.visit_program(program);
    found.names
}

struct Found<'t> {
    text: &'t str,
    names: Vec<Specifier<'t>>,
}

impl Found<'_> {
    fn name(&mut self, literal: &StringLiteral<'_>, default: Option<Span>) {
        let span = Span::new(literal.span.start + 1, literal.span.end.saturating_sub(1));
        let Some(text) = self
            .text
            .get(span.start_offset as usize..span.end_offset as usize)
        else {
            return;
        };
        if literal.value.as_str() == Some(text) {
            self.names.push(Specifier {
                span,
                text,
                default,
            });
        }
    }
}

impl<'a> Visit<'a> for Found<'_> {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        let default = (it.specifiers.iter().flatten()).find_map(|specifier| match specifier {
            ImportDeclarationSpecifier::ImportDefaultSpecifier(default) => Some(default.local.span),
            ImportDeclarationSpecifier::ImportSpecifier(named)
                if named.imported.name() == "default" =>
            {
                Some(named.local.span)
            }
            _ => None,
        });
        let default = default.map(|span| Span::new(span.start, span.end));
        self.name(&it.source, default);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        self.name(&it.source, None);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        self.name(&it.source, None);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(source) = &it.source {
            self.name(source, None);
        }
        oxc_ast_visit::walk::walk_import_expression(self, it);
    }
}

/// The file extensions a module name may end with in place of the script's own, such as `.js`
/// for a `.ts` file.
const SCRIPT_EXTENSIONS: &[&str] = &[".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"];

/// `written`, which names `target`, for a module in `importer` that names `moved` instead.
///
/// It keeps how `written` is written: with or without its extension, with the `.js` written for a
/// `.ts` file, or as a folder for its `index` while the file stays one. `None` where `written`
/// names `target` some other way.
#[must_use]
pub fn renamed(written: &str, target: &Path, importer: &Path, moved: &Path) -> Option<String> {
    let last = written.rsplit('/').next().unwrap_or(written);
    let base = target.file_name()?.to_str()?;
    let stem = stem_of_extension(base);
    let without = |path: &Path| -> Option<PathBuf> {
        Some(path.with_file_name(stem_of(path.file_name()?.to_str()?)))
    };
    let new = if last == base {
        moved.to_path_buf()
    } else if last == stem || Some(last) == stem.strip_suffix(".d") {
        without(moved)?
    } else if let Some(extension) = SCRIPT_EXTENSIONS
        .iter()
        .find(|extension| last.strip_suffix(**extension) == Some(stem))
    {
        let mut path = without(moved)?.into_os_string();
        path.push(extension);
        PathBuf::from(path)
    } else if stem == "index" && ([".", ".."].contains(&last) || !last.contains('.')) {
        if stem_of(moved.file_name()?.to_str()?) == "index" {
            moved.parent()?.to_path_buf()
        } else {
            without(moved)?
        }
    } else {
        return None;
    };
    let relative = relative_path(importer, &new)?;
    Some(if relative.is_empty() {
        ".".to_owned()
    } else if relative == ".." || relative.starts_with("../") {
        relative
    } else {
        format!("./{relative}")
    })
}

/// `name` without its last extension.
fn stem_of_extension(name: &str) -> &str {
    name.rfind('.')
        .filter(|&dot| dot > 0)
        .map_or(name, |dot| &name[..dot])
}

/// `name` without its last extension and a `.d` before it.
fn stem_of(name: &str) -> &str {
    let stem = stem_of_extension(name);
    stem.strip_suffix(".d").unwrap_or(stem)
}

/// `to` from the folder `from`, with `/` between the names; `None` where they share no root.
pub(crate) fn relative_path(from: &Path, to: &Path) -> Option<String> {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    if shared == 0 {
        return None;
    }
    let up = from[shared..].iter().map(|_| "..");
    let down = to[shared..].iter().map(|part| match part {
        PathComponent::Normal(name) => name.to_str(),
        _ => None,
    });
    let parts: Option<Vec<&str>> = up.map(Some).chain(down).collect();
    Some(parts?.join("/"))
}

#[cfg(test)]
mod tests;
