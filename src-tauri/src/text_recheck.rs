//! The native re-check before an anonymized text is written (#72 part B,
//! threat model AI-02). Page code holds the text and runs the remover; this
//! module refuses, and never edits. It refuses text that still holds a code
//! point the cleaning drops or replaces (one pinned table, shared with page
//! code: `unicode_cleaning_table`), and text in which one of the vault's own
//! identifiers still stands: a profile's or a person's name, whole or by its
//! parts, in any order and case, with accents and look-alike letters folded
//! as the remover folds them; a profile's birth date in the forms the
//! remover reads; and the patient's name and birth date from the document's
//! delivery manifest. Ranges come back in UTF-16 units, which page code
//! counts in.

use crate::unicode_cleaning_table::{REMOVED, REPLACED};
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// A range of the text, in UTF-16 units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Hit {
    pub(crate) start: u32,
    pub(crate) end: u32,
}

fn in_ranges(table: &[(u32, u32)], code_point: u32) -> bool {
    table
        .binary_search_by(|&(start, end)| {
            if code_point < start {
                std::cmp::Ordering::Greater
            } else if code_point > end {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// Runs of code points the cleaning would drop or replace, still in the
/// text: a page that skipped the cleaning, or a payload.
pub(crate) fn forbidden_ranges(text: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut at = 0u32;
    let mut run: Option<Hit> = None;
    for character in text.chars() {
        let length = character.len_utf16() as u32;
        let code_point = character as u32;
        if in_ranges(REMOVED, code_point) || in_ranges(REPLACED, code_point) {
            run = Some(match run {
                Some(hit) => Hit {
                    start: hit.start,
                    end: at + length,
                },
                None => Hit {
                    start: at,
                    end: at + length,
                },
            });
        } else if let Some(hit) = run.take() {
            hits.push(hit);
        }
        at += length;
    }
    if let Some(hit) = run {
        hits.push(hit);
    }
    hits
}

// Format characters (Cf) outside the dropped table, folded away for matching.
const FORMAT: &[(u32, u32)] = &[
    (0x0600, 0x0605),
    (0x06dd, 0x06dd),
    (0x070f, 0x070f),
    (0x0890, 0x0891),
    (0x08e2, 0x08e2),
    (0xfff9, 0xfffb),
    (0x110bd, 0x110bd),
    (0x110cd, 0x110cd),
    (0x13430, 0x1343f),
];

/// Letters that `matchingCopy` in page code folds the same way.
fn direct_fold(character: char) -> Option<&'static str> {
    Some(match character {
        // Hyphen look-alikes PDFs write in dates and ranges, as in page code.
        '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}' | '\u{2212}' => "-",
        // The typographic apostrophes a word processor writes for "'" (as in page code).
        '\u{2019}' | '\u{2018}' | '\u{02bc}' => "'",
        'ł' | 'Ł' => "l",
        'ø' | 'Ø' => "o",
        'đ' | 'Đ' => "d",
        'ß' | 'ẞ' => "ss",
        'æ' | 'Æ' => "ae",
        'œ' | 'Œ' => "oe",
        'ı' => "i",
        'ħ' | 'Ħ' => "h",
        'ŧ' | 'Ŧ' => "t",
        'а' | 'А' | 'α' | 'Α' => "a",
        'е' | 'Е' | 'ҽ' | 'Ε' => "e",
        'о' | 'О' | 'ο' | 'Ο' => "o",
        'р' | 'Р' | 'ρ' | 'Ρ' => "p",
        'с' | 'С' => "c",
        'х' | 'Х' | 'Χ' => "x",
        'у' | 'Υ' => "y",
        'і' | 'І' | 'ι' | 'Ι' => "i",
        'ѕ' | 'Ѕ' => "s",
        'ј' | 'Ј' => "j",
        'һ' | 'Н' | 'Η' => "h",
        'ԁ' => "d",
        'ԛ' => "q",
        'ѡ' => "w",
        'В' | 'Β' => "b",
        'К' | 'κ' | 'Κ' => "k",
        'М' | 'Μ' => "m",
        'Т' | 'τ' | 'Τ' => "t",
        'ν' => "v",
        'υ' => "u",
        'Ζ' => "z",
        'Ν' => "n",
        _ => return None,
    })
}

/// The text folded for matching: lower case, compatibility forms, no
/// accents, look-alikes as Latin letters, no format characters. Each folded
/// character carries the UTF-16 range of the character it came from.
struct Folded {
    characters: Vec<char>,
    ranges: Vec<(u32, u32)>,
}

fn fold(text: &str) -> Folded {
    let mut folded = Folded {
        characters: Vec::with_capacity(text.len()),
        ranges: Vec::with_capacity(text.len()),
    };
    let mut at = 0u32;
    let mut piece = String::new();
    for character in text.chars() {
        let length = character.len_utf16() as u32;
        let range = (at, at + length);
        at += length;
        piece.clear();
        if character.is_ascii() {
            piece.push(character.to_ascii_lowercase());
        } else {
            for compatible in character.nfkc() {
                if let Some(direct) = direct_fold(compatible) {
                    piece.push_str(direct);
                    continue;
                }
                for base in compatible.nfd() {
                    if is_combining_mark(base)
                        || in_ranges(REMOVED, base as u32)
                        || in_ranges(FORMAT, base as u32)
                    {
                        continue;
                    }
                    piece.extend(base.to_lowercase());
                }
            }
        }
        for folded_character in piece.chars() {
            folded.characters.push(folded_character);
            folded.ranges.push(range);
        }
    }
    folded
}

fn fold_to_string(value: &str) -> String {
    fold(value).characters.into_iter().collect()
}

const PARTICLES: &[&str] = &[
    "de", "du", "des", "la", "le", "les", "van", "von", "der", "den", "ter", "ten", "bin", "ibn",
    "al", "el", "da", "dos", "das", "di", "del", "della", "degli",
];
// The remover's ordinary and relationship words, which it never removes on
// their own; the re-check must not demand more than the remover takes.
const NOT_ALONE: &[&str] = &[
    "major",
    "iris",
    "mark",
    "may",
    "grace",
    "brown",
    "rose",
    "will",
    "hope",
    "faith",
    "joy",
    "june",
    "april",
    "august",
    "bill",
    "pat",
    "dawn",
    "summer",
    "river",
    "white",
    "black",
    "green",
    "young",
    "king",
    "page",
    "rich",
    "guy",
    "ray",
    "lane",
    "dale",
    "glen",
    "art",
    "frank",
    "sunny",
    "claire",
    "blanc",
    "petit",
    "grand",
    "roy",
    "pierre",
    "me",
    "mom",
    "mum",
    "dad",
    "mother",
    "father",
    "son",
    "daughter",
    "wife",
    "husband",
    "spouse",
    "partner",
    "brother",
    "sister",
    "grandma",
    "grandpa",
    "nana",
    "papa",
    "baby",
    "moi",
    "maman",
    "mere",
    "pere",
    "fils",
    "fille",
    "conjoint",
    "conjointe",
];

fn is_han(character: char) -> bool {
    matches!(character as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x323af)
}

/// The forms of a name that must not stand in the text: the whole name in
/// either order and surname first, and each part alone (three letters or
/// more; a run of two or more characters of a Han name).
fn name_forms(name: &str) -> Vec<Vec<char>> {
    let folded = fold_to_string(name);
    let parts: Vec<String> = folded
        .split(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’' || c == '-'))
        .map(|part| part.trim_matches(|c| c == '\'' || c == '’' || c == '-'))
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    let mut forms: Vec<String> = Vec::new();
    let mut words: Vec<String> = Vec::new();
    for part in &parts {
        for piece in std::iter::once(part.as_str())
            .chain(part.split('-'))
            .chain(std::iter::once(
                part.trim_start_matches("d'").trim_start_matches("d’"),
            ))
        {
            let piece = piece.trim_matches(|c| c == '\'' || c == '’' || c == '-');
            if piece.is_empty() {
                continue;
            }
            if piece.chars().any(is_han) {
                let characters: Vec<char> = piece.chars().collect();
                for from in 0..characters.len() {
                    for to in from + 2..=characters.len() {
                        words.push(characters[from..to].iter().collect());
                    }
                }
                continue;
            }
            if piece.chars().count() >= 3
                && !PARTICLES.contains(&piece)
                && !NOT_ALONE.contains(&piece)
            {
                words.push(piece.to_owned());
            }
        }
    }
    if parts.len() > 1 || !words.is_empty() {
        forms.push(parts.join(" "));
    }
    if parts.len() > 1 {
        let last = parts[parts.len() - 1].clone();
        let rest = parts[..parts.len() - 1].join(" ");
        forms.push(format!("{last}, {rest}"));
        forms.push(format!("{last} {rest}"));
        let mut reversed = parts.clone();
        reversed.reverse();
        forms.push(reversed.join(" "));
    }
    forms.extend(words);
    forms.sort();
    forms.dedup();
    forms
        .into_iter()
        .map(|form| form.chars().collect())
        .collect()
}

const MONTHS_EN: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const MONTHS_FR: [&str; 12] = [
    "janvier",
    "fevrier",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "aout",
    "septembre",
    "octobre",
    "novembre",
    "decembre",
];
const MONTHS_FR_SHORT: [&str; 12] = [
    "janv.", "fevr.", "mars", "avr.", "mai", "juin", "juil.", "aout", "sept.", "oct.", "nov.",
    "dec.",
];

/// The written forms of a birth date "1961-04-17" the remover reads.
fn date_forms(iso: &str) -> Vec<Vec<char>> {
    let mut parts = iso.split('-');
    let (Some(year), Some(month), Some(day), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Vec::new();
    };
    let (Ok(y), Ok(m), Ok(d)) = (
        year.parse::<u32>(),
        month.parse::<usize>(),
        day.parse::<u32>(),
    ) else {
        return Vec::new();
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Vec::new();
    }
    let yy = y % 100;
    let mut forms = vec![
        format!("{y}-{m:02}-{d:02}"),
        format!("{y}/{m:02}/{d:02}"),
        format!("{y}/{m}/{d}"),
        format!("{d:02}/{m:02}/{y}"),
        format!("{d}/{m}/{y}"),
        format!("{m:02}/{d:02}/{y}"),
        format!("{m}/{d}/{y}"),
        format!("{d:02}.{m:02}.{y}"),
        format!("{d}.{m}.{y}"),
        format!("{m:02}.{d:02}.{y}"),
        format!("{d:02}/{m:02}/{yy:02}"),
        format!("{d}/{m}/{yy:02}"),
        format!("{m:02}/{d:02}/{yy:02}"),
        format!("{m}/{d}/{yy:02}"),
    ];
    let en = MONTHS_EN[m - 1];
    let en_short = &en[..3];
    let fr = MONTHS_FR[m - 1];
    let fr_short = MONTHS_FR_SHORT[m - 1];
    for month_word in [en, en_short, "sept"] {
        if month_word == "sept" && m != 9 {
            continue;
        }
        forms.push(format!("{d} {month_word} {y}"));
        forms.push(format!("{d}-{month_word}-{y}"));
        forms.push(format!("{month_word} {d}, {y}"));
        forms.push(format!("{month_word}. {d}, {y}"));
        forms.push(format!("{month_word} {d} {y}"));
        forms.push(format!("{y}-{month_word}-{d:02}"));
        forms.push(format!("{y}-{month_word}-{d}"));
    }
    // A Polish record writes the month in Roman numerals; the vault's own birth date is looked for
    // in them with or without the "r." after the year (a date of anyone else needs it).
    const ROMAN: [&str; 12] = [
        "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii",
    ];
    let roman = ROMAN[m - 1];
    forms.push(format!("{d} {roman} {y}"));
    forms.push(format!("{d:02} {roman} {y}"));
    forms.push(format!("{d}.{roman}.{y}"));
    forms.push(format!("{d:02}.{roman}.{y}"));
    forms.push(format!("{d}. {roman}. {y}"));
    for month_word in [fr, fr_short] {
        forms.push(format!("{d} {month_word} {y}"));
        forms.push(format!("{d}-{month_word}-{y}"));
        if d == 1 {
            forms.push(format!("1er {month_word} {y}"));
        }
    }
    // Spanish, Portuguese and Polish month words, as the remover reads them (`MONTHS_OTHER`), with
    // the "de" and "del" it skips between the day, the month and the year: "17 de abril de 1961",
    // "17 abril 1961", "17 kwietnia 1961". The patient's own birth date must be refused in every
    // language the app is shown in.
    for months in MONTHS_OTHER.iter() {
        let word = months[m - 1];
        if word.is_empty() {
            continue;
        }
        forms.push(format!("{d}-{word}-{y}"));
        for before_month in ["", "de "] {
            for before_year in ["", "de ", "del "] {
                forms.push(format!("{d} {before_month}{word} {before_year}{y}"));
            }
        }
    }
    forms.sort();
    forms.dedup();
    forms
        .into_iter()
        .map(|form| form.chars().collect())
        .collect()
}

fn is_word_character(character: char) -> bool {
    character.is_alphanumeric()
}

/// Where `needle` stands in the folded text as a whole word (Han needles
/// anywhere), as ranges of the original text.
fn find_all(folded: &Folded, needle: &[char], hits: &mut Vec<Hit>) {
    if needle.is_empty() || needle.len() > folded.characters.len() {
        return;
    }
    let han = needle.iter().any(|&c| is_han(c));
    let text = &folded.characters;
    let mut at = 0;
    while at + needle.len() <= text.len() {
        if text[at..at + needle.len()] == *needle {
            let before_ok = han || at == 0 || !is_word_character(text[at - 1]);
            let after = at + needle.len();
            let after_ok = han || after == text.len() || !is_word_character(text[after]);
            if before_ok && after_ok {
                hits.push(Hit {
                    start: folded.ranges[at].0,
                    end: folded.ranges[after - 1].1,
                });
                at = after;
                continue;
            }
        }
        at += 1;
    }
}

// ------------------------------------------------------------ real dates
//
// The remover sends no date: each becomes a placeholder (#72, AI-01). This
// refuses a text in which a date the remover reads still stands. It reads the
// same forms, in the same order, as the page code's `DATE_FORMS` in
// `deidentify.ts`; `fixtures/date-forms.json` holds cases both sides must
// agree on, and a test on each side runs them.

// Spanish, Portuguese and Polish months, folded (no accents). Polish is in the genitive, as a date
// writes it ("14 maja 2026"), and the nominative.
const MONTHS_OTHER: [[&str; 12]; 5] = [
    [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ],
    [
        "janeiro",
        "fevereiro",
        "marco",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ],
    [
        "stycznia",
        "lutego",
        "marca",
        "kwietnia",
        "maja",
        "czerwca",
        "lipca",
        "sierpnia",
        "wrzesnia",
        "pazdziernika",
        "listopada",
        "grudnia",
    ],
    [
        "styczen",
        "luty",
        "marzec",
        "kwiecien",
        "maj",
        "czerwiec",
        "lipiec",
        "sierpien",
        "wrzesien",
        "pazdziernik",
        "listopad",
        "grudzien",
    ],
    ["", "", "", "", "", "", "", "", "setiembre", "", "", ""],
];

fn month_number(word: &str) -> Option<u32> {
    for months in MONTHS_OTHER.iter() {
        for (index, other) in months.iter().enumerate() {
            if !other.is_empty() && word == *other {
                return Some(index as u32 + 1);
            }
        }
    }
    // English in full and by its first three letters ("may" is whole), "sept",
    // and French in full and by the short forms, all folded (no accents).
    for (index, english) in MONTHS_EN.iter().enumerate() {
        let number = index as u32 + 1;
        if word == *english || (english.len() > 3 && word == &english[..3]) {
            return Some(number);
        }
    }
    if word == "sept" {
        return Some(9);
    }
    for (index, french) in MONTHS_FR.iter().enumerate() {
        if word == *french {
            return Some(index as u32 + 1);
        }
    }
    for (index, short) in MONTHS_FR_SHORT.iter().enumerate() {
        if word == short.trim_end_matches('.') {
            return Some(index as u32 + 1);
        }
    }
    None
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn calendar_day(year: u32, month: u32, day: u32) -> bool {
    if !(1..=12).contains(&month) || day < 1 {
        return false;
    }
    let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let days = match month {
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    day <= days
}

/// Reads up to `max` digits at `at` (at least `min`): the value and the end.
fn digits(text: &[char], at: usize, min: usize, max: usize) -> Option<(u32, usize)> {
    let mut end = at;
    let mut value = 0u32;
    while end < text.len() && end - at < max && text[end].is_ascii_digit() {
        value = value * 10 + text[end].to_digit(10)?;
        end += 1;
    }
    (end - at >= min).then_some((value, end))
}

/// Four digits not followed by a word character.
fn year_at(text: &[char], at: usize) -> Option<(u32, usize)> {
    let (year, end) = digits(text, at, 4, 4)?;
    (end == text.len() || !is_word(text[end])).then_some((year, end))
}

/// A month word (and its full stop, if any) at `at`: the number and the end.
fn month_at(text: &[char], at: usize) -> Option<(u32, usize)> {
    let mut end = at;
    while end < text.len() && text[end].is_alphabetic() {
        end += 1;
    }
    if end == at {
        return None;
    }
    let word: String = text[at..end].iter().collect();
    let month = month_number(&word)?;
    if end < text.len() && text[end] == '.' {
        end += 1;
    }
    Some((month, end))
}

/// Spanish, Portuguese and Polish short months, folded. Read only in a date with a number on each
/// side ("17-abr-1961", "17 de set. de 1961", "17 kwi 1961"): alone, "ago", "set", "dic", "out"
/// or "sie" are ordinary words, so `month_at` does not know them.
fn short_month_at(text: &[char], at: usize) -> Option<(u32, usize)> {
    const SHORT: [[&str; 12]; 3] = [
        [
            "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
        ],
        [
            "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
        ],
        [
            "sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paz", "lis", "gru",
        ],
    ];
    let mut end = at;
    while end < text.len() && text[end].is_alphabetic() {
        end += 1;
    }
    let word: String = text[at..end].iter().collect();
    let month = if word == "set" {
        9
    } else {
        SHORT
            .iter()
            .find_map(|months| months.iter().position(|short| *short == word))? as u32
            + 1
    };
    if end < text.len() && text[end] == '.' {
        end += 1;
    }
    Some((month, end))
}

/// A month for a date with a number on each side: the full word, or a short one.
fn month_between_numbers_at(text: &[char], at: usize) -> Option<(u32, usize, bool)> {
    match month_at(text, at) {
        Some((month, end)) => Some((month, end, true)),
        None => short_month_at(text, at).map(|(month, end)| (month, end, false)),
    }
}

fn skip(text: &[char], mut at: usize, allowed: &[char]) -> usize {
    while at < text.len() && allowed.contains(&text[at]) {
        at += 1;
    }
    at
}

fn numeric_date(a: u32, b: u32, year: u32) -> bool {
    // Either part over 12 settles it; both 12 or under and different cannot
    // be told apart and are a date all the same (the remover gives it a plain
    // placeholder). Otherwise the day-first reading is checked.
    if a <= 12 && b <= 12 && a != b {
        return true;
    }
    let (day, month) = if a > 12 || b <= 12 { (a, b) } else { (b, a) };
    calendar_day(year, month, day)
}

/// The cue words a year alone follows, folded.
const YEAR_CUES: [&str; 25] = [
    "born",
    "b.",
    "yob",
    "yob:",
    "year of birth",
    "year of birth:",
    "birth year",
    "birth year:",
    "in",
    "since",
    "from",
    "until",
    "till",
    "by",
    "during",
    "before",
    "after",
    "en",
    "depuis",
    "des",
    "avant",
    "apres",
    "jusqu'en",
    "jusqu\u{2019}en",
    "vers",
];

fn after_date_label(text: &[char], at: usize) -> bool {
    // "Date: ", "Visit date: ", "dated ", "Collected:" and the like, on this line.
    let mut end = at;
    while end > 0 && (text[end - 1] == ' ' || text[end - 1] == '\t') {
        end -= 1;
    }
    let line_start = text[..end]
        .iter()
        .rposition(|&c| c == '\n')
        .map_or(0, |i| i + 1);
    let before: String = text[line_start..end].iter().collect();
    if let Some(label) = before.strip_suffix(':') {
        for word in [
            "collected",
            "received",
            "reported",
            "admitted",
            "discharged",
            "signed",
        ] {
            if label.trim_end_matches([' ', '\t']).ends_with(word) {
                return true;
            }
        }
        // "date" then up to 30 characters that are not a colon.
        let mut from = 0;
        while let Some(found) = label[from..].find("date") {
            let position = from + found;
            let tail = &label[position + 4..];
            let separated = label[..position]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphabetic());
            let next_ok = tail.chars().next().is_none_or(|c| !c.is_alphabetic());
            if separated && next_ok && tail.chars().count() <= 30 && !tail.contains(':') {
                return true;
            }
            from = position + 4;
        }
        false
    } else {
        before.ends_with("dated")
            && !before
                .strip_suffix("dated")
                .and_then(|rest| rest.chars().next_back())
                .is_some_and(|c| c.is_alphabetic())
    }
}

/// An English ordinal suffix (or the French "er") after a day number: the end after it.
fn ordinal(text: &[char], at: usize) -> usize {
    for suffix in ["er", "st", "nd", "rd", "th"] {
        let suffix: Vec<char> = suffix.chars().collect();
        if text[at..].starts_with(&suffix) {
            return at + 2;
        }
    }
    // 1º, 1.º and 1ª fold to 1o, 1.o and 1a; the degree sign 1° stays.
    for suffix in [".o", "o", "a", "°"] {
        let suffix: Vec<char> = suffix.chars().collect();
        if text[at..].starts_with(&suffix) {
            return at + suffix.len();
        }
    }
    at
}

/// The end of a day written 1 or 2 digits long with its ordinal: (day, end).
fn day_at(text: &[char], at: usize) -> Option<(u32, usize)> {
    let (day, end) = digits(text, at, 1, 2)?;
    Some((day, ordinal(text, end)))
}

/// The days of the month in words, longest first where one is the start of another.
const ORDINAL_WORDS: [(&str, u32); 31] = [
    ("twenty-second", 22),
    ("twenty-seventh", 27),
    ("twenty-eighth", 28),
    ("twenty-fourth", 24),
    ("twenty-fifth", 25),
    ("twenty-sixth", 26),
    ("twenty-third", 23),
    ("twenty-first", 21),
    ("twenty-ninth", 29),
    ("thirty-first", 31),
    ("seventeenth", 17),
    ("eighteenth", 18),
    ("nineteenth", 19),
    ("thirteenth", 13),
    ("fourteenth", 14),
    ("fifteenth", 15),
    ("sixteenth", 16),
    ("eleventh", 11),
    ("seventh", 7),
    ("twelfth", 12),
    ("twentieth", 20),
    ("thirtieth", 30),
    ("second", 2),
    ("fourth", 4),
    ("eighth", 8),
    ("tenth", 10),
    ("third", 3),
    ("fifth", 5),
    ("sixth", 6),
    ("ninth", 9),
    ("first", 1),
];

/// A day of the month in words ("eighth", "twenty-first", "twenty first") at `at`, not followed
/// by a letter: the day and the end.
fn ordinal_word_at(text: &[char], at: usize) -> Option<(u32, usize)> {
    'words: for (word, day) in ORDINAL_WORDS {
        let mut i = at;
        for expected in word.chars() {
            let found = *text.get(i)?;
            let same = found == expected || (expected == '-' && found == ' ');
            if !same {
                continue 'words;
            }
            i += 1;
        }
        if i < text.len() && text[i].is_alphabetic() {
            continue;
        }
        return Some((day, i));
    }
    None
}

/// A year after one or more spaces (and a comma before them), for a date written with its day in
/// words: the end of the year, if the day is on the calendar.
fn year_after_spaces(text: &[char], from: usize, month: u32, day: u32) -> Option<usize> {
    let mut at = from;
    if text.get(at) == Some(&',') {
        at += 1;
    }
    let spaced = skip(text, at, &[' ']);
    if spaced == at {
        return None;
    }
    let (year, end) = year_at(text, spaced)?;
    calendar_day(year, month, day).then_some(end)
}

/// The days of one month listed with commas, "and" or "&", then the year: "Oct 8, 12 and 15,
/// 2026". `from` is the end of the first day. At least two days, each on the calendar.
fn day_list_end(text: &[char], month: u32, first: u32, from: usize) -> Option<usize> {
    let mut days = vec![first];
    let mut at = from;
    loop {
        let after_separator = if text.get(at) == Some(&',') {
            skip(text, at + 1, &[' '])
        } else if text[at..].starts_with(&[' ', 'a', 'n', 'd', ' ']) {
            skip(text, at + 5, &[' '])
        } else {
            let spaced = skip(text, at, &[' ']);
            if text.get(spaced) == Some(&'&') {
                skip(text, spaced + 1, &[' '])
            } else if text[at..].starts_with(&[' '])
                && text[spaced..].starts_with(&['a', 'n', 'd', ' '])
            {
                skip(text, spaced + 4, &[' '])
            } else {
                break;
            }
        };
        let Some((day, end)) = digits(text, after_separator, 1, 2) else {
            break;
        };
        if end < text.len() && text[end].is_ascii_digit() {
            break;
        }
        days.push(day);
        at = end;
        for suffix in ["st", "nd", "rd", "th"] {
            let suffix: Vec<char> = suffix.chars().collect();
            if text[at..].starts_with(&suffix) {
                at += 2;
                break;
            }
        }
    }
    if days.len() < 2 {
        return None;
    }
    if text.get(at) == Some(&',') {
        at += 1;
    }
    let spaced = skip(text, at, &[' ']);
    if spaced == at {
        return None;
    }
    let (year, end) = year_at(text, spaced)?;
    days.iter()
        .all(|&day| calendar_day(year, month, day))
        .then_some(end)
}

/// A two-digit year after an apostrophe, straight or curly ("'61"): the year and the end.
fn apostrophe_year_at(text: &[char], at: usize) -> Option<(u32, usize)> {
    if !matches!(text.get(at), Some('\'' | '\u{2019}' | '\u{2018}')) {
        return None;
    }
    let (year, end) = digits(text, at + 1, 2, 2)?;
    not_word_after(text, end).then_some((year, end))
}

/// Dose and measurement units that end a number: "5-2000 mL", "6/2020 mmol", "Vit b. 2000 IU".
/// Units of two letters or more only: a letter ("m", "g", "u"), "x", "%" or "/" after a date is
/// no unit ("Patient b. 1961 M", "Seen 10/2026 g"), and a date left in the text is the worse mistake.
/// Not the units that are also clinical abbreviations ("mm", "fl", "ng", "pg", "ug", "cm"): this text
/// is case-folded, so "Dx 03/2026 MM", "Seen 10/2026 NG tube" or "Born 1961 FL" would read as units
/// and the date would stay. A measured range ("5-2000 mm") over-redacted is the lesser mistake.
const DOSE_UNITS: [&str; 17] = [
    "mg", "mcg", "µg", "μg", "kg", "ml", "dl", "mmol", "umol", "µmol", "μmol", "meq", "iu", "unit",
    "units", "bpm", "mmhg",
];

/// Whether a dose or measurement unit (a whole word of two letters or more) follows `end`, after
/// spaces or tabs.
fn dose_unit_follows(text: &[char], end: usize) -> bool {
    let at = skip(text, end, &[' ', '\t']);
    match text.get(at) {
        Some(c) if c.is_alphabetic() => {
            let word_end = (at..text.len())
                .find(|&i| !text[i].is_alphabetic())
                .unwrap_or(text.len());
            let word: String = text[at..word_end].iter().collect();
            DOSE_UNITS.contains(&word.as_str())
        }
        _ => false,
    }
}

/// Whether a pronoun that takes a verb ("he", "she", "they", "we", "you", "i") is the word before
/// `at`. Not "it", "who" or "that": "Since that May third, 2020 visit" and "The patient who May
/// third 2020 came in" are dates, and a date left in the text is the worse mistake.
fn pronoun_before(text: &[char], at: usize) -> bool {
    ["he", "she", "they", "we", "you", "i"].contains(&word_before(text, at).as_str())
}

/// The word (letters only) just before `at`, after any spaces; empty if none.
fn word_before(text: &[char], at: usize) -> String {
    let end = skip_back(text, at);
    let start = (0..end)
        .rev()
        .take_while(|&i| text[i].is_alphabetic())
        .last()
        .unwrap_or(end);
    text[start..end].iter().collect()
}

/// The position after the last non-space character before `at`.
fn skip_back(text: &[char], at: usize) -> usize {
    let mut end = at;
    while end > 0 && text[end - 1] == ' ' {
        end -= 1;
    }
    end
}

/// Whether a code word stands just before `at` ("ICD 2020/12", "version 2020-10"), after spaces,
/// full stops or hyphens.
fn code_word_before(text: &[char], at: usize) -> bool {
    let mut end = at;
    while end > 0 && matches!(text[end - 1], ' ' | '\t' | '.' | '-') {
        end -= 1;
    }
    let start = (0..end)
        .rev()
        .take_while(|&i| text[i].is_alphabetic())
        .last()
        .unwrap_or(end);
    let word: String = text[start..end].iter().collect();
    [
        "icd", "cpt", "drg", "snomed", "version", "ver", "rev", "release", "build",
    ]
    .contains(&word.as_str())
}

/// What may follow a month and a year written with a slash or hyphen ("10/2026"): not another
/// digit, not "/12" or "-12" or ".5" (a longer number), and not a dose unit; and no code word
/// before the date (`start` is where the month begins).
fn month_year_end_ok(text: &[char], start: usize, end: usize) -> bool {
    if dose_unit_follows(text, end) || code_word_before(text, start) {
        return false;
    }
    match text.get(end) {
        None => true,
        Some(c) if c.is_ascii_digit() => false,
        Some('/' | '-' | '.') => !text.get(end + 1).is_some_and(|c| c.is_ascii_digit()),
        Some(_) => true,
    }
}

fn not_word_after(text: &[char], at: usize) -> bool {
    at == text.len() || !is_word(text[at])
}

/// The end of an ISO date's day: not followed by a word character, but "T" and a digit
/// (a timestamp) may follow, and the time stays out of the date.
fn iso_end_ok(text: &[char], at: usize) -> bool {
    not_word_after(text, at)
        || (text[at] == 't' && at + 1 < text.len() && text[at + 1].is_ascii_digit())
}

/// A Chinese date: 2026年5月14日, 2026年5月 (a month and year) or 5月14日 (no year).
fn zh_date_at(text: &[char], at: usize) -> Option<usize> {
    let (first, i) = digits(text, at, 1, 4)?;
    let after_space = |from: usize| {
        if text.get(from) == Some(&' ') {
            from + 1
        } else {
            from
        }
    };
    if i - at == 4 && text.get(i) == Some(&'年') {
        let (month, k) = digits(text, after_space(i + 1), 1, 2)?;
        if text.get(k) != Some(&'月') || !(1..=12).contains(&month) {
            return None;
        }
        if let Some((day, e)) = digits(text, after_space(k + 1), 1, 2) {
            if text.get(e) == Some(&'日') {
                return calendar_day(first, month, day).then_some(e + 1);
            }
        }
        return Some(k + 1);
    }
    // 112年3月3日 (Taiwan, no 民國: three digits count from 1911) and 61年4月17日 (two digits:
    // either era, so read as in a leap year). Not after 民國, which `zh_roc_date_at` reads.
    if matches!(i - at, 2 | 3)
        && text.get(i) == Some(&'年')
        && !(at > 0 && matches!(text[at - 1], '民' | '國' | '国'))
    {
        let (month, k) = digits(text, after_space(i + 1), 1, 2)?;
        if text.get(k) != Some(&'月') {
            return None;
        }
        let (day, e) = digits(text, after_space(k + 1), 1, 2)?;
        if text.get(e) != Some(&'日') {
            return None;
        }
        let year = if i - at == 3 { 1911 + first } else { 2000 };
        return calendar_day(year, month, day).then_some(e + 1);
    }
    if i - at <= 2 && text.get(i) == Some(&'月') {
        let (day, e) = digits(text, after_space(i + 1), 1, 2)?;
        if text.get(e) == Some(&'日') {
            return calendar_day(2000, first, day).then_some(e + 1);
        }
    }
    None
}

/// After the day of a month-first date: a comma, or " de" / " del" (abril 17 de 1961); the
/// position before the space that precedes the year.
fn comma_or_year_joiner(text: &[char], at: usize) -> usize {
    if text.get(at) == Some(&',') {
        return at + 1;
    }
    for joiner in [&[' ', 'd', 'e', 'l', ' '][..], &[' ', 'd', 'e', ' '][..]] {
        if text[at..].starts_with(joiner) {
            return at + joiner.len() - 1;
        }
    }
    at
}

/// A Polish date with the month in Roman numerals: 17.IV.1961, 17. IV. 1961 or 17 IV 1961. A single
/// letter (I, V, X), which could be a word, counts only between full stops.
fn roman_month_date_at(text: &[char], at: usize) -> Option<usize> {
    const MONTHS: [&str; 12] = [
        "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii",
    ];
    let (day, i) = digits(text, at, 1, 2)?;
    let dotted = text.get(i) == Some(&'.');
    if !dotted && text.get(i) != Some(&' ') {
        return None;
    }
    let start = if dotted {
        skip_one_space(text, i + 1)
    } else {
        skip(text, i, &[' '])
    };
    let mut end = start;
    while end < text.len() && matches!(text[end], 'i' | 'v' | 'x') {
        end += 1;
    }
    let word: String = text[start..end].iter().collect();
    let month = MONTHS.iter().position(|roman| *roman == word)? as u32 + 1;
    let year_start = if dotted && text.get(end) == Some(&'.') {
        skip_one_space(text, end + 1)
    } else if !dotted && word.len() >= 2 && text.get(end) == Some(&' ') {
        skip(text, end, &[' '])
    } else {
        return None;
    };
    let (year, year_end) = year_at(text, year_start)?;
    if !calendar_day(year, month, day) {
        return None;
    }
    // Spaced, it is a date only with the Polish "r." or "roku" after the year: "Give 5 IV 2000 mL"
    // and "Stage 3 II 2020" are not dates. Between full stops it needs no cue.
    if !dotted {
        let cue = skip_one_space(text, year_end);
        let word_ends = |len: usize| text.get(cue + len).is_none_or(|c| !c.is_alphabetic());
        let has_cue = (text[cue..].starts_with(&['r', '.']) && word_ends(2))
            || (text[cue..].starts_with(&['r', 'o', 'k', 'u']) && word_ends(4));
        if !has_cue {
            return None;
        }
    }
    Some(year_end)
}

/// A space, if there is one, and the position after it.
fn skip_one_space(text: &[char], from: usize) -> usize {
    if text.get(from) == Some(&' ') {
        from + 1
    } else {
        from
    }
}

const ZH_DIGITS: &str = "〇零一二三四五六七八九";

fn zh_digit_value(character: char) -> Option<u32> {
    ZH_DIGITS
        .chars()
        .position(|digit| digit == character)
        .map(|index| if index < 2 { 0 } else { index as u32 - 1 })
}

/// A Chinese numeral read by place value: 十七 is 17, 二十 is 20, 一百一十二 is 112.
fn zh_count(run: &[char]) -> u32 {
    let (mut total, mut current) = (0, 0);
    for &character in run {
        match character {
            '百' => {
                total += current.max(1) * 100;
                current = 0;
            }
            '十' => {
                total += current.max(1) * 10;
                current = 0;
            }
            other => current = zh_digit_value(other).unwrap_or(0),
        }
    }
    total + current
}

/// The run of characters from `allowed` that starts at `at`, up to `max` long: its end.
fn zh_run(text: &[char], at: usize, allowed: &str, max: usize) -> usize {
    let mut end = at;
    while end < text.len() && end - at < max && allowed.contains(text[end]) {
        end += 1;
    }
    end
}

/// A date with the Republic of China year (民國50年4月17日, 民國 112 年 3 月 3 日), or written in
/// Chinese numerals (一九六一年四月十七日, 二〇二三年三月三日, 民國五十年四月十七日).
fn zh_word_date_at(text: &[char], at: usize) -> Option<usize> {
    let numerals = "一二三四五六七八九十";
    // The year, the position of the 年 after it, and whether the year and the rest are ASCII digits.
    let (year, i, ascii) = if text[at] == '民' {
        if !matches!(text.get(at + 1), Some('國' | '国')) {
            return None;
        }
        let start = skip_one_space(text, at + 2);
        if let Some((roc, end)) = digits(text, start, 1, 3) {
            (1911 + roc, skip_one_space(text, end), true)
        } else {
            let end = zh_run(text, start, &format!("{ZH_DIGITS}十百"), 5);
            if end == start {
                return None;
            }
            (1911 + zh_count(&text[start..end]), end, false)
        }
    } else {
        // Four numerals, not after another one.
        let end = zh_run(text, at, ZH_DIGITS, 4);
        if end - at != 4 || (at > 0 && ZH_DIGITS.contains(text[at - 1])) {
            return None;
        }
        let year = text[at..end]
            .iter()
            .try_fold(0, |value, &digit| Some(value * 10 + zh_digit_value(digit)?))?;
        (year, end, false)
    };
    if text.get(i) != Some(&'年') {
        return None;
    }
    if ascii {
        // 年, 月 and 日, each with an optional space before it and after it.
        let (month, k) = digits(text, skip_one_space(text, i + 1), 1, 2)?;
        let k = skip_one_space(text, k);
        if text.get(k) != Some(&'月') {
            return None;
        }
        let (day, e) = digits(text, skip_one_space(text, k + 1), 1, 2)?;
        let e = skip_one_space(text, e);
        if text.get(e) != Some(&'日') {
            return None;
        }
        return calendar_day(year, month, day).then_some(e + 1);
    }
    let start = skip_one_space(text, i + 1);
    let end = zh_run(text, start, numerals, 3);
    if end == start || text.get(end) != Some(&'月') {
        return None;
    }
    let month = zh_count(&text[start..end]);
    let start = skip_one_space(text, end + 1);
    let end = zh_run(text, start, numerals, 3);
    if end == start || text.get(end) != Some(&'日') {
        return None;
    }
    calendar_day(year, month, zh_count(&text[start..end])).then_some(end + 1)
}

/// The end of a date that starts at `at`, if one does.
fn date_at(text: &[char], at: usize) -> Option<usize> {
    let first = text[at];
    let before = if at == 0 { None } else { Some(text[at - 1]) };
    if (first == '民' || ZH_DIGITS.contains(first)) && before.is_none_or(|c| !c.is_ascii_digit()) {
        if let Some(end) = zh_word_date_at(text, at) {
            return Some(end);
        }
    }
    if first.is_ascii_digit() && before.is_none_or(|c| !c.is_ascii_digit() && c != '年') {
        if let Some(end) = zh_date_at(text, at) {
            return Some(end);
        }
    }
    if first.is_ascii_digit() && before.is_none_or(|c| !is_word(c)) {
        if let Some((a, i)) = digits(text, at, 1, 4) {
            if i - at == 4 {
                // 2026-10-08 (and a timestamp), 2026/10/08, 2026-Oct-08, 2026.10.08
                if i < text.len() && text[i] == '-' {
                    if let Some((m, j)) = digits(text, i + 1, 2, 2) {
                        if j < text.len() && text[j] == '-' {
                            if let Some((d, k)) = digits(text, j + 1, 2, 2) {
                                if iso_end_ok(text, k) && calendar_day(a, m, d) {
                                    return Some(k);
                                }
                            }
                        }
                    }
                    if let Some((m, j, _)) = month_between_numbers_at(text, i + 1) {
                        if j < text.len() && text[j] == '-' {
                            if let Some((d, k)) = digits(text, j + 1, 1, 2) {
                                if not_word_after(text, k) && calendar_day(a, m, d) {
                                    return Some(k);
                                }
                            }
                        }
                    }
                }
                for separator in ['/', '.'] {
                    if i < text.len() && text[i] == separator {
                        if let Some((m, j)) = digits(text, i + 1, 1, 2) {
                            if j < text.len() && text[j] == separator {
                                if let Some((d, k)) = digits(text, j + 1, 1, 2) {
                                    if not_word_after(text, k) && calendar_day(a, m, d) {
                                        return Some(k);
                                    }
                                }
                            }
                        }
                    }
                }
                // 2026Oct08: a year, a month word and a day with nothing between
                if let Some((m, j)) = month_at(text, i) {
                    if let Some((d, k)) = digits(text, j, 1, 2) {
                        if not_word_after(text, k) && calendar_day(a, m, d) {
                            return Some(k);
                        }
                    }
                }
                // 2026-10, 2026/10: a year and a month
                if (1900..=2099).contains(&a)
                    && before.is_none_or(|c| !matches!(c, '/' | '.' | '-'))
                    && i < text.len()
                    && (text[i] == '/' || text[i] == '-')
                {
                    if let Some((m, j)) = digits(text, i + 1, 2, 2) {
                        if (1..=12).contains(&m) && month_year_end_ok(text, at, j) {
                            return Some(j);
                        }
                    }
                }
            }
        }
        // 20261008, and 20261008074500: eight digits that read as a day; a time may follow
        if before.is_none_or(|c| !is_word(c)) {
            if let Some((_, end)) = digits(text, at, 8, 8) {
                let year = digits(text, at, 4, 4).map(|(y, _)| y).unwrap_or(0);
                let month = digits(text, at + 4, 2, 2).map(|(m, _)| m).unwrap_or(0);
                let day = digits(text, at + 6, 2, 2).map(|(d, _)| d).unwrap_or(0);
                let rest = text[end..]
                    .iter()
                    .take_while(|c| c.is_ascii_digit())
                    .count();
                if (1900..=2099).contains(&year)
                    && (rest == 0 || rest == 4 || rest == 6)
                    && calendar_day(year, month, day)
                {
                    return Some(end);
                }
            }
        }
        // 08Oct2026: a day, a month word and a year with nothing between
        if let Some((glued_day, de)) = digits(text, at, 1, 2) {
            if de < text.len() && text[de].is_alphabetic() {
                if let Some((month, k)) = month_at(text, de) {
                    if let Some((year, end)) = year_at(text, k) {
                        if calendar_day(year, month, glued_day) {
                            return Some(end);
                        }
                    }
                }
            }
            // 10/2026, 5-2026: a month and a year (not the ratio "1/2000")
            if de < text.len()
                && !(de - at == 1
                    && glued_day == 1
                    && text[de] == '/'
                    && text[de + 1..].starts_with(&['2', '0', '0', '0'])
                    && !text.get(de + 5).is_some_and(|c| c.is_ascii_digit()))
                && (text[de] == '/' || text[de] == '-')
                && (1..=12).contains(&glued_day)
                && before.is_none_or(|c| !matches!(c, '/' | '.' | '-'))
            {
                if let Some((year, end)) = digits(text, de + 1, 4, 4) {
                    if (1900..=2099).contains(&year) && month_year_end_ok(text, at, end) {
                        return Some(end);
                    }
                }
            }
        }
        if let Some(end) = roman_month_date_at(text, at) {
            return Some(end);
        }
        if let Some((day, i)) = day_at(text, at) {
            // 8 October 2026, 17-Apr-1961, 1er mars 1958, 8th of October 2026
            let mut j = i;
            // " of ", " de " and " do " (a joiner is a whole word: " déc." is a month)
            if text[j..].starts_with(&[' ', 'o', 'f', ' '])
                || text[j..].starts_with(&[' ', 'd', 'e', ' '])
                || text[j..].starts_with(&[' ', 'd', 'o', ' '])
            {
                j += 3;
            }
            if j < text.len() && (text[j] == ' ' || text[j] == '-') {
                if let Some((month, k, full_month)) = month_between_numbers_at(text, j + 1) {
                    let mut after = skip(text, k, &[' ', ',', '-']);
                    // 14 de mayo de 2026, 14 de maio de 2026: "de" or "del" before the year
                    if after > k {
                        for joiner in [&['d', 'e', 'l', ' '][..], &['d', 'e', ' '][..]] {
                            if text[after..].starts_with(joiner) {
                                after += joiner.len();
                                break;
                            }
                        }
                    }
                    if let Some((year, end)) = year_at(text, after) {
                        if calendar_day(year, month, day) {
                            return Some(end);
                        }
                    }
                    // 8-Oct-26 (hyphens only), 17 Apr '61
                    if text[j] == '-' && k < text.len() && text[k] == '-' {
                        if let Some((yy, end)) = digits(text, k + 1, 2, 2) {
                            if (end == text.len() || (!is_word(text[end]) && text[end] != '-'))
                                && calendar_day(2000 + yy, month, day)
                            {
                                return Some(end);
                            }
                        }
                    }
                    if let Some((yy, end)) = apostrophe_year_at(text, after) {
                        if calendar_day(2000 + yy, month, day) {
                            return Some(end);
                        }
                    }
                    // 8 October, le 8 octobre: no year (not the lower-case word "may"). When a
                    // year follows, the with-year form decided (and an impossible day is no date).
                    if year_at(text, after).is_none()
                        && full_month
                        && (k >= text.len() || !text[k].is_alphanumeric())
                        && month != 5
                        && calendar_day(2000, month, day)
                        && j < text.len()
                        && text[j] == ' '
                    {
                        return Some(k);
                    }
                }
            }
            // 08/10/2026, 10.08.2026 or 08-10-2026
            let i = digits(text, at, 1, 2).map(|(_, e)| e)?;
            let is_separator = |c: char| c == '/' || c == '.' || c == '-';
            if i < text.len() && is_separator(text[i]) {
                if let Some((b, j)) = digits(text, i + 1, 1, 2) {
                    if j < text.len() && is_separator(text[j]) {
                        if let Some((year, end)) = year_at(text, j + 1) {
                            if numeric_date(day, b, year) {
                                return Some(end);
                            }
                        }
                        // 08/10/26, slashes only, after a date label
                        if text[i] == '/' && text[j] == '/' {
                            if let Some((yy, end)) = digits(text, j + 1, 2, 2) {
                                if (end == text.len() || !is_word(text[end]))
                                    && after_date_label(text, at)
                                    && numeric_date(day, b, 2000 + yy)
                                {
                                    return Some(end);
                                }
                            }
                        }
                    }
                }
            }
        }
        return None;
    }
    if first.is_alphabetic() && before.is_none_or(|c| !c.is_alphabetic()) {
        // the eighth of October 2026, twenty-first of March, 2026
        if let Some((day, e)) = ordinal_word_at(text, at) {
            if text[e..].starts_with(&[' ', 'o', 'f', ' ']) {
                if let Some((month, i)) = month_at(text, e + 4) {
                    if let Some(end) = year_after_spaces(text, i, month, day) {
                        return Some(end);
                    }
                }
            }
        }
        if let Some((month, i)) = month_at(text, at) {
            // Oct-08-2026, Oct/08/2026
            if i < text.len() && (text[i] == '-' || text[i] == '/') {
                if let Some((day, j)) = digits(text, i + 1, 1, 2) {
                    if j < text.len() && (text[j] == '-' || text[j] == '/') {
                        if let Some((year, end)) = year_at(text, j + 1) {
                            if calendar_day(year, month, day) {
                                return Some(end);
                            }
                        }
                    }
                }
            }
            // October eighth, 2026 and October the eighth 2026
            if i < text.len() && text[i] == ' ' {
                let mut w = skip(text, i, &[' ']);
                if text[w..].starts_with(&['t', 'h', 'e', ' ']) {
                    w += 4;
                }
                if let Some((day, e)) = ordinal_word_at(text, w) {
                    // "He may third 2020": "may" after a pronoun is a verb.
                    if let Some(end) = year_after_spaces(text, e, month, day) {
                        if !(month == 5 && pronoun_before(text, at)) {
                            return Some(end);
                        }
                    }
                }
            }
            // October 8, 2026 and Oct. 8th 2026
            if i < text.len() && text[i] == ' ' {
                if let Some((day, j)) = digits(text, i + 1, 1, 2) {
                    let mut k = ordinal(text, j);
                    let day_end = k;
                    // Oct 8, 12 and 15, 2026: the days of one month in one year
                    if let Some(end) = day_list_end(text, month, day, day_end) {
                        return Some(end);
                    }
                    // Apr 17th '61, Oct. 8, '26
                    {
                        let mut y = day_end;
                        if y < text.len() && text[y] == ',' {
                            y += 1;
                        }
                        y = skip(text, y, &[' ']);
                        if let Some((yy, end)) = apostrophe_year_at(text, y) {
                            if calendar_day(2000 + yy, month, day) {
                                return Some(end);
                            }
                        }
                    }
                    // October 8, 2026 and abril 17 de 1961 (or "del")
                    k = comma_or_year_joiner(text, k);
                    if k < text.len() && text[k] == ' ' {
                        if let Some((year, end)) = year_at(text, k + 1) {
                            if calendar_day(year, month, day) {
                                return Some(end);
                            }
                        }
                    }
                    // Oct 8, Oct 8th: no year (not the lower-case word "may"). When a year
                    // follows, the with-year form decided.
                    let year_follows = {
                        let y = comma_or_year_joiner(text, day_end);
                        y < text.len() && text[y] == ' ' && year_at(text, y + 1).is_some()
                    };
                    if !year_follows
                        && month != 5
                        && calendar_day(2000, month, day)
                        && !before.is_some_and(|c| c.is_ascii_digit())
                        && (day_end >= text.len() || !text[day_end].is_alphanumeric())
                    {
                        return Some(day_end);
                    }
                }
            }
            // October 2026: not after a digit or a digit and a space or hyphen
            let after_digit = before.is_some_and(|c| c.is_ascii_digit())
                || (at >= 2
                    && (text[at - 1] == ' ' || text[at - 1] == '-')
                    && text[at - 2].is_ascii_digit());
            if !after_digit {
                let mut k = i;
                while k < text.len() && matches!(text[k], ' ' | ',' | '/' | '-') {
                    k += 1;
                }
                // April '61
                if k > i {
                    if let Some((_, end)) = apostrophe_year_at(text, k) {
                        return Some(end);
                    }
                }
                // mayo de 2026
                if k > i {
                    for joiner in [&['d', 'e', 'l', ' '][..], &['d', 'e', ' '][..]] {
                        if text[k..].starts_with(joiner) {
                            k += joiner.len();
                            break;
                        }
                    }
                }
                if k > i {
                    if let Some((_, end)) = year_at(text, k) {
                        return Some(end);
                    }
                }
            }
        }
        // A year alone after a cue: "in 2019", "depuis 2019"
        for cue in YEAR_CUES {
            let is_b_dot = cue == "b.";
            let cue: Vec<char> = cue.chars().collect();
            // "Vit b. 2000": the vitamin, not a birth.
            if is_b_dot && word_before(text, at) == "vit" {
                continue;
            }
            if text[at..].starts_with(&cue) {
                let mut k = at + cue.len();
                let spaced = k;
                while k < text.len() && (text[k] == ' ' || text[k] == '\t') {
                    k += 1;
                }
                if k > spaced && k + 4 <= text.len() {
                    let century = (text[k] == '1' && text[k + 1] == '9')
                        || (text[k] == '2' && text[k + 1] == '0');
                    if century {
                        if let Some((_, end)) = year_at(text, k) {
                            // Not "Vit b. 2000 IU": a year before a dose unit is a quantity.
                            if !dose_unit_follows(text, end) {
                                return Some(end);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// The dates still standing in `text`, as ranges of it: a whole date, a month
/// and year, or a year after a cue word, in the forms the remover reads.
pub(crate) fn date_hits(text: &str) -> Vec<Hit> {
    let folded = fold(text);
    let characters = &folded.characters;
    let mut hits = Vec::new();
    let mut at = 0;
    while at < characters.len() {
        if let Some(end) = date_at(characters, at) {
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

/// The vault's identifiers still standing in `text`, as ranges of it.
pub(crate) fn identifier_hits(text: &str, names: &[String], birth_dates: &[String]) -> Vec<Hit> {
    let folded = fold(text);
    let mut hits = Vec::new();
    for name in names {
        for form in name_forms(name) {
            find_all(&folded, &form, &mut hits);
        }
    }
    for date in birth_dates {
        for form in date_forms(date) {
            find_all(&folded, &form, &mut hits);
        }
    }
    hits.sort_by_key(|hit| (hit.start, hit.end));
    // Overlapping hits become one range.
    let mut merged: Vec<Hit> = Vec::new();
    for hit in hits {
        match merged.last_mut() {
            Some(last) if hit.start <= last.end => last.end = last.end.max(hit.end),
            _ => merged.push(hit),
        }
    }
    merged
}

// ---------------------------------------------------------------------------------------------
// Medical terms the patient chose to keep (#366). The page names the ranges of the text it kept
// ("Graves' disease"); the native side believes a range only when its own folded text is one of
// the allow-list's phrases (its own compiled copy of `src/deidentify/eponymAllowList.json`), and
// then spares only a hit that is exactly one of that phrase's name words. Never a free claim.
// ---------------------------------------------------------------------------------------------

/// The most kept ranges a save or copy may name, and the longest one in UTF-16 units.
pub(crate) const MAX_KEPT_RANGES: usize = 200;
const MAX_KEPT_UNITS: u32 = 120;

struct EponymEntry {
    tokens: Vec<String>,
    forms: Vec<String>,
}

fn guard_key(value: &str) -> String {
    fold_to_string(value)
        .chars()
        .map(|c| {
            if matches!(c, '’' | '‘' | '`' | '´') {
                '\''
            } else {
                c
            }
        })
        .collect()
}

fn eponym_entries() -> &'static [EponymEntry] {
    static ENTRIES: std::sync::OnceLock<Vec<EponymEntry>> = std::sync::OnceLock::new();
    ENTRIES.get_or_init(|| {
        let list: serde_json::Value =
            serde_json::from_str(include_str!("../../src/deidentify/eponymAllowList.json"))
                .unwrap_or_default();
        let keys = |value: &serde_json::Value| -> Vec<String> {
            value
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(guard_key))
                        .collect()
                })
                .unwrap_or_default()
        };
        list["eponyms"]
            .as_array()
            .map(|entries| {
                entries
                    .iter()
                    .map(|entry| EponymEntry {
                        tokens: keys(&entry["tokens"]),
                        forms: keys(&entry["forms"]),
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// The name words a phrase of the allow-list stands for: each token whole and each of its words,
/// as the page's guard reads them. Empty when the phrase is not on the list.
fn name_words_of(phrase: &str) -> Vec<String> {
    let mut words = Vec::new();
    for entry in eponym_entries() {
        if !entry.forms.iter().any(|form| form == phrase) {
            continue;
        }
        for token in &entry.tokens {
            words.push(token.clone());
            words.extend(
                token
                    .split(|c: char| c.is_whitespace() || c == '-')
                    .filter(|word| word.chars().count() >= 3)
                    .map(str::to_owned),
            );
        }
    }
    words
}

/// One word, with or without a possessive ending: "graves'", "holter", "basedow-graves".
fn is_lone_possessive(phrase: &str) -> bool {
    let body = phrase
        .strip_suffix("'s")
        .or_else(|| phrase.strip_suffix('\''))
        .unwrap_or(phrase);
    !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_alphabetic() || is_combining_mark(c) || c == '-')
}

fn utf16_slice(units: &[u16], start: u32, end: u32) -> Option<String> {
    let (start, end) = (start as usize, end as usize);
    if start >= end || end > units.len() {
        return None;
    }
    String::from_utf16(&units[start..end]).ok()
}

/// `hits` without those the patient kept as a medical term: a hit is dropped only when it lies
/// inside a `kept` range whose text is, as the native allow-list folds it, a phrase on the list,
/// and the hit's own text is one of that phrase's name words. Everything else stays a hit.
pub(crate) fn without_kept_terms(text: &str, hits: Vec<Hit>, kept: &[Hit]) -> Vec<Hit> {
    if kept.is_empty() || kept.len() > MAX_KEPT_RANGES || hits.is_empty() {
        return hits;
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    // A range that is only a name, or a name and its possessive ("Graves'", "Holter"), is no
    // medical phrase: it is a person's name or relation, and is never believed (the page's rule).
    let accepted: Vec<(Hit, Vec<String>)> = kept
        .iter()
        .filter(|range| range.end > range.start && range.end - range.start <= MAX_KEPT_UNITS)
        .filter_map(|range| {
            let phrase = guard_key(&utf16_slice(&units, range.start, range.end)?);
            if is_lone_possessive(&phrase) {
                return None;
            }
            let words = name_words_of(&phrase);
            (!words.is_empty()).then_some((*range, words))
        })
        .collect();
    hits.into_iter()
        .filter(|hit| {
            let spared = accepted.iter().any(|(range, words)| {
                hit.start >= range.start
                    && hit.end <= range.end
                    && utf16_slice(&units, hit.start, hit.end)
                        .is_some_and(|word| words.contains(&guard_key(&word)))
            });
            !spared
        })
        .collect()
}

#[cfg(test)]
mod refusal_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(hits: &[Hit]) -> Vec<(u32, u32)> {
        hits.iter().map(|hit| (hit.start, hit.end)).collect()
    }

    // The look-alikes page code folds to Latin letters (`matchingCopy`): each one, as a vault name
    // written with them must be found as the name written with Latin letters. This table is a copy
    // of the Rust arms, so it pins them and does not by itself catch the page's list drifting from
    // them (that would take a shared fixture read by both sides, as `date-forms.json` is).
    #[test]
    fn every_look_alike_folds_to_the_latin_letters_page_code_folds_it_to() {
        let table: &[(&str, &str)] = &[
            ("\u{2010}\u{2011}\u{2012}\u{2013}\u{2212}", "-"),
            ("łŁ", "l"),
            ("øØ", "o"),
            ("đĐ", "d"),
            ("ßẞ", "ss"),
            ("æÆ", "ae"),
            ("œŒ", "oe"),
            ("ı", "i"),
            ("ħĦ", "h"),
            ("ŧŦ", "t"),
            ("\u{2019}\u{2018}\u{02bc}", "'"),
            ("аАαΑ", "a"),
            ("еЕҽΕ", "e"),
            ("оОοΟ", "o"),
            ("рРρΡ", "p"),
            ("сС", "c"),
            ("хХΧ", "x"),
            ("уΥ", "y"),
            ("іІιΙ", "i"),
            ("ѕЅ", "s"),
            ("јЈ", "j"),
            ("һНΗ", "h"),
            ("ԁ", "d"),
            ("ԛ", "q"),
            ("ѡ", "w"),
            ("ВΒ", "b"),
            ("КκΚ", "k"),
            ("МΜ", "m"),
            ("ТτΤ", "t"),
            ("ν", "v"),
            ("υ", "u"),
            ("Ζ", "z"),
            ("Ν", "n"),
        ];
        for (look_alikes, latin) in table {
            for character in look_alikes.chars() {
                assert_eq!(
                    direct_fold(character),
                    Some(*latin),
                    "U+{:04X}",
                    character as u32
                );
            }
        }
        // A plain letter, a digit and a letter this fold has no rule for are left to the caller.
        for character in ['a', 'Z', '7', 'é', 'д'] {
            assert_eq!(direct_fold(character), None, "{character}");
        }
    }

    #[test]
    fn refuses_code_points_the_cleaning_drops_or_replaces() {
        let text = "ok\u{200b}\u{ad}x\u{e000}\u{10ffff}y\u{e0041}";
        assert_eq!(
            ranges(&forbidden_ranges(text)),
            vec![(2, 4), (5, 8), (9, 11)]
        );
        assert!(forbidden_ranges("plain \u{fffd} text ≥ 10⁹/L").is_empty());
    }

    #[test]
    fn finds_a_vault_name_whole_by_parts_in_any_order_and_case() {
        let names = vec!["Renée Côté".to_owned(), "Avery Example".to_owned()];
        let text = "COTE, Renee; cоté (look-alike o); Example Avery; avery; Cot; example.";
        let hits = identifier_hits(text, &names, &[]);
        let found: Vec<&str> = hits
            .iter()
            .map(|hit| {
                let units: Vec<u16> = text.encode_utf16().collect();
                String::from_utf16(&units[hit.start as usize..hit.end as usize]).unwrap()
            })
            .map(|s| Box::leak(s.into_boxed_str()) as &str)
            .collect();
        assert_eq!(
            found,
            vec!["COTE, Renee", "cоté", "Example Avery", "avery", "example"]
        );
    }

    #[test]
    fn a_name_with_an_apostrophe_is_found_whatever_apostrophe_the_text_or_the_vault_has() {
        // Straight in the vault, curly (or the modifier letter) in the text, and the reverse.
        for (vault, text) in [
            ("Jean O'Brien", "Seen: O\u{2019}Brien."),
            ("Jean O'Brien", "Seen: O\u{2018}Brien."),
            ("Jean O'Brien", "Seen: O\u{02bc}Brien."),
            ("Jean O\u{2019}Brien", "Seen: O'Brien."),
            ("Jean O\u{2019}Brien", "Seen: O\u{2019}Brien, Jean."),
        ] {
            let hits = identifier_hits(text, &[vault.to_owned()], &[]);
            assert!(!hits.is_empty(), "{vault} in {text}");
        }
        // Another surname is no hit.
        assert!(
            identifier_hits("Seen: O\u{2019}Neil.", &["Jean O'Brien".to_owned()], &[]).is_empty()
        );
    }

    #[test]
    fn leaves_short_parts_common_words_and_relationship_words_alone() {
        let names = vec![
            "Jo Major".to_owned(),
            "Mom".to_owned(),
            "Pat Graves".to_owned(),
        ];
        assert!(identifier_hits("Jo, Mom and the major issue.", &names, &[]).is_empty());
        // A whole name still counts, and so does a part that is a disease.
        assert_eq!(identifier_hits("Jo Major came.", &names, &[]).len(), 1);
        assert_eq!(identifier_hits("Graves disease", &names, &[]).len(), 1);
    }

    #[test]
    fn finds_a_birth_date_in_the_forms_the_remover_reads() {
        let dates = vec!["1961-04-17".to_owned()];
        for text in [
            "DOB 1961-04-17",
            "17/04/1961",
            "04/17/61",
            "17 April 1961",
            "Apr. 17, 1961",
            "17-Apr-1961",
            "le 17 avril 1961",
            "2026-04-17 is not it",
        ] {
            let hits = identifier_hits(text, &[], &dates);
            assert_eq!(hits.len(), usize::from(!text.ends_with("not it")), "{text}");
        }
        assert!(identifier_hits("117/04/1961", &[], &dates).is_empty());
    }

    #[test]
    fn finds_a_han_name_inside_running_text() {
        let names = vec!["王小明".to_owned()];
        let hits = identifier_hits("他的妻子王小明陪同；小明在场。", &names, &[]);
        assert_eq!(ranges(&hits), vec![(4, 7), (10, 12)]);
    }

    #[test]
    fn reports_utf16_ranges_past_a_supplementary_character() {
        let names = vec!["Avery".to_owned()];
        let hits = identifier_hits("😀 Avery", &names, &[]);
        assert_eq!(ranges(&hits), vec![(3, 8)]);
    }

    #[test]
    fn date_hits_agree_with_the_remover_on_the_shared_cases() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../src/deidentify/fixtures/date-forms.json"
        ))
        .unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let text = case["text"].as_str().unwrap();
            let expected = case["date"].as_bool().unwrap();
            assert_eq!(!date_hits(text).is_empty(), expected, "{text}");
        }
    }

    #[test]
    fn a_chinese_or_japanese_date_is_read_whole_and_one_that_cannot_be_is_not() {
        // Year, month and day; a space after a unit character is allowed; a month alone; a day
        // with no year (read as in a leap year, so 29 February stands).
        assert_eq!(ranges(&date_hits("2026年10月8日")), vec![(0, 10)]);
        assert_eq!(ranges(&date_hits("2026年 10月 8日")), vec![(0, 12)]);
        assert_eq!(ranges(&date_hits("2026年10月")), vec![(0, 8)]);
        assert_eq!(ranges(&date_hits("10月8日")), vec![(0, 5)]);
        assert_eq!(ranges(&date_hits("2月29日")), vec![(0, 5)]);
        // No such month, or no such day.
        assert!(date_hits("2026年13月8日").is_empty());
        assert!(date_hits("2026年2月30日").is_empty());
        assert!(date_hits("2月30日").is_empty());
    }

    #[test]
    fn short_months_roman_months_and_taiwan_or_numeral_dates_are_read_whole() {
        // Spanish, Portuguese and Polish short months, with a number on each side.
        assert_eq!(ranges(&date_hits("17-abr-1961")), vec![(0, 11)]);
        assert_eq!(ranges(&date_hits("17 de set. de 1961")), vec![(0, 18)]);
        assert_eq!(ranges(&date_hits("17 kwi 1961")), vec![(0, 11)]);
        // Never alone, or with a day and no year: "ago" and "dic" are ordinary words.
        assert!(date_hits("hace 17 ago y 20 dic").is_empty());
        // Month first, with "de" or "del" before the year: the year goes with the date.
        assert_eq!(ranges(&date_hits("abril 17 de 1961")), vec![(0, 16)]);
        assert_eq!(ranges(&date_hits("abril 17 del 1961")), vec![(0, 17)]);
        // Polish Roman-numeral months; a lone I, V or X is a letter, not a month, without full stops.
        assert_eq!(ranges(&date_hits("17.IV.1961")), vec![(0, 10)]);
        assert_eq!(ranges(&date_hits("17. IV. 1961")), vec![(0, 12)]);
        // Spaced, a Roman month is a date only with "r." or "roku" after the year.
        assert_eq!(ranges(&date_hits("17 IV 1961 r.")), vec![(0, 10)]);
        assert_eq!(ranges(&date_hits("17 IV 1961 roku")), vec![(0, 10)]);
        assert!(date_hits("17 IV 1961").is_empty());
        assert!(date_hits("Give 5 IV 2000 mL.").is_empty());
        assert!(date_hits("Stage 3 II 2020.").is_empty());
        assert!(date_hits("5 V 2020 r.").is_empty());
        // An identifier that holds one is not a date: a word character before it.
        assert!(date_hits("AB17.IV.1961").is_empty());
        assert!(date_hits("ID_17.IV.1961").is_empty());
        assert!(date_hits("5 V 2020").is_empty());
        assert_eq!(ranges(&date_hits("5.V.2020")), vec![(0, 8)]);
        // Republic of China years, with or without 民國, and Chinese numerals.
        assert_eq!(ranges(&date_hits("民國50年4月17日")), vec![(0, 10)]);
        assert_eq!(ranges(&date_hits("民國 112 年 3 月 3 日")), vec![(0, 16)]);
        assert_eq!(ranges(&date_hits("112年3月3日")), vec![(0, 8)]);
        assert_eq!(ranges(&date_hits("一九六一年四月十七日")), vec![(0, 10)]);
        assert_eq!(ranges(&date_hits("二〇二三年三月三日")), vec![(0, 9)]);
        assert_eq!(ranges(&date_hits("民國五十年四月十七日")), vec![(0, 10)]);
        // No such month or day.
        assert!(date_hits("民國50年13月17日").is_empty());
        assert!(date_hits("一九六一年二月三十日").is_empty());
    }

    #[test]
    fn a_birth_date_is_looked_for_in_each_written_form_the_remover_reads() {
        let forms = |iso: &str| -> Vec<String> {
            date_forms(iso)
                .into_iter()
                .map(|form| form.into_iter().collect())
                .collect()
        };
        let april = forms("1961-04-17");
        for expected in [
            "1961-04-17",
            "17/4/1961",
            "04/17/61",
            "17 april 1961",
            "17 apr 1961",
            "17 avril 1961",
            "17-avr.-1961",
            "april 17, 1961",
            // The Roman month of a Polish record, with no "r." needed for the vault's own date.
            "17 iv 1961",
            "17.iv.1961",
            "17. iv. 1961",
        ] {
            assert!(april.iter().any(|form| form == expected), "{expected}");
        }
        let names: Vec<String> = Vec::new();
        assert!(!identifier_hits("Ur. 17 IV 1961", &names, &["1961-04-17".to_owned()]).is_empty());
        assert!(
            identifier_hits("Give 5 IV 2000 mL.", &names, &["1961-04-17".to_owned()]).is_empty()
        );
        // Only the first of the month has "1er"; only September has "sept".
        assert!(forms("1961-04-01").iter().any(|f| f == "1er avril 1961"));
        assert!(forms("1961-04-01").iter().any(|f| f == "1er avr. 1961"));
        assert!(!april.iter().any(|form| form.starts_with("1er")));
        assert!(forms("1961-09-03").iter().any(|f| f == "3 sept 1961"));
        assert!(!april.iter().any(|form| form.contains("sept")));
        // Not a birth date: another shape, a month or a day that does not exist.
        for iso in [
            "1961-04",
            "1961-04-17-1",
            "x-04-17",
            "1961-13-01",
            "1961-00-01",
            "1961-04-32",
            "1961-04-00",
        ] {
            assert!(forms(iso).is_empty(), "{iso}");
        }
    }

    #[test]
    fn a_birth_date_written_in_french_is_found_whole() {
        let birth = vec!["1961-04-01".to_owned()];
        let hits = identifier_hits("né le 1er avril 1961.", &[], &birth);
        assert_eq!(ranges(&hits), vec![(6, 20)]);
        assert!(identifier_hits("né le 2 avril 1961.", &[], &birth).is_empty());
        assert_eq!(date_hits("Vu le 17 avril 2026.").len(), 1);
    }

    #[test]
    fn date_hits_cover_the_whole_date_and_count_utf16_units() {
        let hits = date_hits("😀 Seen 8 October 2026 at 07:40.");
        assert_eq!(ranges(&hits), vec![(8, 22)]);
        assert!(date_hits("[DATE 2, 14 days after DATE 1]").is_empty());
    }

    #[test]
    fn a_kept_medical_term_is_spared_only_as_an_allow_listed_phrase_and_its_name_word() {
        let names = vec!["FAKE Pat Graves".to_owned()];
        let text = "History of Graves' disease. Graves' son drove.";
        let hits = identifier_hits(text, &names, &[]);
        assert_eq!(hits.len(), 2, "{hits:?}");
        // The phrase "Graves' disease" at 11..26 is kept: its hit goes, the other stays.
        let kept = [Hit { start: 11, end: 26 }];
        let left = without_kept_terms(text, hits.clone(), &kept);
        assert_eq!(ranges(&left), [(28, 34)]);
        // A free claim over the other place ("Graves' son") is no phrase of the list: refused.
        let free = [Hit { start: 28, end: 39 }];
        assert_eq!(without_kept_terms(text, hits.clone(), &free), hits);
        // A range that is the right phrase elsewhere does not spare a hit outside it.
        let wrong = [Hit { start: 0, end: 10 }];
        assert_eq!(without_kept_terms(text, hits.clone(), &wrong), hits);
        // The apostrophe may be curly, the case any; the phrase is still found.
        let curly = "History of GRAVES’ disease.";
        let curly_hits = identifier_hits(curly, &names, &[]);
        assert!(without_kept_terms(curly, curly_hits, &[Hit { start: 11, end: 26 }]).is_empty());
    }

    #[test]
    fn a_kept_range_cannot_hide_a_first_name_or_a_whole_name_or_oversized_claims() {
        let names = vec!["FAKE Pat Graves".to_owned()];
        let text = "Pat Graves' disease";
        let hits = identifier_hits(text, &names, &[]);
        // The phrase range covers the first name too, but only the name word is spared.
        let spared = without_kept_terms(text, hits.clone(), &[Hit { start: 4, end: 19 }]);
        assert!(spared.is_empty(), "{spared:?}");
        // A range that takes in the first name too is no phrase of the list: nothing is spared.
        let whole = without_kept_terms(text, hits.clone(), &[Hit { start: 0, end: 19 }]);
        assert_eq!(ranges(&whole), ranges(&hits));
        // Too many claims, or one beyond the length limit, spare nothing.
        let many = vec![Hit { start: 4, end: 19 }; MAX_KEPT_RANGES + 1];
        assert_eq!(without_kept_terms(text, hits.clone(), &many), hits);
        let long = [Hit {
            start: 0,
            end: 4_000,
        }];
        assert_eq!(without_kept_terms(text, hits.clone(), &long), hits);
    }

    #[test]
    fn a_name_alone_or_with_its_possessive_is_never_a_kept_phrase() {
        let names = vec!["FAKE Pat Graves".to_owned(), "FAKE Ann Holter".to_owned()];
        // "Graves'" is on the list as a form, but it is only the name and a possessive.
        let text = "Graves' son drove. Holter ran.";
        let hits = identifier_hits(text, &names, &[]);
        assert_eq!(ranges(&hits), [(0, 6), (19, 25)]);
        for claim in [
            [Hit { start: 0, end: 7 }],
            [Hit { start: 19, end: 25 }],
            [Hit { start: 0, end: 25 }],
        ] {
            assert_eq!(without_kept_terms(text, hits.clone(), &claim), hits);
        }
    }
}
