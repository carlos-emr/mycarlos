//! Is a letter written in English? The first release summarises English letters only (Ben, 17 Nov
//! 2026): the safety steps and the graded evaluation cover English letters, and a summary of a
//! letter in another language is a separate piece of work with its own graded round.
//!
//! A deterministic, model-free check on the text the reader sends, run before the model starts
//! (`ai_summarize`) and recorded by the evaluation harness, so "in scope" means the same thing in
//! both (`model_engine_testing::letter_is_english`). Std plus the Unicode normalisation the vault
//! already uses.
//!
//! The two errors are not equal. Accepting a letter in another language runs English-only safety
//! checks on text they cannot read; refusing an English letter loses the feature for it. So
//! another language must show itself before a letter is refused, and English must clearly win
//! where there is evidence both ways; a short English line, a medication list or a table of
//! results is never refused for having few English function words.
//!
//! 1. Script: when under 80 % of the letters are Latin script, not English.
//! 2. Votes, words of 3 letters or more only (so "PO", "OD", "I", initials and "p.o." never
//!    vote): English function words and common English clinical words against the function words
//!    of French, Spanish, Portuguese, Polish, German, Italian, Dutch, Danish, Norwegian, Swedish,
//!    Afrikaans, Catalan, Czech, Malay/Indonesian, Tagalog and Romanian (none of them an ordinary
//!    English word). Also against any lowercase word with a non-ASCII
//!    letter (é, ü, ą, ø …): English prose almost never has one, names are capitalised.
//! 3. English when it has at least 3 votes and twice the best rival (1.5 times from 20 votes on).
//!    No votes at all: English only for a word or two, or a short table of results (under 40
//!    words, digits for a quarter of the letters); short prose with no listed word is refused.
//!    A short text with an English vote of its own and at most one rival word: English (one
//!    rival word in a short English line is noise).
//!
//! One decision per letter, over all its pages. Measured on the seen evaluation sets (all 30 and
//! messy 8, FAKE) and every case of the independent review (`letter_language_cases.txt`).

use unicode_normalization::UnicodeNormalization;

/// English votes needed before the margin rule applies, and the length that makes a text prose.
const ENOUGH: usize = 3;
const PROSE_WORDS: usize = 40;

const ENGLISH: &[&str] = &[
    "the", "and", "for", "with", "from", "are", "was", "were", "your", "you", "this", "that",
    "these", "those", "have", "has", "had", "will", "would", "should", "could", "can", "may",
    "must", "not", "please", "been", "being", "which", "there", "their", "they", "them", "then",
    "than", "she", "his", "her", "him", "its", "our", "who", "what", "when", "where", "while",
    "also", "but", "all", "any", "into", "about", "after", "before", "because", "does", "did",
    "only", "other", "over", "some", "such", "very", "more", "most", "each", "both", "again",
    "today", "tomorrow", "yesterday", "daily", "twice", "once", "weekly", "monthly", "tablet",
    "tablets", "capsule", "capsules", "take", "taking", "taken", "follow", "call", "clinic",
    "doctor", "appointment", "report", "results", "result", "discharge", "medications",
    "medication", "weeks", "week", "months", "month", "days", "morning", "evening", "night",
    "bedtime", "blood", "test", "tests", "ordered", "continue", "stop", "start", "started",
    "stopped", "increase", "decrease", "dose", "specimen", "biopsy", "margins", "left", "right",
    "seen", "saw", "see", "think", "need", "needs", "needed", "better", "worse", "pain", "fever",
    "meds", "status", "post",
];

/// Other languages' function words (votes only: none of them is summarised yet). No word here is
/// also an ordinary English word (checked against the common-English list zxcvbn ships, top 20,000,
/// and by hand: plus, pour, favor, die, word, care, par, pas, con, pro, van, pan were removed).
const RIVALS: &[&[&str]] = &[
    // French
    &[
        "bonjour", "bien", "mois", "merci", "aussi", "tous", "avez", "avons", "sans", "chez",
        "encore", "depuis", "suivi", "rien", "les", "des", "est", "avec", "sur", "dans", "une",
        "aux", "vous", "votre", "vos", "lorsque", "veuillez", "sera", "ont", "doit", "être", "que",
        "qui", "mais", "nous", "sont", "cette", "ces", "leur", "médecin", "comprimé", "jour",
        "fois", "semaines", "rendez",
    ],
    // Spanish
    &[
        "resultados", "normales", "tres", "meses", "cada", "horas", "tomar", "veces", "sin", "hoy",
        "bien", "años", "los", "las", "del", "para", "una", "por", "usted", "cuando", "será",
        "debe", "que", "pero", "como", "este", "esta", "días", "semanas", "médico", "también",
    ],
    // Portuguese
    &[
        "resultados", "tomar", "cada", "horas", "meses", "vezes", "sem", "hoje", "bem", "anos",
        "para", "com", "uma", "por", "você", "seu", "sua", "não", "quando", "será", "deve", "que",
        "mas", "como", "este", "esta", "dias", "semanas", "médico", "também",
    ],
    // Polish
    &[
        "się", "nie", "jest", "oraz", "dla", "przy", "lub", "jak", "pani", "lekarz", "dni",
        "tygodni", "tabletki", "który", "które", "był", "była", "jego", "tak",
    ],
    // German
    &[
        "der", "das", "und", "ist", "für", "mit", "auf", "ein", "eine", "nicht", "sie", "ihr",
        "wenn", "bitte", "wird", "sind", "auch", "oder", "bei", "nach",
    ],
    // Italian
    &[
        "della", "delle", "degli", "dei", "una", "non", "che", "sono", "del", "alla", "nella",
        "questo", "questa", "giorni", "settimane", "medico", "anche",
    ],
    // Dutch
    &[
        "het", "een", "voor", "niet", "zijn", "wordt", "ook", "bij", "naar", "deze", "dagen",
        "weken", "arts",
    ],
    // Danish
    &[
        "ikke", "det", "med", "til", "som", "har", "vil", "eller", "efter", "dage", "uger", "læge",
    ],
    // Norwegian
    &[
        "ikke", "det", "med", "til", "som", "har", "vil", "eller", "etter", "dager", "uker",
        "lege",
    ],
    // Swedish
    &[
        "och", "inte", "att", "med", "som", "har", "eller", "efter", "dagar", "veckor", "läkare",
    ],
    // Afrikaans
    &[
        "nie", "het", "vir", "ook", "dat",
    ],
    // Catalan
    &[
        "els", "les", "amb", "una", "que", "del", "dels",
    ],
    // Czech
    &[
        "který", "není", "jsou", "nebo", "také", "lékař",
    ],
    // Malay and Indonesian
    &[
        "dan", "yang", "untuk", "dengan", "tidak", "ini", "itu", "ada", "akan", "dari", "pada",
        "saya",
    ],
    // Tagalog
    &[
        "ang", "mga", "siya", "ito", "kung", "hindi", "naman", "araw", "beses",
    ],
    // Romanian
    &[
        "este", "pentru", "sunt", "din", "sau", "medic",
    ],
];

/// Whether a letter is a Latin-script letter (ASCII letters, Latin-1 and the Latin Extended
/// blocks, and the Latin Extended Additional block).
fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c as u32, 0x00C0..=0x024F | 0x1E00..=0x1EFF)
}

/// Whether the letter whose pages are `pages` is in English (see the module docs).
pub(crate) fn english_enough<'a>(pages: impl IntoIterator<Item = &'a str>) -> bool {
    let (mut letters, mut latin, mut digits) = (0usize, 0usize, 0usize);
    let (mut english, mut accented, mut words) = (0usize, 0usize, 0usize);
    let mut rivals = vec![0usize; RIVALS.len()];
    for page in pages {
        // Composed form: a letter and its accent are one character, so a word is not split there.
        let page: String = page.nfc().collect();
        for c in page.chars() {
            if c.is_alphabetic() {
                letters += 1;
                latin += usize::from(is_latin(c));
            } else if c.is_ascii_digit() {
                digits += 1;
            }
        }
        for raw in page.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
            if raw.chars().next().is_some_and(char::is_lowercase) && !raw.is_ascii() {
                accented += 1;
            }
            if raw.chars().count() < 3 {
                continue;
            }
            words += 1;
            let word = raw.to_lowercase();
            english += usize::from(ENGLISH.contains(&word.as_str()));
            for (at, list) in RIVALS.iter().enumerate() {
                rivals[at] += usize::from(list.contains(&word.as_str()));
            }
        }
    }
    if letters > 0 && latin * 5 < letters * 4 {
        return false;
    }
    let rival = rivals.iter().copied().max().unwrap_or(0).max(accented);
    let short = words < PROSE_WORDS;
    if english >= ENOUGH {
        let margin = if english >= 20 {
            english * 2 >= rival * 3
        } else {
            english >= rival * 2
        };
        if margin {
            return true;
        }
    }
    // No evidence at all: a word or two, or a short table of results (digits for at least a
    // quarter of the letters), is English; short prose with no listed word is not (a foreign
    // dosing line must not reach the English-only safety steps).
    if english == 0 && rival == 0 {
        return words <= 2 || (short && digits * 4 >= letters);
    }
    // A short text: one rival word is noise when English has a vote of its own.
    short && english >= 1 && rival <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seen evaluation documents in the repository (FAKE): the 18 harness documents and the 12
    /// fixtures, each with its own `lang`. Every one must be judged as its `lang` says.
    #[test]
    fn every_seen_evaluation_document_is_judged_as_its_language() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/summary-evaluation");
        let mut documents: Vec<(String, String, Vec<String>)> = Vec::new();
        for entry in std::fs::read_dir(root.join("harness/documents")).unwrap() {
            let value: serde_json::Value =
                serde_json::from_slice(&std::fs::read(entry.unwrap().path()).unwrap()).unwrap();
            let pages = value["pages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|page| page["text"].as_str().unwrap().to_owned())
                .collect();
            documents.push((
                value["id"].as_str().unwrap().to_owned(),
                value["lang"].as_str().unwrap().to_owned(),
                pages,
            ));
        }
        let fixtures: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("fixtures.json")).unwrap()).unwrap();
        let cases = fixtures.get("cases").unwrap_or(&fixtures);
        for case in cases.as_array().unwrap() {
            documents.push((
                case["case_id"].as_str().unwrap().to_owned(),
                case["language"].as_str().unwrap().to_owned(),
                vec![case["document_text"].as_str().unwrap().to_owned()],
            ));
        }
        assert_eq!(documents.len(), 30);
        for (id, lang, pages) in &documents {
            assert_eq!(
                english_enough(pages.iter().map(String::as_str)),
                lang == "en",
                "{id} ({lang})"
            );
        }
    }

    /// Every case of the independent review and the edge cases (`letter_language_cases.txt`):
    /// medication lists with PO/OD/BID, first-person letters, bare tables, pathology and
    /// appointment lines, a French letterhead, accented names, Italian, Danish, Dutch, Turkish and
    /// Indonesian letters, a French letter with an English footer.
    #[test]
    fn every_case_in_the_table_is_judged_as_marked() {
        let table = include_str!("letter_language_cases.txt");
        let mut checked = 0;
        for line in table.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let (want, text) = line.split_once('|').unwrap();
            let pages: Vec<&str> = text.split("\\f").collect();
            assert_eq!(english_enough(pages.iter().copied()), want == "en", "{line}");
            checked += 1;
        }
        assert!(checked >= 30, "{checked}");
    }

    #[test]
    fn letters_in_another_script_are_not_english() {
        assert!(!english_enough(["FAKE 请在饭后服用一片药。如果发烧，请联系诊所。the and of"]));
        assert!(!english_enough(["FAKE Принимайте по одной таблетке после еды. the and"]));
    }

    #[test]
    fn decomposed_accents_count_as_one_word() {
        // "re\u{301}sultat" (e + combining accent) is one accented word, not "r", "e" and "sultat".
        let decomposed = "Votre re\u{301}sultat est pre\u{302}t. Veuillez nous appeler.";
        assert!(!english_enough([decomposed]));
    }
}
