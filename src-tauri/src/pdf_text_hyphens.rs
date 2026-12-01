//! Words a PDF breaks at the end of a line ("pneu-" then "monia") made one line again in the text
//! the AI reads (#629). The AI helper quotes the document word for word and the app looks each
//! quote up in that same text: a word split over two lines is in no quote the model writes (it
//! writes "pneumonia"), and a small model that sees "Sampl-" / "etown" can misread it
//! ("Samplatown").
//!
//! **A hyphen is only dropped on evidence.** A clinical text is full of compounds that a line end
//! may fall in ("amoxicillin-" / "clavulanate", "HIV-" / "positive", "beta-" / "blockers", "ST-" /
//! "elevation"), and gluing those ("amoxicillinclavulanate") would hide a medicine from every
//! check that looks for it. So the default keeps the hyphen and only removes the line break
//! ("amoxicillin-clavulanate"). The hyphen goes, giving the unhyphenated word, only when that word
//! is **attested on the same page** (the page writes "pneumonia" elsewhere), or when the break is a
//! soft hyphen, which only ever marks a place a word may break.
//!
//! A break is acted on only when ALL of these hold, for one page's text at a time (a page is never
//! joined to the next):
//!
//! - the line ends with a letter and then a hyphen (or a soft hyphen);
//! - the next line starts with a lowercase letter;
//! - the line is near the full width of the lines around it (at least 85 percent of the second
//!   longest of the seven lines about it, and 25 characters), so a short line that happens to end
//!   in a hyphen (a list item, a heading, the last line of a paragraph) is left alone.
//!
//! Even then the hyphen is kept when the word before it is a single letter, begins with a capital
//! (an abbreviation or a name: "HIV-", "ST-", "Beta-"), is a well-known prefix ("non-", "self-"),
//! or the word after it is one that is nearly always hyphenated ("dit-il", "follow-up"). A hyphen
//! after a digit ("4.0-"), a minus ("-2") or a dash at the start of a line is never touched.
//!
//! What this does NOT do: a word that is split and written only once on its page ("meto-" /
//! "prolol") is not recovered; it keeps its hyphen on one line ("meto-prolol"). Recovering it
//! needs the quote locator to ignore a hyphen at a line end (`quote_locate.rs` and its twin
//! `locateQuote.ts`), which changes nothing the AI reads. See the pull request.

use std::collections::HashSet;

/// A stem that is a prefix keeping its hyphen ("non-smoker"); a single letter ("x-ray") always does.
const KEEP_PREFIXES: &[&str] = &[
    "non", "self", "ex", "anti", "half", "cross", "well", "long", "high", "low", "semi", "quasi",
    "co", "all", "ill", "mid", "beta", "alpha", "pre", "post", "peri", "intra", "inter", "sub",
    "mild", "left", "right", "upper", "lower", "bi", "multi", "poly",
];

/// A whole word after the hyphen that is nearly always tied to the word before it by a hyphen:
/// French pronouns after a verb ("dit-il"), Portuguese and Spanish clitics, a few English endings.
const KEEP_SUFFIXES: &[&str] = &[
    "il",
    "ils",
    "elle",
    "elles",
    "on",
    "nous",
    "vous",
    "je",
    "tu",
    "ce",
    "moi",
    "toi",
    "lui",
    "leur",
    "les",
    "la",
    "le",
    "y",
    "en",
    "là",
    "ci",
    "même",
    "me",
    "te",
    "se",
    "lhe",
    "lhes",
    "lo",
    "los",
    "las",
    "up",
    "off",
    "out",
    "free",
    "like",
    "based",
    "related",
    "term",
    "sided",
    "positive",
    "negative",
    "blockers",
    "blocker",
    "elevation",
    "moderate",
    "to",
];

/// Compounds that keep their hyphen even when the page writes the joined word.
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
/// The shortest unhyphenated word that evidence on the page can support.
const MIN_ATTESTED_LETTERS: usize = 5;

/// `page_text` with the lines broken inside a word made one line again (see the module note).
pub(crate) fn join_line_end_hyphens(page_text: &str) -> String {
    let lines: Vec<&str> = page_text.split('\n').collect();
    if lines.len() < 2 || !page_text.contains(['-', '\u{ad}']) {
        return page_text.to_owned();
    }
    let lengths: Vec<usize> = lines
        .iter()
        .map(|line| line.trim().chars().count())
        .collect();
    let words = page_words(page_text);
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < lines.len() {
        let mut current = lines[index].to_owned();
        let mut at = index;
        let mut joins = 0;
        while at + 1 < lines.len() && joins < MAX_JOINS_PER_LINE {
            let Some(keep_hyphen) = break_at(&lines, &lengths, at, &words) else {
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

/// Whether line `at` ends in a word break to be made one line with line `at + 1`, and if so whether
/// the hyphen stays (`Some(true)`) or goes (`Some(false)`).
fn break_at(lines: &[&str], lengths: &[usize], at: usize, words: &HashSet<String>) -> Option<bool> {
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
    let mut stem_chars: Vec<char> = without
        .chars()
        .rev()
        .take_while(|c| c.is_alphabetic())
        .collect();
    stem_chars.reverse();
    let stem_raw: String = stem_chars.into_iter().collect();
    let stem = stem_raw.to_lowercase();
    let rest: String = next
        .chars()
        .take_while(|c| c.is_alphabetic())
        .collect::<String>()
        .to_lowercase();
    // A capital in the word before the hyphen: an abbreviation or a name ("HIV-", "ST-", "Beta-").
    let capital = stem_raw.chars().any(char::is_uppercase);
    if capital
        || stem.chars().count() == 1
        || KEEP_PREFIXES.contains(&stem.as_str())
        || KEEP_SUFFIXES.contains(&rest.as_str())
        || KEEP_WORDS.contains(&format!("{stem}-{rest}").as_str())
    {
        return Some(true);
    }
    // The hyphen goes only when the page itself writes the word without it.
    Some(!attested(
        words,
        &format!("{stem}{rest}"),
        stem.chars().count(),
    ))
}

/// Whether the page writes `joined` (lower case) as a word of its own, or as the same word with an
/// ending of up to three letters either way ("pneumonia", "pneumonias"). `stem_letters` is the
/// length of the word before the break's hyphen: the page's words include that very stem ("blood"
/// of "blood-" / "gas"), which must not attest a word made of itself and the rest, so a shorter
/// word counts for the "joined starts with it" case only when it is longer than the stem.
fn attested(words: &HashSet<String>, joined: &str, stem_letters: usize) -> bool {
    let n = joined.chars().count();
    if n < MIN_ATTESTED_LETTERS {
        return false;
    }
    words.iter().any(|word| {
        let m = word.chars().count();
        word == joined
            || (m > n && m - n <= 3 && word.starts_with(joined))
            || (m >= MIN_ATTESTED_LETTERS
                && m > stem_letters
                && n > m
                && n - m <= 3
                && joined.starts_with(word.as_str()))
    })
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

/// The words of a page that are written whole on one line (letters only), in lower case.
fn page_words(page_text: &str) -> HashSet<String> {
    page_text
        .split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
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
    fn keeps_the_hyphen_of_a_word_split_once_on_its_page_but_makes_it_one_line() {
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
        // No evidence on the page that these are not compounds: the hyphen stays.
        assert!(joined.contains("community-acquired pneu-monia. Treated"));
        assert!(joined.contains("Dr. Casey Placehold-er, within 1 week."));
        assert!(joined.contains("Clinic, Sampl-etown General Hospital, in 2 weeks (2026-11-03"));
        assert_eq!(joined.lines().count(), 5);
    }

    #[test]
    fn drops_the_hyphen_when_the_page_writes_the_word_whole_elsewhere() {
        let text = page(&[
            "Admitted on 2026-10-01 with community-acquired pneu-",
            "monia, and the pneumonia was treated with an oral",
            "antibiotic for five days at home without trouble.",
            "Dr. Casey Placehold-",
            "er is the family doctor and Dr. Placeholder saw him.",
        ]);
        let joined = join_line_end_hyphens(&text);
        assert!(joined.contains("community-acquired pneumonia, and the pneumonia was"));
        // The second break is short ("Dr. Casey Placehold-" is 20 characters): left alone.
        assert!(joined.contains("Dr. Casey Placehold-\ner is the family"));
        // An ending of a few letters counts either way: "pneumonias" attests "pneumonia".
        let plural = page(&[
            "The ward saw three cases of pneumonias this winter and pneu-",
            "monia is the main reason for these admissions to the ward.",
            "Treatment is the same for all of them in every case here.",
        ]);
        assert!(join_line_end_hyphens(&plural).contains("this winter and pneumonia is the main"));
        let singular = page(&[
            "The ward saw three cases of pneumonia this winter and pneumo-",
            "nias is the main reason for these admissions to the ward.",
            "Treatment is the same for all of them in every case here.",
        ]);
        assert!(join_line_end_hyphens(&singular).contains("winter and pneumonias is the main"));
    }

    #[test]
    fn never_glues_a_clinical_compound_whatever_the_page_says() {
        let cases = [
            (
                "The infection was treated with a course of amoxicillin-",
                "clavulanate for ten days and she did well on it.",
                "amoxicillin-clavulanate",
            ),
            (
                "At the first visit her blood test showed she is HIV-",
                "positive and her viral load was not detected then.",
                "HIV-positive",
            ),
            (
                "She takes a medicine for her heart every morning, a beta-",
                "blocker, with her breakfast and a glass of water.",
                "beta-blocker",
            ),
            (
                "The first tracing in the emergency room showed ST-",
                "elevation in the anterior leads and she went on.",
                "ST-elevation",
            ),
            (
                "At the visit she told us the pain she described was mild-",
                "to-moderate in the chest and came and went at rest.",
                "mild-to-moderate",
            ),
            (
                "On examination the swelling of the lower leg was left-",
                "sided and the leg was warm and tender to the touch.",
                "left-sided",
            ),
        ];
        for (head, tail, want) in cases {
            // Neighbours of about the same width, so the line with the break is a full line.
            let text = page(&[
                "The patient was seen in the clinic today for a full review.",
                head,
                tail,
                "The next visit is booked for the usual time in a month.",
            ]);
            let joined = join_line_end_hyphens(&text);
            assert!(joined.contains(want), "{want}: {joined}");
            assert!(
                !joined.contains(&want.replace('-', "")),
                "{want} was glued: {joined}"
            );
        }
    }

    #[test]
    fn the_stem_of_the_break_never_attests_a_word_made_of_itself_and_the_rest() {
        let cases = [
            (
                "The sample was sent for the usual arterial blood-",
                "gas test and the result was back within the hour.",
                "blood-gas",
            ),
            (
                "The baby brought in today is a healthy six-month-",
                "old boy who was seen by the nurse this morning.",
                "six-month-old",
            ),
            (
                "The medicine is to be taken in the morning, twice-",
                "a-day dosing was explained to the patient well.",
                "twice-a-day",
            ),
            (
                "The biopsy of the tumour showed it to be a grade-",
                "ii lesion with no spread to the lymph nodes seen.",
                "grade-ii",
            ),
            (
                "The infarct was staged in the clinic note as stage-",
                "iv disease and the family was told the plan.",
                "stage-iv",
            ),
        ];
        // The first line either has none of the stem elsewhere or writes the stem as a word of its own.
        for first in [
            "The patient was seen in the clinic today for a full review.",
            "The blood month stage grade twice sample was kept for the review.",
        ] {
            for (head, tail, want) in cases {
                let text = page(&[
                    first,
                    head,
                    tail,
                    "The next visit is booked for the usual time in a month.",
                ]);
                let joined = join_line_end_hyphens(&text);
                assert!(joined.contains(want), "{want}: {joined}");
                assert!(
                    !joined.contains(&want.replace('-', "")),
                    "{want} was glued: {joined}"
                );
            }
        }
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
    fn keeps_spanish_and_french_hyphens_unless_the_page_attests_the_word() {
        let spanish = page(&[
            "El paciente presenta una buena informa-",
            "ción clínica y un examen físico dentro de los",
            "límites normales para su edad y su historia.",
        ]);
        assert!(join_line_end_hyphens(&spanish).contains("buena informa-ción clínica"));
        let attested = page(&[
            "La información del paciente es completa y clara hoy.",
            "El paciente presenta una buena informa-",
            "ción clínica y un examen físico dentro de los",
            "límites normales para su edad y su historia.",
        ]);
        assert!(join_line_end_hyphens(&attested).contains("buena información clínica"));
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
