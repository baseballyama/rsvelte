use std::borrow::Cow;

use rsvelte_svelte_semantic::compiler_syntax_tree::{ElementKind, MetadataTag};
pub(crate) use rsvelte_svelte_semantic::identifiers::sanitize_identifier;
use rsvelte_svelte_semantic::identifiers::{component_label, component_name};
use rsvelte_svelte_semantic::input::ComponentInput;

#[derive(Debug)]
pub struct OutputIdentity {
    pub name: String,
    pub stylesheet_hash: Option<String>,
    pub head_hash: Option<String>,
}

impl OutputIdentity {
    /// # Errors
    /// The configured hash function failed or returned an invalid CSS identifier.
    pub(crate) fn build_with_configuration(
        input: &ComponentInput<'_>,
        configuration: &crate::Configuration,
    ) -> Result<Self, rsvelte_plugin_interface::CallError> {
        let mut identity = Self::build(input);
        if let (Some(style), Some(function)) = (input.style, &configuration.css_hash) {
            let hash = hash_input(input, style, |input| function.call(input))?;
            if !is_valid_class_name(&hash) {
                return Err(rsvelte_plugin_interface::CallError(
                    "`cssHash` must return a valid CSS class name that does not need escaping"
                        .into(),
                ));
            }
            identity.stylesheet_hash = Some(hash);
        }
        Ok(identity)
    }

    #[must_use]
    pub fn build(input: &ComponentInput<'_>) -> Self {
        let filename = hashed_name(input.filename);
        Self {
            name: component_name(input.given),
            head_hash: input
                .compiler_syntax_tree
                .elements()
                .any(|(_, element)| element.kind == ElementKind::Metadata(Some(MetadataTag::Head)))
                .then(|| hash(&filename)),
            // A source without a name takes its hash from the stylesheet, as the official one does.
            stylesheet_hash: input.style.map(|style| {
                let key = if input.filename == crate::UNKNOWN_FILENAME {
                    style.content.text(input.source_text)
                } else {
                    &filename
                };
                format!("svelte-{}", hash(key))
            }),
        }
    }
}

/// Gives `call` what the official compiler gives a `cssHash` function for the stylesheet `style`.
pub(crate) fn hash_input<R>(
    input: &ComponentInput<'_>,
    style: &rsvelte_stylesheet_syntax::StyleSheet,
    call: impl FnOnce(crate::CssHashInput<'_>) -> R,
) -> R {
    call(crate::CssHashInput {
        // The official compiler passes the name before it makes an identifier of it.
        name: &component_label(input.given),
        filename: &hashed_name(input.filename),
        css: style.content.text(input.source_text),
    })
}

/// The name the official compiler hashes: the filename with forward slashes, whichever separator
/// the caller wrote, so that a Windows path gives the class a forward-slash one does.
fn hashed_name(filename: &str) -> Cow<'_, str> {
    if filename.contains('\\') {
        Cow::Owned(filename.replace('\\', "/"))
    } else {
        Cow::Borrowed(filename)
    }
}

/// Whether a selector can hold `value` as a class name without an escape, as svelte asks.
fn is_valid_class_name(value: &str) -> bool {
    let starts = |byte: u8| byte.is_ascii_alphabetic() || byte == b'_' || !byte.is_ascii();
    let continues = |byte: u8| starts(byte) || byte.is_ascii_digit() || byte == b'-';
    match value.as_bytes() {
        [b'-', first, rest @ ..] => {
            (starts(*first) || *first == b'-') && rest.iter().all(|&byte| continues(byte))
        }
        [first, rest @ ..] => starts(*first) && rest.iter().all(|&byte| continues(byte)),
        [] => false,
    }
}

/// Upstream `hash` (utils.js): djb2 over UTF-16 code units, right to left, base 36.
#[must_use]
fn hash(s: &str) -> String {
    let mut h: i32 = 5381;
    for character in s.chars().rev().filter(|&character| character != '\r') {
        let mut units = [0; 2];
        for &unit in character.encode_utf16(&mut units).iter().rev() {
            h = (h.wrapping_shl(5).wrapping_sub(h)) ^ i32::from(unit);
        }
    }
    to_base36(h.cast_unsigned())
}

fn to_base36(mut v: u32) -> String {
    const U32_BASE36_DIGITS: usize = 7;
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if v == 0 {
        return "0".into();
    }
    let mut buffer = [0; U32_BASE36_DIGITS];
    let mut start = buffer.len();
    while v > 0 {
        start -= 1;
        buffer[start] = DIGITS[(v % 36) as usize];
        v /= 36;
    }
    std::str::from_utf8(&buffer[start..])
        .expect("ASCII digits")
        .to_owned()
}
