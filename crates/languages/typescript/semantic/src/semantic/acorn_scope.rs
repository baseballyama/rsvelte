//! The names acorn declares twice where oxc follows TypeScript, which lets a type-only import
//! share a name with a value, a function have many declarations, and a namespace merge with a
//! class or a function.

use oxc_ast::AstKind;
use oxc_ast::ast::{Declaration, Statement, TSNamespaceDeclarationBody};
use oxc_semantic::SymbolFlags;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::{SyntaxError, TypescriptEslintAt};

use super::Semantic;

/// How acorn's scope binds a declaration.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    Lexical,
    Var,
    /// A type, an overload signature or an ambient declaration, which acorn binds as no value.
    None,
}

/// What TypeScript's emit merges an enum or a namespace into instead of declaring it.
const MERGED_INTO: SymbolFlags = SymbolFlags::Class
    .union(SymbolFlags::Function)
    .union(SymbolFlags::Enum)
    .union(SymbolFlags::ValueModule);

impl Semantic {
    /// acorn's error at the first name it declares twice that oxc lets TypeScript declare
    /// again, for a host whose compiler parses with acorn.
    #[must_use]
    pub fn acorn_redeclaration(&self) -> Option<SyntaxError> {
        let scoping = self.scoping();
        let mut first: Option<(u32, &str)> = None;
        for symbol in scoping.symbol_ids() {
            let declarations = scoping.symbol_redeclarations(symbol);
            if declarations.is_empty() {
                continue;
            }
            let (mut lexical, mut var, mut value) = (false, false, false);
            for declaration in declarations {
                let binding = self.binding(declaration.flags, declaration.declaration, value);
                let twice = match binding {
                    Binding::Lexical => lexical || var,
                    Binding::Var => lexical,
                    Binding::None => false,
                };
                if twice {
                    let at = declaration.span.start;
                    if first.is_none_or(|(first, _)| at < first) {
                        first = Some((at, scoping.symbol_name(symbol)));
                    }
                    break;
                }
                lexical |= binding == Binding::Lexical;
                var |= binding == Binding::Var;
                value |= !declaration.flags.contains(SymbolFlags::Ambient)
                    && declaration.flags.intersects(MERGED_INTO);
            }
        }
        if let Some(at) = self.global_redeclared()
            && first.is_none_or(|(first, _)| at < first)
        {
            first = Some((at, "global"));
        }
        first.map(|(at, name)| {
            let message = format!("Identifier '{name}' has already been declared");
            SyntaxError {
                diagnostic: Diagnostic::error("parse_error", message, Span::new(at, at)),
                acorn_stops_at: None,
                typescript_code: None,
                redeclared_at: Some(at),
                typescript_eslint_at: TypescriptEslintAt::Label,
            }
        })
    }

    /// Whether the name declared again at `at` is in a scope a host opened, such as the scope of a
    /// template block, rather than one its JavaScript opens: acorn reads the parts apart, so it
    /// sees no name declared twice there.
    #[must_use]
    pub fn redeclares_in_host_scope(&self, at: u32) -> bool {
        let scoping = self.scoping();
        scoping.symbol_ids().any(|symbol| {
            scoping
                .symbol_redeclarations(symbol)
                .iter()
                .any(|declaration| declaration.span.start == at)
                && matches!(
                    self.nodes()
                        .kind(scoping.get_node_id(scoping.symbol_scope_id(symbol))),
                    AstKind::Program(_)
                )
        })
    }

    /// Where acorn meets `global` a second time, where a `global` block TypeScript's emit declares
    /// as a namespace named `global` shares its scope with a binding of that name, which oxc
    /// does not see as one.
    fn global_redeclared(&self) -> Option<u32> {
        if !self.tree().erases_typescript() {
            return None;
        }
        let scoping = self.scoping();
        self.nodes().iter().find_map(|node| {
            let AstKind::TSGlobalDeclaration(global) = node.kind() else {
                return None;
            };
            if global.declare || !instantiates(&global.body.body) {
                return None;
            }
            let scope = node.scope_id();
            // The emit declares it with `var` at the top level and `let` elsewhere.
            let top = scope == scoping.root_scope_id();
            let symbol = scoping.get_binding(scope, "global".into())?;
            let declarations = scoping.symbol_redeclarations(symbol);
            let spans = if declarations.is_empty() {
                vec![(
                    scoping.symbol_flags(symbol),
                    scoping.symbol_declaration(symbol),
                    scoping.symbol_span(symbol),
                )]
            } else {
                (declarations.iter())
                    .map(|it| (it.flags, it.declaration, it.span))
                    .collect()
            };
            // The emit merges it into a class, a function or an enum declared before it.
            let merged = |&(flags, _, span): &(SymbolFlags, _, oxc_span::Span)| {
                !flags.contains(SymbolFlags::Ambient)
                    && flags.intersects(MERGED_INTO)
                    && span.start < global.global_span.start
            };
            if spans.iter().any(merged) {
                return None;
            }
            spans.into_iter().find_map(|(flags, declaration, span)| {
                let twice = match self.binding(flags, declaration, false) {
                    Binding::Lexical => true,
                    Binding::Var => !top,
                    Binding::None => false,
                };
                twice.then(|| span.start.max(global.global_span.start))
            })
        })
    }

    /// How acorn binds `declaration`, given whether a value an enum or a namespace merges into
    /// was declared before it.
    fn binding(
        &self,
        flags: SymbolFlags,
        declaration: oxc_semantic::NodeId,
        after_value: bool,
    ) -> Binding {
        if flags.contains(SymbolFlags::Ambient) {
            Binding::None
        } else if flags.intersects(SymbolFlags::Enum | SymbolFlags::ValueModule) {
            // TypeScript's emit declares an enum or a namespace with `var` at the top level and
            // `let` elsewhere, unless it merges into a value declared before it.
            let declared_in = self.nodes().get_node(declaration).scope_id();
            match (self.tree().erases_typescript() && !after_value, declared_in) {
                (false, _) => Binding::None,
                (true, scope) if scope == self.scoping().root_scope_id() => Binding::Var,
                (true, _) => Binding::Lexical,
            }
        } else if flags.intersects(
            SymbolFlags::BlockScopedVariable
                | SymbolFlags::Class
                | SymbolFlags::Import
                | SymbolFlags::TypeImport,
        ) {
            Binding::Lexical
        } else if flags.contains(SymbolFlags::FunctionScopedVariable) {
            Binding::Var
        } else if flags.contains(SymbolFlags::Function) {
            // Functions are vars at the top of a function body and lexical everywhere else in a
            // module, by where each is declared: a `var` hoists the symbol out of a block.
            let declared_in = self.nodes().get_node(declaration).scope_id();
            match self.nodes().kind(declaration) {
                AstKind::Function(function) if function.body.is_none() => Binding::None,
                _ if self.scoping().scope_flags(declared_in).is_function() => Binding::Var,
                _ => Binding::Lexical,
            }
        } else {
            Binding::None
        }
    }
}

/// Whether TypeScript's emit gives `statements` a body: anything but types, ambient declarations
/// and namespaces of only those.
fn instantiates(statements: &[Statement<'_>]) -> bool {
    statements.iter().any(|statement| {
        let declaration = match statement {
            Statement::ExportDeclaration(export) => &export.declaration,
            Statement::ExportNamedDeclaration(_) => return false,
            statement => match statement.as_declaration() {
                Some(declaration) => declaration,
                None => return true,
            },
        };
        match declaration {
            Declaration::VariableDeclaration(it) => !it.declare,
            Declaration::FunctionDeclaration(it) => !it.declare && it.body.is_some(),
            Declaration::ClassDeclaration(it) => !it.declare,
            Declaration::TSEnumDeclaration(it) => !it.declare,
            Declaration::TSNamespaceDeclaration(it) => {
                !it.declare
                    && match &it.body {
                        TSNamespaceDeclarationBody::TSModuleBlock(block) => {
                            instantiates(&block.body)
                        }
                        TSNamespaceDeclarationBody::TSNamespaceDeclaration(_) => true,
                    }
            }
            Declaration::TSImportEqualsDeclaration(_) => true,
            // Types and external modules declare no value of their own.
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests;
