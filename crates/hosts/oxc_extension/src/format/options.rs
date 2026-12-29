//! The Svelte formatter's options from the configuration oxfmt resolved for a file.

use oxfmt::oxfmtrc::{
    ArrowParensConfig, EmbeddedLanguageFormattingConfig, EndOfLineConfig, FormatConfig,
    HtmlWhitespaceSensitivityConfig, ObjectWrapConfig, OperatorPositionConfig, ProseWrapConfig,
    QuotePropsConfig, SvelteUserConfig, TrailingCommaConfig,
};
use rsvelte_svelte_format::Options;
use rsvelte_svelte_format::options::{
    ArrowParens, EmbeddedLanguageFormatting, EndOfLine, ObjectWrap, OperatorPosition, ProseWrap,
    QuoteProps, TrailingComma, WhitespaceSensitivity,
};

/// The options prettier-plugin-svelte would take from `config`, with Prettier's default for an
/// unset one. The pattern names every field, so a new option does not compile until it is decided
/// here.
#[expect(
    clippy::unneeded_field_pattern,
    reason = "`..` would let a new option through unchecked"
)]
pub(super) fn svelte(config: &FormatConfig) -> Result<Options, String> {
    let FormatConfig {
        use_tabs,
        tab_width,
        end_of_line,
        // The host takes oxfmt's resolved width, whose default is not Prettier's.
        print_width: _,
        single_quote,
        jsx_single_quote,
        quote_props,
        trailing_comma,
        semi,
        arrow_parens,
        bracket_spacing,
        bracket_same_line,
        object_wrap,
        single_attribute_per_line,
        experimental_operator_position,
        experimental_ternaries,
        embedded_language_formatting,
        prose_wrap,
        html_whitespace_sensitivity: markup_whitespace_sensitivity,
        svelte,
        // Another language's, or applied by oxfmt or through the JavaScript options.
        vue_indent_script_and_style: _,
        insert_final_newline: _,
        sort_imports: _,
        sort_package_json: _,
        sort_tailwindcss: _,
        jsdoc: _,
        astro: _,
    } = config;
    let d = Options::default();
    let mut options = Options {
        tab_width: tab_width.map_or(d.tab_width, usize::from),
        use_tabs: use_tabs.unwrap_or(d.use_tabs),
        semi: semi.unwrap_or(d.semi),
        single_quote: single_quote.unwrap_or(d.single_quote),
        jsx_single_quote: jsx_single_quote.unwrap_or(d.jsx_single_quote),
        quote_props: quote_props.map_or(d.quote_props, self::quote_props),
        trailing_comma: trailing_comma.map_or(d.trailing_comma, self::trailing_comma),
        bracket_spacing: bracket_spacing.unwrap_or(d.bracket_spacing),
        object_wrap: object_wrap.map_or(d.object_wrap, self::object_wrap),
        bracket_same_line: bracket_same_line.unwrap_or(d.bracket_same_line),
        arrow_parens: arrow_parens.map_or(d.arrow_parens, self::arrow_parens),
        markup_whitespace_sensitivity: markup_whitespace_sensitivity
            .map_or(d.markup_whitespace_sensitivity, whitespace_sensitivity),
        end_of_line: end_of_line.map_or(d.end_of_line, self::end_of_line),
        embedded_language_formatting: embedded_language_formatting
            .map_or(d.embedded_language_formatting, embedded),
        single_attribute_per_line: single_attribute_per_line.unwrap_or(d.single_attribute_per_line),
        prose_wrap: prose_wrap.map_or(d.prose_wrap, self::prose_wrap),
        experimental_ternaries: experimental_ternaries.unwrap_or(d.experimental_ternaries),
        experimental_operator_position: experimental_operator_position
            .map_or(d.experimental_operator_position, operator_position),
        ..d
    };
    if let Some(SvelteUserConfig::Object(svelte)) = svelte {
        if let Some(order) = &svelte.sort_order {
            // oxfmt's enum names each order as `svelteSortOrder` does.
            options.svelte_sort_order = serde_json::to_value(order)
                .and_then(serde_json::from_value)
                .map_err(|error| error.to_string())?;
        }
        if let Some(allow) = svelte.allow_shorthand {
            options.svelte_allow_shorthand = allow;
        }
        if let Some(indent) = svelte.indent_script_and_style {
            options.svelte_indent_script_and_style = indent;
        }
    }
    Ok(options)
}

const fn quote_props(value: QuotePropsConfig) -> QuoteProps {
    match value {
        QuotePropsConfig::AsNeeded => QuoteProps::AsNeeded,
        QuotePropsConfig::Consistent => QuoteProps::Consistent,
        QuotePropsConfig::Preserve => QuoteProps::Preserve,
    }
}

const fn trailing_comma(value: TrailingCommaConfig) -> TrailingComma {
    match value {
        TrailingCommaConfig::All => TrailingComma::All,
        TrailingCommaConfig::Es5 => TrailingComma::Es5,
        TrailingCommaConfig::None => TrailingComma::None,
    }
}

const fn object_wrap(value: ObjectWrapConfig) -> ObjectWrap {
    match value {
        ObjectWrapConfig::Preserve => ObjectWrap::Preserve,
        ObjectWrapConfig::Collapse => ObjectWrap::Collapse,
    }
}

const fn arrow_parens(value: ArrowParensConfig) -> ArrowParens {
    match value {
        ArrowParensConfig::Always => ArrowParens::Always,
        ArrowParensConfig::Avoid => ArrowParens::Avoid,
    }
}

const fn whitespace_sensitivity(value: HtmlWhitespaceSensitivityConfig) -> WhitespaceSensitivity {
    match value {
        HtmlWhitespaceSensitivityConfig::Css => WhitespaceSensitivity::Display,
        HtmlWhitespaceSensitivityConfig::Strict => WhitespaceSensitivity::Strict,
        HtmlWhitespaceSensitivityConfig::Ignore => WhitespaceSensitivity::Ignore,
    }
}

const fn end_of_line(value: EndOfLineConfig) -> EndOfLine {
    match value {
        EndOfLineConfig::Lf => EndOfLine::Lf,
        EndOfLineConfig::Crlf => EndOfLine::Crlf,
        EndOfLineConfig::Cr => EndOfLine::Cr,
    }
}

const fn embedded(value: EmbeddedLanguageFormattingConfig) -> EmbeddedLanguageFormatting {
    match value {
        EmbeddedLanguageFormattingConfig::Auto => EmbeddedLanguageFormatting::Auto,
        EmbeddedLanguageFormattingConfig::Off => EmbeddedLanguageFormatting::Off,
    }
}

const fn prose_wrap(value: ProseWrapConfig) -> ProseWrap {
    match value {
        ProseWrapConfig::Always => ProseWrap::Always,
        ProseWrapConfig::Never => ProseWrap::Never,
        ProseWrapConfig::Preserve => ProseWrap::Preserve,
    }
}

const fn operator_position(value: OperatorPositionConfig) -> OperatorPosition {
    match value {
        OperatorPositionConfig::Start => OperatorPosition::Start,
        OperatorPositionConfig::End => OperatorPosition::End,
    }
}

#[cfg(test)]
mod tests;
