//! Words a PDF breaks at the end of a line ("pneu-" then "monia") put back together in the text
//! the AI reads (#629). The AI helper quotes the document word for word and the app looks each
//! quote up in that same text: a word split over two lines is in no quote the model writes
//! (it writes "pneumonia"), and a small model that sees "Sampl-" / "etown" can misread it
//! ("Samplatown"). In the real-PDF run of 1 Dec 2026 every quote that still could not be found
//! in text written the way a word processor writes it was such a split.
//!
//! This only joins; it never invents a word. A line end is joined when ALL of these hold, for
//! one page's text at a time (a page is never joined to the next):
//!
//! - the line ends with a letter and then a hyphen (or a soft hyphen);
//! - the next line starts with a lowercase letter;
//! - the line is near the full width of the lines around it (at least 85 percent of the second
//!   longest of the seven lines about it, and 25 characters), so a short line that happens to
//!   end in a hyphen (a list item, a heading, the last line of a paragraph) is left alone;
//! - the hyphenated form is not one the page writes elsewhere ("blood-pressure"), and not a
//!   one-letter or well-known prefix ("x-", "e-", "non-", "self-") or a suffix that is nearly
//!   always hyphenated ("-il" after "dit", "-up"). Then the hyphen stays and only the line
//!   break goes ("follow-up").
//!
//! A hyphen after a digit ("4.0-"), a minus ("-2") or a dash at the start of a line is never at
//! the end of a word and is not touched. Only that page's own text is read, so a compound whose
//! hyphenated form is written on another page is joined without its hyphen. The page picture
//! and its own copy text are not changed, only what the AI is given.

use std::collections::HashSet;

/// A stem that is a prefix keeping its hyphen ("non-smoker"); a single letter ("x-ray") always does.
const KEEP_PREFIXES: &[&str] = &[
    "non", "self", "ex", "anti", "half", "cross", "well", "long", "high", "low", "semi", "quasi",
    "co", "all", "ill", "mid",
];

/// A whole word after the hyphen that is nearly always tied to the word before it by a hyphen:
/// French pronouns after a verb ("dit-il"), Portuguese and Spanish clitics, a few English endings.
const KEEP_SUFFIXES: &[&str] = &[
    "il", "ils", "elle", "elles", "on", "nous", "vous", "je", "tu", "ce", "moi", "toi", "lui",
    "leur", "les", "la", "le", "y", "en", "là", "ci", "même", "me", "te", "se", "lhe", "lhes",
    "lo", "los", "las", "up", "off", "out", "free", "like", "based", "related", "term",
];

/// Compounds that keep their hyphen even when the page writes them only once, split.
const KEEP_WORDS: &[&str] = &[
    "peut-être",
    "rendez-vous",
    "vis-à-vis",
    "c'est-à-dire",
    "après-midi",
    "grand-mère",
    "porte-monnaie",
];

/// How many line ends one line may swallow (a very narrow column can hyphenate several in a row).
const MAX_JOINS_PER_LINE: usize = 3;
/// The shortest line that can count as a full line.
const MIN_FULL_LINE: usize = 25;

/// `page_text` with the words hyphenated at line ends joined back (see the module note).
pub(crate) fn join_line_end_hyphens(page_text: &str) -> String {
    let lines: Vec<&str> = page_text.split('\n').collect();
    if lines.len() < 2 || !page_text.contains(['-', '\u{ad}']) {
        return page_text.to_owned();
    }
    let lengths: Vec<usize> = lines
        .iter()
        .map(|line| line.trim().chars().count())
        .collect();
    let known = hyphenated_words(page_text);
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < lines.len() {
        let mut current = lines[index].to_owned();
        let mut at = index;
        let mut joins = 0;
        while at + 1 < lines.len() && joins < MAX_JOINS_PER_LINE {
            let Some(keep_hyphen) = break_at(&lines, &lengths, at, &known) else {
                break;
            };
            let head = current.trim_end();
            let last = head.chars().next_back().map_or(0, char::len_utf8);
            let head = &head[..head.len() - last];
            let tail = lines[at + 1].trim_start();
            current = if keep_hyphen {
                format!("{head}-{tail}")
            } else {
                format!("{head}{tail}")
            };
            at += 1;
            joins += 1;
        }
        out.push(current);
        index = at + 1;
    }
    out.join("\n")
}

/// Whether line `at` ends in a word break to be joined to line `at + 1`, and if so whether the
/// hyphen stays (`Some(true)`) or goes (`Some(false)`).
fn break_at(lines: &[&str], lengths: &[usize], at: usize, known: &HashSet<String>) -> Option<bool> {
    let line = lines[at].trim_end();
    let hyphen = line
        .chars()
        .next_back()
        .filter(|c| *c == '-' || *c == '\u{ad}')?;
    let without = &line[..line.len() - hyphen.len_utf8()];
    if !without.chars().next_back()?.is_alphabetic() {
        return None;
    }
    let next = lines[at + 1].trim_start();
    if !next.chars().next().is_some_and(char::is_lowercase) {
        return None;
    }
    if !near_full_width(lengths, at) {
        return None;
    }
    if hyphen == '\u{ad}' {
        // A soft hyphen is only ever a place to break a word.
        return Some(false);
    }
    let mut stem: Vec<char> = without
        .chars()
        .rev()
        .take_while(|c| c.is_alphabetic())
        .collect();
    stem.reverse();
    let stem: String = stem.into_iter().collect::<String>().to_lowercase();
    let rest: String = next
        .chars()
        .take_while(|c| c.is_alphabetic())
        .collect::<String>()
        .to_lowercase();
    if stem.chars().count() == 1
        || KEEP_PREFIXES.contains(&stem.as_str())
        || KEEP_SUFFIXES.contains(&rest.as_str())
    {
        return Some(true);
    }
    let joined = format!("{stem}-{rest}");
    if KEEP_WORDS.contains(&joined.as_str()) || known.iter().any(|word| word.contains(&joined)) {
        return Some(true);
    }
    Some(false)
}

/// Whether line `at` is about as long as the lines around it: of the seven lines `at - 3 ..= at + 3`
/// it is at least `MIN_FULL_LINE` characters and at least 85 percent of the second longest.
fn near_full_width(lengths: &[usize], at: usize) -> bool {
    let from = at.saturating_sub(3);
    let to = (at + 3).min(lengths.len() - 1);
    let mut around: Vec<usize> = lengths[from..=to]
        .iter()
        .copied()
        .filter(|n| *n > 0)
        .collect();
    around.sort_unstable_by(|a, b| b.cmp(a));
    let reference = around.get(1).or(around.first()).copied().unwrap_or(0);
    let length = lengths[at];
    length >= MIN_FULL_LINE && length * 100 >= reference * 85
}

/// The hyphenated words (letters, hyphen, letters) a page writes whole on one line, in lower case.
fn hyphenated_words(page_text: &str) -> HashSet<String> {
    page_text
        .split(char::is_whitespace)
        .map(|token| token.trim_matches(|c: char| !c.is_alphabetic()))
        .filter(|token| {
            token.contains('-')
                && token
                    .split('-')
                    .all(|part| !part.is_empty() && part.chars().all(char::is_alphabetic))
        })
        .map(str::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(lines: &[&str]) -> String {
        lines.join("\n")
    }

    #[test]
    fn recovers_the_three_fake_cases_when_the_line_ends_are_hyphenated() {
        let text = page(&[
            "Course: Admitted with community-acquired pneu-",
            "monia. Treated with ceftriaxone 1 g IV daily,",
            "then amoxicillin 1 g PO three times daily for",
            "Follow-up: Family doctor, Dr. Casey Placehold-",
            "er, within 1 week. Book at the Maplewood Test",
            "within 1 week. - Heart Function Clinic, Sampl-",
            "etown General Hospital, in 2 weeks (2026-11-03",
            "at 10:30).",
        ]);
        let joined = join_line_end_hyphens(&text);
        assert!(joined.contains("community-acquired pneumonia. Treated"));
        assert!(joined.contains("Dr. Casey Placeholder, within 1 week."));
        assert!(joined.contains("Clinic, Sampletown General Hospital, in 2 weeks (2026-11-03"));
        assert_eq!(joined.lines().count(), 5);
    }

    #[test]
    fn keeps_the_hyphen_when_the_page_writes_the_compound_whole_elsewhere() {
        let text = page(&[
            "The blood-pressure was measured twice at the clinic",
            "and the doctor reviewed the chart and the blood-",
            "pressure readings from the last visit in detail ok",
        ]);
        let joined = join_line_end_hyphens(&text);
        assert!(joined.contains("and the blood-pressure readings"));
        // The same split with no whole form on the page is an ordinary word break.
        let alone = page(&[
            "The reading was measured twice at the clinic today",
            "and the doctor reviewed the chart and the blood-",
            "pressure readings from the last visit in detail ok",
        ]);
        assert!(join_line_end_hyphens(&alone).contains("and the bloodpressure readings"));
    }

    #[test]
    fn keeps_the_hyphen_of_a_known_prefix_and_of_a_single_letter() {
        let prefixed = page(&[
            "She was seen in the clinic today and is a known non-",
            "smoker with no other major risk factors for stroke.",
            "Her blood pressure was normal at the last visit ok",
        ]);
        assert!(join_line_end_hyphens(&prefixed).contains("a known non-smoker with"));
        let letter = page(&[
            "A chest x-ray was done at the clinic today and the x-",
            "ray showed no acute changes in the lungs or heart.",
            "The doctor will call the patient with the full result.",
        ]);
        assert!(join_line_end_hyphens(&letter).contains("and the x-ray showed"));
    }

    #[test]
    fn leaves_a_hyphen_alone_when_the_line_is_short_or_the_hyphen_is_not_after_a_letter() {
        let text = page(&[
            "Hemoglobin reference range is 120-160 g/L and the",
            "potassium reference range is 3.5-",
            "5.0 mmol/L; creatinine -2 SD below the mean here.",
            "- item one of a list of things to do today now",
            "- co-",
            "ordinate with the team and the whole group today.",
            "Heading-",
            "next line starts lowercase but the line is short",
        ]);
        assert_eq!(join_line_end_hyphens(&text), text);
    }

    #[test]
    fn joins_spanish_words_and_keeps_french_compounds_and_pronouns() {
        let spanish = page(&[
            "El paciente presenta una buena informa-",
            "ción clínica y un examen físico dentro de los",
            "límites normales para su edad y su historia.",
        ]);
        assert!(join_line_end_hyphens(&spanish).contains("buena información clínica"));
        let french = page(&[
            "Le médecin a vu le patient hier matin et il dit-",
            "il se sent mieux depuis la semaine dernière ok ok",
            "La douleur a diminué de façon nette et ce sera peut-",
            "être mieux demain si le traitement continue ainsi.",
            "Le médecin demande tout de suite si le patient a-t-",
            "il pris ses médicaments ce matin comme prévu hier.",
        ]);
        let joined = join_line_end_hyphens(&french);
        assert!(joined.contains("il dit-il se sent mieux"));
        assert!(joined.contains("sera peut-être mieux demain"));
        assert!(joined.contains("patient a-t-il pris ses"));
    }

    #[test]
    fn never_joins_across_a_page_break_when_each_page_is_joined_on_its_own() {
        let first = "El paciente presenta una buena informa-";
        let second = "ción clínica y un examen físico dentro de los";
        assert_eq!(join_line_end_hyphens(first), first);
        assert_eq!(join_line_end_hyphens(second), second);
        // A hyphen on the last line of a page has no next line to join.
        let last = page(&[
            "First line of the page text here.",
            "A last line ending in a-",
        ]);
        assert_eq!(join_line_end_hyphens(&last), last);
    }

    #[test]
    fn leaves_the_break_when_the_next_line_starts_with_a_capital() {
        let text = page(&[
            "The patient was seen by the cardiology clinic on-",
            "Tuesday for a review of the heart failure plan ok",
            "and the family doctor has the report in hand now.",
        ]);
        assert_eq!(join_line_end_hyphens(&text), text);
    }

    #[test]
    fn joins_a_soft_hyphen_without_keeping_it() {
        let text = page(&[
            "The cardiology clinic reviewed the heart fail\u{ad}",
            "ure plan and the family doctor has the report ok",
            "and a copy is in the chart for the next review.",
        ]);
        assert!(join_line_end_hyphens(&text).contains("heart failure plan"));
    }

    #[test]
    fn returns_the_text_unchanged_when_there_is_no_hyphen_or_one_line() {
        assert_eq!(join_line_end_hyphens(""), "");
        assert_eq!(
            join_line_end_hyphens("One line only, ending in a-"),
            "One line only, ending in a-"
        );
        let plain = page(&["First line of plain text", "second line of plain text"]);
        assert_eq!(join_line_end_hyphens(&plain), plain);
    }
}
