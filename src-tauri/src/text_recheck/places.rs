//! Places the remover removes, read again natively (#72 part B, AI-02): a post office box and a
//! one-word Canadian city or town. Page code replaces each with a placeholder; one still standing
//! in the text means page code skipped it, and the export is refused as for a date.
//!
//! The rules mirror the page's (`deidentify.ts`: the post office box rules, `citySpans`), on the
//! folded text, with the case of the source letters read from the original (a box is "Box", "BOX"
//! or "box"; a city starts with a capital). A word the page leaves for other rules, or keeps
//! because it is a medical term, is not read here either: a given name, a title before it, a
//! short list of counties and common-word towns, and the named scales and tools. What the page
//! keeps by its own word lists (clinical, heading, status and drug words) is the page's: a range
//! the page names as kept is believed only as the native allow-list reads it
//! (`without_kept_terms`, applied by the caller).

use super::{fold, fold_to_string, is_word, Folded, Hit};
use std::collections::HashSet;
use std::sync::OnceLock;

/// Ranges of the text, in UTF-16 units, where a post office box or a city still stands.
pub(crate) fn place_hits(text: &str) -> Vec<Hit> {
    let folded = fold(text);
    let upper = upper_flags(text, &folded);
    let chars = &folded.characters;
    let mut hits = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if let Some(end) = place_at(chars, &upper, at) {
            hits.push(Hit {
                start: folded.ranges[at].0,
                end: folded.ranges[end - 1].1,
            });
            at = end;
        } else {
            at += 1;
        }
    }
    hits
}

fn place_at(chars: &[char], upper: &[bool], at: usize) -> Option<usize> {
    po_box_at(chars, at)
        .or_else(|| bare_box_at(chars, upper, at))
        .or_else(|| city_at(chars, upper, at))
}

/// For each folded character, whether the character it came from is an upper-case letter.
fn upper_flags(text: &str, folded: &Folded) -> Vec<bool> {
    let mut by_start = vec![false; text.encode_utf16().count() + 1];
    let mut at = 0usize;
    for character in text.chars() {
        by_start[at] = character.is_uppercase();
        at += character.len_utf16();
    }
    folded
        .ranges
        .iter()
        .map(|range| by_start.get(range.0 as usize).copied().unwrap_or(false))
        .collect()
}

/// The end of `word` at `at`, if the characters there are exactly it.
fn starts(chars: &[char], at: usize, word: &str) -> Option<usize> {
    let mut i = at;
    for expected in word.chars() {
        if chars.get(i) != Some(&expected) {
            return None;
        }
        i += 1;
    }
    Some(i)
}

fn optional(chars: &[char], at: usize, character: char) -> usize {
    if chars.get(at) == Some(&character) {
        at + 1
    } else {
        at
    }
}

fn digits_end(chars: &[char], at: usize) -> Option<usize> {
    let mut end = at;
    while end < chars.len() && chars[end].is_ascii_digit() {
        end += 1;
    }
    (end > at).then_some(end)
}

fn word_start(chars: &[char], at: usize) -> bool {
    at == 0 || !is_word(chars[at - 1])
}

fn not_word_after(chars: &[char], at: usize) -> bool {
    at >= chars.len() || !is_word(chars[at])
}

/// "P.O. Box 12", "PO Box 12", "P O Box 12", "Post Office Box 12", "C.P. 77", "CP 77", "Case
/// postale 77": a label and a number. The end is the end of the number.
fn po_box_at(chars: &[char], at: usize) -> Option<usize> {
    if !word_start(chars, at) {
        return None;
    }
    let label_end = starts(chars, at, "p")
        .and_then(|i| {
            let i = optional(chars, optional(chars, i, '.'), ' ');
            let i = starts(chars, i, "o")?;
            let i = optional(chars, optional(chars, i, '.'), ' ');
            starts(chars, i, "box")
        })
        .or_else(|| starts(chars, at, "post office box"))
        .or_else(|| {
            let i = optional(chars, starts(chars, at, "c")?, '.');
            let i = starts(chars, i, "p")?;
            Some(optional(chars, i, '.'))
        })
        .or_else(|| starts(chars, at, "case postale"))?;
    if chars.get(label_end) != Some(&' ') {
        return None;
    }
    let end = digits_end(chars, label_end + 1)?;
    not_word_after(chars, end).then_some(end)
}

/// A bare "Box 12" (written "Box", "BOX" or "box"): a post office box only with a town or a postal
/// code after it, "Box 12, Smalltown" or "Box 12 K1A 0B1". "Box 12 of syringes" is a box of
/// something.
fn bare_box_at(chars: &[char], upper: &[bool], at: usize) -> Option<usize> {
    if at > 0 && (chars[at - 1].is_alphanumeric() || matches!(chars[at - 1], '.' | '-')) {
        return None;
    }
    let after_word = starts(chars, at, "box")?;
    let written = (upper[at], upper[at + 1], upper[at + 2]);
    if !matches!(
        written,
        (true, false, false) | (true, true, true) | (false, false, false)
    ) {
        return None;
    }
    if chars.get(after_word) != Some(&' ') {
        return None;
    }
    let end = digits_end(chars, after_word + 1)?;
    if !not_word_after(chars, end) {
        return None;
    }
    // ", Smalltown": a comma, spaces, a capital.
    if chars.get(end) == Some(&',') {
        let mut k = end + 1;
        while matches!(chars.get(k), Some(' ' | '\t')) {
            k += 1;
        }
        if upper.get(k).copied().unwrap_or(false) && chars.get(k).is_some_and(|c| c.is_alphabetic())
        {
            return Some(end);
        }
    }
    // " K1A 0B1": spaces, then a Canadian postal code in capitals.
    let mut k = end;
    while matches!(chars.get(k), Some(' ' | '\t')) {
        k += 1;
    }
    if k > end {
        let letter = |i: usize| {
            chars.get(i).is_some_and(|c| c.is_ascii_alphabetic())
                && upper.get(i).copied().unwrap_or(false)
        };
        let digit = |i: usize| chars.get(i).is_some_and(|c| c.is_ascii_digit());
        let second = optional(chars, k + 3, ' ');
        if letter(k)
            && digit(k + 1)
            && letter(k + 2)
            && digit(second)
            && letter(second + 1)
            && digit(second + 2)
            && not_word_after(chars, second + 3)
        {
            return Some(end);
        }
    }
    None
}

// One-word municipalities that are also an English county, a common surname, a brand or a word,
// left alone as the page leaves them (Ben, 30 Nov 2026).
const CITY_EXCEPTIONS: [&str; 18] = [
    "banff", "wawa", "york", "essex", "kent", "durham", "sussex", "dover", "hudson", "lincoln",
    "clinton", "london", "victoria", "regina", "paris", "hope", "athens", "alma",
];
// Well-known communities the census list does not carry (they were amalgamated into a city).
const EXTRA_COMMUNITIES: [&str; 16] = [
    "scarborough",
    "etobicoke",
    "kanata",
    "nepean",
    "orleans",
    "dartmouth",
    "surrey",
    "sudbury",
    "rexdale",
    "thornhill",
    "woodbridge",
    "unionville",
    "agincourt",
    "downsview",
    "willowdale",
    "gloucester",
];
// A tool or a scale named for a city, kept as written (any case).
const NAMED_TOOLS: [&str; 17] = [
    "montreal cognitive assessment",
    "ottawa ankle",
    "ottawa knee",
    "ottawa foot",
    "ottawa sah",
    "ottawa copd",
    "ottawa heart failure",
    "hamilton depression",
    "hamilton anxiety",
    "hamilton rating scale",
    "edmonton symptom assessment",
    "edmonton frail",
    "edmonton obesity staging",
    "edmonton functional assessment",
    "toronto western spasmodic torticollis rating scale",
    "new orleans",
    "dartmouth college",
];
// A hyphen after a city is part of it only before a word that says where someone is from or based.
const CITY_HYPHEN_SUFFIXES: [&str; 11] = [
    "based", "area", "born", "raised", "bound", "wide", "region", "resident", "native", "centred",
    "centered",
];
// A title or a role right before a word: the name rules decide what follows, not a town list.
const TITLES: [&str; 14] = [
    "dr", "dre", "mr", "mrs", "ms", "miss", "mme", "mlle", "m", "pr", "prof", "sr", "sra", "srta",
];

/// The one-word municipalities of the census list (letters only, five letters or more), folded.
fn municipalities() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| {
        let list: serde_json::Value = serde_json::from_str(include_str!(
            "../../../src/deidentify/gazetteers/municipalities.json"
        ))
        .unwrap_or_default();
        list["names"]
            .as_array()
            .map(|names| {
                names
                    .iter()
                    .filter_map(|name| name.as_str())
                    .map(fold_to_string)
                    .filter(|name| {
                        name.chars().count() >= 5 && name.chars().all(char::is_alphabetic)
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// The given names of the four lists, folded.
fn given_names() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| {
        let mut set = HashSet::new();
        for source in [
            include_str!("../../../src/deidentify/gazetteers/given-names-en.json"),
            include_str!("../../../src/deidentify/gazetteers/given-names-fr.json"),
            include_str!("../../../src/deidentify/gazetteers/given-names-pl.json"),
            include_str!("../../../src/deidentify/gazetteers/given-names-es.json"),
        ] {
            let list: serde_json::Value = serde_json::from_str(source).unwrap_or_default();
            if let Some(names) = list["names"].as_array() {
                for name in names.iter().filter_map(|name| name.as_str()) {
                    set.insert(fold_to_string(name));
                }
            }
        }
        set
    })
}

/// The word (letters only) ending right before `at`, after spaces; empty if none.
fn word_before(chars: &[char], at: usize) -> String {
    let mut end = at;
    while end > 0 && matches!(chars[end - 1], ' ' | '\t') {
        end -= 1;
    }
    if end == at {
        return String::new();
    }
    end = if end > 0 && chars[end - 1] == '.' {
        end - 1
    } else {
        end
    };
    let start = (0..end)
        .rev()
        .take_while(|&i| chars[i].is_alphabetic())
        .last()
        .unwrap_or(end);
    chars[start..end].iter().collect()
}

/// Whether `[start, end)` stands inside a named tool or scale ("Ottawa Ankle Rules").
fn inside_named_tool(chars: &[char], start: usize, end: usize) -> bool {
    NAMED_TOOLS.iter().any(|tool| {
        let length = tool.chars().count();
        (start.saturating_sub(length)..=start).any(|from| {
            word_start(chars, from)
                && starts(chars, from, tool).is_some_and(|tool_end| {
                    tool_end >= end && chars.get(tool_end).is_none_or(|c| !c.is_alphabetic())
                })
        })
    })
}

/// A one-word municipality in title case or capitals ("Born in Mississauga", "Toronto's",
/// "Toronto-based"), or "North York" and "East York".
fn city_at(chars: &[char], upper: &[bool], at: usize) -> Option<usize> {
    if !upper[at] || !chars[at].is_alphabetic() {
        return None;
    }
    if at > 0 && (chars[at - 1].is_alphanumeric() || matches!(chars[at - 1], '\'' | '-')) {
        return None;
    }
    for phrase in ["north york", "east york"] {
        if let Some(end) = starts(chars, at, phrase) {
            if chars.get(end).is_none_or(|c| !c.is_alphanumeric()) {
                return Some(end);
            }
        }
    }
    let mut end = at;
    while end < chars.len() && chars[end].is_alphabetic() {
        end += 1;
    }
    if end - at < 5 {
        return None;
    }
    // A digit right after, or a hyphen that is not before "based", "area" and the like.
    match chars.get(end) {
        Some(c) if c.is_ascii_digit() => return None,
        Some('-') => {
            let suffix_ok = CITY_HYPHEN_SUFFIXES.iter().any(|suffix| {
                starts(chars, end + 1, suffix)
                    .is_some_and(|e| chars.get(e).is_none_or(|c| !c.is_alphabetic()))
            });
            if !suffix_ok {
                return None;
            }
        }
        _ => {}
    }
    let word: String = chars[at..end].iter().collect();
    if CITY_EXCEPTIONS.contains(&word.as_str())
        || !(EXTRA_COMMUNITIES.contains(&word.as_str()) || municipalities().contains(&word))
        || given_names().contains(&word)
        || TITLES.contains(&word_before(chars, at).as_str())
        || inside_named_tool(chars, at, end)
    {
        return None;
    }
    Some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(text: &str) -> Vec<(u32, u32)> {
        place_hits(text)
            .iter()
            .map(|hit| (hit.start, hit.end))
            .collect()
    }

    #[test]
    fn place_hits_agree_with_the_remover_on_the_shared_cases() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../src/deidentify/fixtures/place-forms.json"
        ))
        .unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let text = case["text"].as_str().unwrap();
            let expected = case["place"].as_bool().unwrap();
            assert_eq!(!place_hits(text).is_empty(), expected, "{text}");
        }
    }

    #[test]
    fn a_box_and_a_city_are_read_whole_with_utf16_ranges() {
        assert_eq!(ranges("P.O. Box 123"), vec![(0, 12)]);
        assert_eq!(ranges("Box 12, Smalltown"), vec![(0, 6)]);
        assert_eq!(ranges("Born in Mississauga."), vec![(8, 19)]);
        assert_eq!(ranges("A Toronto-based clinic."), vec![(2, 9)]);
        assert_eq!(ranges("Toronto's winters"), vec![(0, 7)]);
        assert_eq!(ranges("😀 Born in Ottawa."), vec![(11, 17)]);
        assert!(ranges("Box 12 of syringes was used.").is_empty());
        assert!(ranges("Mr. Armstrong called.").is_empty());
        assert!(ranges("Ottawa Ankle Rules negative.").is_empty());
    }
}
