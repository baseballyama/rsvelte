use unicode_id_start as unicode_identifier_start;

fn is_identifier_start(c: char) -> bool {
    c == '$' || c == '_' || unicode_identifier_start::is_id_start(c)
}

pub(super) use crate::names::is_identifier_continue;

/// The length of the identifier `s` starts with (`$` and `_` included), 0 if none.
pub(super) fn identifier_len(s: &str) -> usize {
    let mut chars = s.char_indices();
    match chars.next() {
        Some((_, c)) if is_identifier_start(c) => {}
        _ => return 0,
    }
    chars
        .find(|&(_, c)| !is_identifier_continue(c))
        .map_or(s.len(), |(i, _)| i)
}
