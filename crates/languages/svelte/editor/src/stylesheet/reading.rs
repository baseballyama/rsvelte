//! How the official Svelte language server's CSS parser reads the blocks and at-rules of a sheet.

/// What the server's parser reads in a block.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Body {
    /// The sheet, or the block of an at-rule outside a style rule: rules and at-rules.
    Statements,
    /// The block of an at-rule in a style rule, or of `@scope`: declarations too.
    Nested,
    /// The block of a style rule or of a descriptor at-rule: declarations, rules, and the
    /// at-rules a style rule can hold.
    Declarations,
    /// The block of `@page`, whose at-rules are its margin boxes.
    Page,
}

/// How the server's parser reads an at-rule.
pub(crate) enum AtRule {
    /// As its name alone, which the at-rule's documentation describes, and nothing in it.
    Unknown,
    /// As a node it shows nothing over, with nothing in it read.
    Opaque,
    /// As a block of `body`, which `@media` shows before each selector in it.
    Block { body: Body, media: bool },
}

pub(crate) fn is_keyframes(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let name = ["-webkit-", "-ms-", "-moz-", "-o-"]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .unwrap_or(&name);
    name == "keyframes"
}

/// How the server's parser reads the at-rule `name` in a block it reads as `body`.
pub(crate) fn at_rule(name: &str, body: Body) -> AtRule {
    let lower = name.to_ascii_lowercase();
    // In a style rule's block, and in a block it reads as one, it reads only these.
    let in_rule = matches!(body, Body::Declarations);
    // The block of one of these holds declarations where it is in a style rule.
    let nested = if matches!(body, Body::Declarations | Body::Nested) {
        Body::Nested
    } else {
        Body::Statements
    };
    let block = |body| AtRule::Block { body, media: false };
    match lower.as_str() {
        _ if body == Body::Page => block(Body::Declarations),
        "media" => AtRule::Block {
            body: nested,
            media: true,
        },
        "supports" | "layer" | "container" | "starting-style" => block(nested),
        "scope" => block(Body::Nested),
        _ if in_rule => AtRule::Unknown,
        _ if is_keyframes(&lower) => block(Body::Declarations),
        "font-face" | "viewport" | "-ms-viewport" | "-o-viewport" | "property" => {
            block(Body::Declarations)
        }
        "page" => block(Body::Page),
        "-moz-document" => block(Body::Statements),
        // The server reads `@charset` as no at-rule.
        "import" | "namespace" | "charset" => AtRule::Opaque,
        _ => AtRule::Unknown,
    }
}
