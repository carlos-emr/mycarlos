//! The text rules of `mycarlos-send/1` (#282) for a body, a name and the words of an upload
//! request: NFC; no control (Cc), format (Cf), line or paragraph separator (Zl, Zp), private-use
//! (Co) or surrogate (Cs) code point, except a line feed in a body; a name has no white space at
//! either end. Unassigned code points are allowed, so the answer does not depend on a Unicode
//! version.
//!
//! The ranges below are every code point of those categories in Unicode 15.0, the tables of the
//! reference (`check_text` in carlos-portal `tests/send_contract_reference.py`, run on Python 3.12),
//! made with:
//! `python3 -c "import unicodedata as u; print([c for c in range(0x110000)
//!   if u.category(chr(c)) in ('Cc','Cf','Zl','Zp','Co','Cs')])"` and merged into runs.
//! The contract names Unicode 16.0; no fixture case depends on a code point whose category changed.

/// Code point runs (inclusive) that no text may hold, except a line feed in a body.
const FORBIDDEN: &[(u32, u32)] = &[
    (0x0000, 0x001f),
    (0x007f, 0x009f),
    (0x00ad, 0x00ad),
    (0x0600, 0x0605),
    (0x061c, 0x061c),
    (0x06dd, 0x06dd),
    (0x070f, 0x070f),
    (0x0890, 0x0891),
    (0x08e2, 0x08e2),
    (0x180e, 0x180e),
    (0x200b, 0x200f),
    (0x2028, 0x202e),
    (0x2060, 0x2064),
    (0x2066, 0x206f),
    (0xd800, 0xf8ff),
    (0xfeff, 0xfeff),
    (0xfff9, 0xfffb),
    (0x110bd, 0x110bd),
    (0x110cd, 0x110cd),
    (0x13430, 0x1343f),
    (0x1bca0, 0x1bca3),
    (0x1d173, 0x1d17a),
    (0xe0001, 0xe0001),
    (0xe0020, 0xe007f),
    (0xf0000, 0xffffd),
    (0x100000, 0x10fffd),
];

fn forbidden(c: char) -> bool {
    let c = c as u32;
    FORBIDDEN
        .binary_search_by(|&(start, end)| {
            if end < c {
                std::cmp::Ordering::Less
            } else if start > c {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// "Empty" in the contract: only Unicode White_Space characters (Rust's `char::is_whitespace` is
/// that property). Python's `str.strip`, which the reference uses, also strips U+001C..U+001F; a
/// body and a name refuse those as controls first, so only the request's `need` and `why` can tell
/// the difference: there the reference says `need_empty` and this says
/// `need_forbidden_character`. Both refuse.
pub(crate) fn is_blank(text: &str) -> bool {
    text.chars().all(char::is_whitespace)
}

/// None when `text` may be shown, else the reason (`not_nfc`, `forbidden_character`,
/// `edge_white_space`).
pub(crate) fn check_text(text: &str, name: bool) -> Option<&'static str> {
    if !unicode_normalization::is_nfc(text) {
        return Some("not_nfc");
    }
    if text.chars().any(|c| !(c == '\n' && !name) && forbidden(c)) {
        return Some("forbidden_character");
    }
    if name && (text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace)) {
        return Some("edge_white_space");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runs_are_sorted_and_apart() {
        for pair in FORBIDDEN.windows(2) {
            assert!(
                pair[0].0 <= pair[0].1 && pair[0].1 + 1 < pair[1].0,
                "{pair:?}"
            );
        }
    }

    #[test]
    fn refuses_controls_formats_separators_and_private_use_but_not_unassigned() {
        for c in [
            '\u{0}',
            '\u{1c}',
            '\u{7f}',
            '\u{85}',
            '\u{ad}',
            '\u{200b}',
            '\u{200e}',
            '\u{2028}',
            '\u{2029}',
            '\u{202e}',
            '\u{2066}',
            '\u{feff}',
            '\u{e000}',
            '\u{f8ff}',
            '\u{e0001}',
            '\u{10fffd}',
        ] {
            assert_eq!(
                check_text(&format!("a{c}b"), false),
                Some("forbidden_character"),
                "{c:?}"
            );
        }
        // U+0378 is unassigned (Cn): allowed, whatever version a reader has.
        assert_eq!(check_text("a\u{378}b", false), None);
        assert_eq!(check_text("a\u{2065}b", false), None);
    }

    #[test]
    fn a_line_feed_is_allowed_in_a_body_only() {
        assert_eq!(check_text("line one\nline two", false), None);
        assert_eq!(check_text("a\nb", true), Some("forbidden_character"));
        assert_eq!(check_text("a\rb", false), Some("forbidden_character"));
    }

    #[test]
    fn needs_nfc_and_a_name_has_no_edge_white_space() {
        assert_eq!(check_text("e\u{301}", false), Some("not_nfc"));
        assert_eq!(check_text("\u{e9}", false), None);
        assert_eq!(check_text(" name", true), Some("edge_white_space"));
        assert_eq!(check_text("name\u{3000}", true), Some("edge_white_space"));
        assert_eq!(check_text(" body ", false), None);
        assert!(is_blank(" \n\u{3000}"));
        assert!(!is_blank(" x "));
    }
}
