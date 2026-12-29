//! How the errors of a part oxc read become the error its host reports.

use oxc_diagnostics::OxcDiagnostic;
use oxc_parser::{PartError, Token};
use oxc_span::SourceType;

use super::number::{Reading, at_shorter_number};
use super::refused_arrow::stop_before_arrow;
use super::{Part, TreeBuilder};
use crate::acorn_grammar::{
    Unsupported, lexed, non_ecmascript_whitespace, read, read_before_stopping, rejection,
};
use crate::syntax_error::{
    Heads, Locator, SyntaxError, acorn_stop, arrow_around_this, reported, syntax_error,
    typescript_eslint_at,
};

impl<'a> TreeBuilder<'a> {
    /// The first error of a part oxc read the host reports, if any; `text`, `tokens` and `part`
    /// are the part's, for what acorn reports.
    pub(super) fn check(
        &mut self,
        diagnostics: &[OxcDiagnostic],
        (text, fallback, shift): (&str, u32, u32),
        (tokens, next_token, irregular): (&[Token], Option<Token>, &[oxc_span::Span]),
        (part, source_type): (Part<'_, 'a>, SourceType),
    ) -> Result<(), SyntaxError> {
        let visit = |locator: &mut Locator| part.walk(locator);
        (self.non_ecmascript_whitespace).extend(
            irregular.iter().filter_map(|&span| {
                non_ecmascript_whitespace(text, span).map(|_| span.start + shift)
            }),
        );
        let as_acorn = self.as_acorn.is_some();
        let outside_programs = !matches!(part, Part::Program(_));
        // A program acorn never reads is a script its host keeps apart, and checks on its own.
        if as_acorn && self.unread_by_acorn && outside_programs {
            (self.unread_by_acorn_parts).push(oxc_span::Span::sized(shift, text.len() as u32));
        }
        let unrecorded = self.acorn_rejection.is_none()
            || (outside_programs && self.acorn_rejection_outside_programs.is_none());
        let heads = Heads::new(tokens, source_type.is_typescript());
        let first = (diagnostics.iter())
            .position(|error| reported(error, self.unchecked, self.as_acorn, &heads, visit))
            .map(|first| arrow_around_this(diagnostics, first, visit).unwrap_or(first));
        let stop = if as_acorn && !self.unread_by_acorn && (first.is_some() || unrecorded) {
            let mut unsupported = Unsupported::new(self.typescript_reader(source_type), tokens);
            part.walk(&mut unsupported);
            let unsupported = unsupported.first.map(|stop| stop.shifted(shift));
            // Without a diagnostic, the walk finds the literals acorn's lexer rejects.
            let read = read(
                if diagnostics.is_empty() { &[] } else { tokens },
                next_token,
            );
            let typescript = self.typescript_reader(source_type);
            let lexed = lexed(text, read, (irregular, typescript), shift);
            unsupported
                .into_iter()
                .chain(lexed)
                .min_by_key(|stop| stop.at)
        } else {
            None
        };
        if let Some(first) = first {
            // acorn may fail at the token after the part, which the parser read to end it.
            let acorn = acorn_stop(&diagnostics[first], text, (tokens, next_token), Some(visit));
            let errors = diagnostics.iter().skip(first).cloned();
            let mut error = syntax_error(errors, text, &[], fallback, shift);
            error.acorn_stops_at = acorn.map(|acorn| acorn.at + shift);
            error.acorn_head = acorn
                .and_then(|acorn| acorn.head)
                .map(|head| Box::new(head.shifted(shift)));
            let reading = match part {
                Part::Program(_) => Reading::Program(fallback),
                Part::Expression(_) => Reading::Expression(fallback),
                Part::Statement(_) => Reading::Statement(fallback),
            };
            let reported = (diagnostics, first, tokens);
            at_shorter_number(&mut error, reported, (text, shift), (reading, source_type));
            error.typescript_eslint_at =
                typescript_eslint_at(&diagnostics[first], (text, tokens), Some(visit), shift);
            // acorn throws where it stops first, before an error oxc reports later or at the same
            // place.
            return Err(match stop {
                Some(stop) if stop.at <= error.reported_at() => rejection(stop),
                _ => error,
            });
        }
        if self.acorn_rejection.is_none() {
            self.acorn_rejection = stop;
        }
        if outside_programs && self.acorn_rejection_outside_programs.is_none() {
            self.acorn_rejection_outside_programs = stop;
        }
        // Another reader of the part may throw on what this host lets pass.
        (self.unchecked_errors).extend(
            (diagnostics.iter())
                .map(|error| syntax_error([error.clone()], text, tokens, fallback, shift)),
        );
        Ok(())
    }

    /// The error of an expression or a statement of the document oxc cannot read, or where acorn
    /// stops before an arrow it does not take.
    #[cold]
    pub(super) fn fatal_part(
        &self,
        error: PartError<'_>,
        text: &str,
        (reading, source_type): (Reading, SourceType),
    ) -> SyntaxError {
        let (Reading::Expression(start) | Reading::Statement(start) | Reading::Program(start)) =
            reading;
        let stop = (self.as_acorn.is_some())
            .then(|| stop_before_arrow(text, &error.tokens, (reading, source_type)))
            .flatten();
        let mut error = self.fatal(error, (text, start, 0), source_type);
        if let Some(stop) = stop {
            error.acorn_stops_at = Some(stop.at);
            error.acorn_head = stop.head.map(Box::new);
        }
        error
    }

    /// The error of a part oxc cannot read, or where acorn stops before it at whitespace
    /// ECMAScript does not allow.
    #[cold]
    pub(super) fn fatal(
        &mut self,
        error: PartError<'_>,
        (text, fallback, shift): (&str, u32, u32),
        source_type: SourceType,
    ) -> SyntaxError {
        // A host that keeps the comments read before the failure takes them from here.
        self.refused_comments.clear();
        self.refused_comments.extend_from_slice(&error.comments);
        let stop = (self.as_acorn.is_some())
            .then(|| {
                let read = read_before_stopping(text, &error.tokens, &error.diagnostics);
                let typescript = self.typescript_reader(source_type);
                lexed(
                    text,
                    read,
                    (&error.irregular_whitespaces, typescript),
                    shift,
                )
            })
            .flatten();
        let syntax_error = syntax_error(error.diagnostics, text, &error.tokens, fallback, shift);
        match stop {
            Some(stop) if stop.at <= syntax_error.reported_at() => rejection(stop),
            _ => syntax_error,
        }
    }
}
