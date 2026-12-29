//! The names acorn declares twice where oxc follows TypeScript, which lets a type-only import
//! share a name with a value, a function have many declarations, and a namespace merge with a
//! class or a function.

use oxc_ast::AstKind;
use oxc_ast::ast::{Declaration, Statement, TSNamespaceDeclarationBody};
use oxc_semantic::{NodeId, ScopeId, SymbolFlags};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::{SyntaxError, TypescriptEslintAt};
use rustc_hash::FxHashMap;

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
                acorn_head_before_stop: None,
                typescript_code: None,
                redeclared_at: Some(at),
                typescript_eslint_at: TypescriptEslintAt::Label,
            }
        })
    }

    /// Each name declared again in a scope a host opened, such as the scope of a template block,
    /// rather than one its JavaScript opens: where, with where the name was declared before it.
    /// Acorn reads the parts apart, so it sees no name declared twice in two of them.
    #[must_use]
    pub fn redeclared_in_host_scopes(&self) -> FxHashMap<u32, u32> {
        let scoping = self.scoping();
        let mut redeclared = FxHashMap::default();
        for symbol in scoping.symbol_ids() {
            let declarations = scoping.symbol_redeclarations(symbol);
            if declarations.is_empty() {
                continue;
            }
            let scope = scoping.get_node_id(scoping.symbol_scope_id(symbol));
            if matches!(self.nodes().kind(scope), AstKind::Program(_)) {
                let mut starts: Vec<_> = declarations.iter().map(|it| it.span.start).collect();
                starts.sort_unstable();
                redeclared.extend(starts.windows(2).map(|pair| (pair[1], pair[0])));
            }
        }
        redeclared
    }

    /// Where acorn meets `global` a second time, where a `global` block TypeScript's emit declares
    /// as a namespace named `global` shares a scope with a binding of that name, which oxc does
    /// not see as one.
    fn global_redeclared(&self) -> Option<u32> {
        if !self.tree().erases_typescript() {
            return None;
        }
        let scoping = self.scoping();
        let declarations: Vec<_> = (scoping.symbol_ids())
            .filter(|&symbol| scoping.symbol_name(symbol) == "global")
            .flat_map(|symbol| {
                let redeclarations = scoping.symbol_redeclarations(symbol);
                if redeclarations.is_empty() {
                    let flags = scoping.symbol_flags(symbol);
                    let node = scoping.symbol_declaration(symbol);
                    vec![(flags, node, scoping.symbol_span(symbol))]
                } else {
                    (redeclarations.iter())
                        .map(|it| (it.flags, it.declaration, it.span))
                        .collect()
                }
            })
            .collect();
        if declarations.is_empty() {
            return None;
        }
        self.nodes().iter().find_map(|node| {
            let AstKind::TSGlobalDeclaration(global) = node.kind() else {
                return None;
            };
            if global.declare || !instantiates(&global.body.body) {
                return None;
            }
            let scope = node.scope_id();
            let at = global.global_span.start;
            let in_scope = |&&(_, declaration, _): &&(SymbolFlags, NodeId, oxc_span::Span)| {
                self.nodes().get_node(declaration).scope_id() == scope
            };
            // The emit merges it into a class, a function or an enum declared before it.
            let merged = (declarations.iter())
                .filter(in_scope)
                .any(|&(flags, _, span)| {
                    !flags.contains(SymbolFlags::Ambient)
                        && flags.intersects(MERGED_INTO)
                        && span.start < at
                });
            if merged {
                return None;
            }
            (declarations.iter())
                .find(|&&(flags, declaration, _)| self.clashes(scope, flags, declaration))
                .map(|&(_, _, span)| span.start.max(at))
        })
    }

    /// Whether the namespace TypeScript's emit declares in `scope`, with `var` at the top level
    /// and `let` elsewhere, declares again a name `declaration` binds.
    fn clashes(&self, scope: ScopeId, flags: SymbolFlags, declaration: NodeId) -> bool {
        let scoping = self.scoping();
        let declared_in = self.nodes().get_node(declaration).scope_id();
        // A catch clause's parameter is in the scope of its body.
        if flags.contains(SymbolFlags::CatchVariable) {
            return declared_in == scope || scoping.scope_parent_id(scope) == Some(declared_in);
        }
        match self.binding(flags, declaration, false) {
            Binding::Lexical => declared_in == scope,
            // A `var` is declared in each scope from where it is written up to its function's.
            Binding::Var if scope != scoping.root_scope_id() => {
                let mut current = Some(declared_in);
                while let Some(at) = current {
                    if at == scope {
                        return true;
                    }
                    if scoping.scope_flags(at).is_var() {
                        return false;
                    }
                    current = scoping.scope_parent_id(at);
                }
                false
            }
            Binding::Var | Binding::None => false,
        }
    }

    /// How acorn binds `declaration`, given whether a value an enum or a namespace merges into
    /// was declared before it.
    fn binding(&self, flags: SymbolFlags, declaration: NodeId, after_value: bool) -> Binding {
        if flags.contains(SymbolFlags::Ambient) || self.namespace_export(declaration) {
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

impl Semantic {
    /// Whether `declaration` declares a variable a namespace exports by its name, which
    /// TypeScript's emit, that acorn reads in place of the module, assigns to the namespace instead
    /// of declaring, destructured or not.
    fn namespace_export(&self, declaration: NodeId) -> bool {
        if !self.tree().erases_typescript() {
            return false;
        }
        let nodes = self.nodes();
        if !matches!(nodes.kind(declaration), AstKind::VariableDeclarator(_)) {
            return false;
        }
        let mut parents = nodes.ancestor_kinds(declaration);
        matches!(
            (parents.next(), parents.next(), parents.next()),
            (
                Some(AstKind::VariableDeclaration(_)),
                Some(AstKind::ExportDeclaration(_)),
                Some(AstKind::TSModuleBlock(_))
            )
        )
    }
}

#[cfg(test)]
mod tests;
