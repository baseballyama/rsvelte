//! Printing a JavaScript tree with `oxc_codegen`.
//!
//! [`Layout::Oxc`] is `oxc_codegen`'s own layout; [`Layout::Esrap`] follows esrap's text where
//! the two differ.

use oxc_allocator::Allocator;
use oxc_ast::ast::{ExpressionStatement, Program};
pub use oxc_codegen::Expansion;
use oxc_codegen::{
    Codegen, CodegenOptions, CommentOptions, DirectiveStatements, LegalComment, StatementExpansion,
};
use rsvelte_kernel::output::emitter::{Emitter, Mapping};
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex};

mod comments;
#[cfg(test)]
mod tests;

use comments::CommentCursor;

/// Whose layout the text follows where printers of the same tree differ.
#[derive(Clone, Copy, Debug)]
pub enum Layout<'o> {
    /// `oxc_codegen`'s, with each comment before the node it is attached to.
    Oxc,
    /// Upstream's printer, esrap: comments where it puts them by the source positions the printed
    /// nodes keep, operands in parentheses where its precedence table ranks them lower, and bare
    /// the string statements the lowering moved out of a prologue, wherever they landed.
    Esrap(Directives<'o>),
}

/// The string statements a lowering moved out of a prologue, by their addresses in the output
/// arena: esrap prints a statement it read as a directive bare, and any other string statement in
/// parentheses.
#[derive(Clone, Copy)]
pub struct Directives<'o>(DirectiveStatements<'o>);

impl<'o> Directives<'o> {
    /// `statements` holds the address of each moved statement, see [`address`].
    #[must_use]
    pub fn new(allocator: &'o Allocator, statements: &[usize]) -> Self {
        let statements: &'o [usize] = allocator.alloc_slice_copy(statements);
        Self(allocator.alloc(move |statement: &ExpressionStatement<'_>| {
            statements.contains(&address(statement))
        }))
    }
}

impl std::fmt::Debug for Directives<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Directives").finish_non_exhaustive()
    }
}

/// What keys a statement in [`Directives`]: an arena node does not move.
#[must_use]
pub fn address(statement: &ExpressionStatement<'_>) -> usize {
    std::ptr::from_ref(statement).addr()
}

fn codegen<'a>(program: &Program<'a>, options: CodegenOptions, layout: Layout<'a>) -> Codegen<'a> {
    let Layout::Esrap(directives) = layout else {
        return Codegen::new().with_options(options);
    };
    let options = CodegenOptions {
        esrap_precedence: true,
        ..options
    };
    let codegen = Codegen::new().with_directive_statements(directives.0);
    // Without comments the cursor would only cost allocations.
    if program.comments.is_empty() {
        return codegen.with_options(options);
    }
    let cursor = CommentCursor::new(program.source_text, &program.comments);
    codegen
        .with_options(CodegenOptions {
            comments: CommentOptions {
                normal: false,
                jsdoc: false,
                legal: LegalComment::None,
                ..CommentOptions::default()
            },
            ..options
        })
        .with_comment_hook(Box::new(cursor))
}

thread_local! {
    static BUFFER: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// One buffer per thread grows once; each program gets a copy of exactly its output's length,
/// which starts with `head`.
fn printed<'a>(
    codegen: Codegen<'a>,
    program: &Program<'a>,
    head: &[&str],
) -> oxc_codegen::CodegenReturn<'a> {
    let buffer = BUFFER.with_borrow_mut(std::mem::take);
    let mut printed = codegen.with_buffer(buffer).build(program);
    let mut code = String::with_capacity(head_len(head) + printed.code.len());
    code.extend(head.iter().copied());
    code.push_str(&printed.code);
    BUFFER.with_borrow_mut(|b| *b = std::mem::replace(&mut printed.code, code));
    printed
}

#[must_use]
pub fn print(program: &Program<'_>) -> String {
    print_with(program, Layout::Oxc)
}

#[must_use]
pub fn print_with<'a>(program: &Program<'a>, layout: Layout<'a>) -> String {
    printed(codegen(program, options(), layout), program, &[]).code
}

/// [`print()`] as TypeScript's emit lays it out: with the parentheses the tree holds, as it keeps
/// those of its source, and a space before a tagged template's template.
#[must_use]
pub fn print_with_parentheses(program: &Program<'_>) -> String {
    let options = CodegenOptions {
        parentheses_as_written: true,
        space_before_template: true,
        ..options()
    };
    printed(codegen(program, options, Layout::Oxc), program, &[]).code
}

/// [`print()`], with what `expand` returns printed in place of a statement.
#[must_use]
pub fn print_expanding<'a>(program: &Program<'a>, expand: StatementExpansion<'a>) -> String {
    let codegen = Codegen::new()
        .with_options(options())
        .with_statement_expansion(expand);
    printed(codegen, program, &[]).code
}

/// Upstream's printer keeps a template literal's text as written, `</script` too, a number's and
/// a directive's.
fn options() -> CodegenOptions {
    CodegenOptions {
        escape_script_close_tag: false,
        numbers_as_written: true,
        directives_as_written: true,
        ..CodegenOptions::default()
    }
}

/// [`print_with()`]; with `lines`, which indexes `program.source_text` by `\n`, also a point
/// mapping wherever the printer maps a node back into the source.
#[must_use]
pub fn emit_with<'a>(
    program: &Program<'a>,
    lines: Option<&LineIndex>,
    layout: Layout<'a>,
) -> Emitter {
    emit_after(&[], program, lines, layout)
}

/// [`emit_with()`], with the pieces of `head` written before the program and mapped nowhere.
#[must_use]
pub fn emit_after<'a>(
    head: &[&str],
    program: &Program<'a>,
    lines: Option<&LineIndex>,
    layout: Layout<'a>,
) -> Emitter {
    lines.map_or_else(
        || Emitter {
            out: printed(codegen(program, options(), layout), program, head).code,
            ..Emitter::default()
        },
        |lines| print_mapped_with(head, program, lines, layout),
    )
}

fn head_len(head: &[&str]) -> usize {
    head.iter().map(|piece| piece.len()).sum()
}

fn print_mapped_with<'a>(
    head: &[&str],
    program: &Program<'a>,
    lines: &LineIndex,
    layout: Layout<'a>,
) -> Emitter {
    // The printer counts ECMAScript's line breaks, which differ from `\n` only at a lone CR, LS or
    // PS.
    let text = program.source_text;
    // Single-character searches, which are fast; a pattern of several characters is not.
    let other_breaks = text.contains('\u{2028}')
        || text.contains('\u{2029}')
        || (text.match_indices('\r')).any(|(i, _)| text.as_bytes().get(i + 1) != Some(&b'\n'));
    let ecmascript;
    let source = if other_breaks {
        ecmascript = LineIndex::with_breaks(text, LineBreaks::Ecmascript);
        &ecmascript
    } else {
        lines
    };
    // The corpus compares the map with esrap's, which maps only where printed nodes start or end.
    let options = CodegenOptions {
        source_map_path: Some("source".into()),
        source_map_nodes_only: true,
        ..options()
    };
    let printed = printed(codegen(program, options, layout), program, head);
    let mut emitter = Emitter::default();
    if let Some(map) = printed.map {
        let start = head_len(head);
        let mut generated = Cursor::new(&printed.code[start..]);
        emitter.mappings = map
            .get_tokens()
            .filter_map(|token| {
                Some(Mapping {
                    generated: start as u32
                        + generated.seek(token.get_dst_line(), token.get_dst_col())?,
                    source_text: source.offset(token.get_src_line() + 1, token.get_src_col())?,
                    len: 0,
                })
            })
            .collect();
    }
    emitter.out = printed.code;
    emitter
}

/// The byte offsets of 0-based (line, UTF-16 column) positions met in increasing order, as the
/// printer emits them: one pass over the text instead of an index of it.
struct Cursor<'t> {
    text: &'t str,
    byte: usize,
    line: u32,
    column: u32,
}

impl<'t> Cursor<'t> {
    const fn new(text: &'t str) -> Self {
        Self {
            text,
            byte: 0,
            line: 0,
            column: 0,
        }
    }

    fn seek(&mut self, line: u32, column: u32) -> Option<u32> {
        let bytes = self.text.as_bytes();
        // The printer's line breaks: `\n`, `\r`, `\r\n`, LS and PS (E2 80 A8, E2 80 A9).
        while self.line < line {
            let at = self.byte
                + (bytes[self.byte..].iter()).position(|&b| matches!(b, b'\n' | b'\r' | 0xE2))?;
            self.byte = at + 1;
            match bytes[at] {
                b'\r' if bytes.get(at + 1) == Some(&b'\n') => self.byte += 1,
                0xE2 if matches!(bytes.get(at + 1..at + 3), Some([0x80, 0xA8 | 0xA9])) => {
                    self.byte += 2;
                }
                0xE2 => continue,
                _ => {}
            }
            self.line += 1;
            self.column = 0;
        }
        while self.line == line && self.column < column {
            let b = *bytes.get(self.byte)?;
            if b.is_ascii() {
                if matches!(b, b'\n' | b'\r') {
                    return None;
                }
                self.byte += 1;
                self.column += 1;
            } else {
                let c = self.text[self.byte..].chars().next()?;
                if matches!(c, '\u{2028}' | '\u{2029}') {
                    return None;
                }
                self.byte += c.len_utf8();
                self.column += c.len_utf16() as u32;
            }
        }
        ((self.line, self.column) == (line, column)).then_some(self.byte as u32)
    }
}
