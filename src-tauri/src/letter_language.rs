//! Is a letter written in English? The first release summarises English letters only (Ben, 17 Nov
//! 2026): the safety steps and the graded evaluation cover English letters, and a summary of a
//! letter in another language is a separate piece of work with its own graded round.
//!
//! A deterministic, model-free check on the text the reader sends, run before the model starts
//! (`model_runtime::summary_in_scope`, from `ai_summarize`) and recorded by the evaluation harness,
//! so "in scope" means the same thing in both (`model_engine_testing::letter_is_english`).
//!
//! The two errors are not equal. Accepting a letter in another language runs English-only safety
//! checks on text they cannot read; refusing an English letter loses the feature for it. Hand-made
//! function-word lists kept missing one or the other, so the main evidence is a common-English word
//! list the app already ships for password strength, read through zxcvbn's own public matcher (no
//! copy, no new data; zxcvbn is pinned exactly). What counts as a hit: a whole word whose best
//! zxcvbn reading is its English list (first 10,000) or its film and TV list (19,160 words, no rank
//! cap). zxcvbn keeps each word in one list only, so ordinary English words that sit in its
//! password or name lists never hit (doctor, test, cancer, mother, sugar, brain), nor do short words
//! that brute force guesses sooner (leg, arm, lab); and the film list holds some foreign words
//! (merci, vous, nicht, usted, para), which never hit because they are on a rival list.
//!
//! 1. Script: when under 80 % of the letters are Latin script, not English.
//! 2. Words of 3 to 22 letters, drug names (endings -pril, -olol, -statin …) left out: the share of
//!    hits decides. At least 55 % (2 different words, and twice the rival votes) is English; at most
//!    25 % is not, except a short table of results with no word on any list. On the seen documents
//!    the lowest English share is 0.56 and the highest other one 0.22.
//! 3. In between, other languages break the tie: their function words (`RIVALS`) and any lowercase
//!    word with a non-ASCII letter (names are capitalised and do not count). English with at least
//!    2 different hits and twice the rival votes.
//! 4. A short line (under 40 words) of capitalised abbreviations and drug names, with no other
//!    language in it and an English shorthand marker (PO, BID, PRN, Rx, c/o …), is English. A word or two in all: English unless another language
//!    shows and no common word does.
//!
//! One decision per letter, over all its pages. Known limits (stated, not fixed): a letter in
//! another language with a long English footer can be accepted (the whole-letter vote); English
//! made only of words on the password and name lists ("Doctor test cancer mother") is refused.
//! Measured on the seen evaluation sets (all 30 and messy 8, FAKE) and every case of the
//! independent reviews (`letter_language_cases.txt`).

use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

/// The share of common-English words above which a letter is English, and below which it is not.
const ENGLISH_SHARE: f64 = 0.55;
const OTHER_SHARE: f64 = 0.25;
/// The length that makes a text prose rather than a table or a line.
const PROSE_WORDS: usize = 40;
/// At most this many different words are looked up (a 1 MiB letter stays fast; the first part
/// of a letter tells its language).
const MAX_DISTINCT: usize = 3_000;
/// Longer "words" (encoded data, joined-up text) do not count; the longest word on the lists used
/// has 22 letters, and zxcvbn's work grows with the square of the length.
const MAX_WORD_CHARS: usize = 22;
/// Drug name endings: these words are on no list in any language and do not count either way
/// (a word 2 letters longer than its ending, or an ending of 5 letters or more on its own, like
/// "statin": "vir" alone is an Afrikaans word).
const DRUG_ENDINGS: &[&str] = &[
    "pril",
    "olol",
    "statin",
    "sartan",
    "mab",
    "azole",
    "mycin",
    "cillin",
    "formin",
    "oxacin",
    "cycline",
    "tidine",
    "prazole",
    "dipine",
    "parin",
    "lukast",
    "gliptin",
    "gliflozin",
    "semide",
    "thiazide",
    "zepam",
    "zolam",
    "triptan",
    "caine",
    "vir",
    "xaban",
    "gatran",
    "setron",
    "dronate",
    "profen",
    "proxen",
    "ophen",
];

/// English clinical shorthand: a line of capitalised abbreviations counts as English only when it
/// carries one of these (as a whole token, case as written), or "c/o" or "f/u". Other languages
/// write their own shorthand in capitals too ("1 CP MATIN SOIR", "DOLOR SOS").
const SHORTHAND_MARKERS: &[&str] = &[
    "PO", "BID", "TID", "QID", "PRN", "HS", "QHS", "OD", "QD", "QAM", "QPM", "Rx", "Hx", "Dx",
    "Sx", "Tx", "SOB", "NKDA",
];

/// Whether `page` carries an English shorthand marker (see [`SHORTHAND_MARKERS`]).
fn has_shorthand_marker(page: &str) -> bool {
    if page
        .split(|c: char| !c.is_ascii_alphabetic())
        .any(|token| SHORTHAND_MARKERS.contains(&token))
    {
        return true;
    }
    let lower = page.to_lowercase();
    ["c/o", "f/u"].iter().any(|marker| {
        lower.match_indices(marker).any(|(at, _)| {
            let before = lower[..at].chars().next_back();
            let after = lower[at + marker.len()..].chars().next();
            !before.is_some_and(|c| c.is_ascii_alphabetic())
                && !after.is_some_and(|c| c.is_ascii_alphabetic())
        })
    })
}

/// Other languages' function words: their votes break the tie in the middle band and can veto the
/// high band, and they are never English hits (none of these languages is summarised yet). No word here is
/// also an ordinary English word (checked against the common-English list zxcvbn ships, top 20,000,
/// and by hand: plus, pour, favor, die, word, care, par, pas, con, pro, van, pan were removed).
const RIVALS: &[&[&str]] = &[
    // French
    &[
        "bonjour",
        "bien",
        "mois",
        "merci",
        "aussi",
        "tous",
        "avez",
        "avons",
        "sans",
        "chez",
        "encore",
        "depuis",
        "suivi",
        "rien",
        "les",
        "des",
        "est",
        "avec",
        "sur",
        "dans",
        "une",
        "aux",
        "vous",
        "votre",
        "vos",
        "lorsque",
        "veuillez",
        "sera",
        "ont",
        "doit",
        "être",
        "que",
        "qui",
        "mais",
        "nous",
        "sont",
        "cette",
        "ces",
        "leur",
        "médecin",
        "comprimé",
        "jour",
        "fois",
        "semaines",
        "rendez",
        "matin",
        "soir",
        "repas",
        "apres",
    ],
    // Spanish
    &[
        "resultados",
        "normales",
        "tres",
        "meses",
        "cada",
        "horas",
        "tomar",
        "veces",
        "sin",
        "hoy",
        "bien",
        "años",
        "los",
        "las",
        "del",
        "para",
        "una",
        "por",
        "usted",
        "cuando",
        "será",
        "debe",
        "que",
        "pero",
        "como",
        "este",
        "esta",
        "días",
        "semanas",
        "médico",
        "también",
        "mes",
        "noche",
        "dolor",
        "cita",
    ],
    // Portuguese
    &[
        "resultados",
        "tomar",
        "cada",
        "horas",
        "meses",
        "vezes",
        "sem",
        "hoje",
        "bem",
        "anos",
        "para",
        "com",
        "uma",
        "por",
        "você",
        "seu",
        "sua",
        "não",
        "quando",
        "será",
        "deve",
        "que",
        "mas",
        "como",
        "este",
        "esta",
        "dias",
        "semanas",
        "médico",
        "também",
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
        "della",
        "delle",
        "degli",
        "dei",
        "una",
        "non",
        "che",
        "sono",
        "del",
        "alla",
        "nella",
        "questo",
        "questa",
        "giorni",
        "settimane",
        "medico",
        "anche",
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
        "ikke", "det", "med", "til", "som", "har", "vil", "eller", "etter", "dager", "uker", "lege",
    ],
    // Swedish
    &[
        "och", "inte", "att", "med", "som", "har", "eller", "efter", "dagar", "veckor", "läkare",
    ],
    // Afrikaans
    &[
        "nie", "het", "vir", "ook", "dat", "ons", "hulle", "wat", "gaan", "moet", "sal", "daar",
        "oor", "maande", "weke", "dokter", "pyn", "bly", "elke", "toets", "neem", "ete", "kliniek",
        "weer", "hom", "gesien", "bors",
    ],
    // Catalan
    &["els", "les", "amb", "una", "que", "del", "dels"],
    // Czech
    &["který", "není", "jsou", "nebo", "také", "lékař"],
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
    &["este", "pentru", "sunt", "din", "sau", "medic"],
];

/// Whether a letter is a Latin-script letter (ASCII letters, Latin-1 and the Latin Extended
/// blocks, and the Latin Extended Additional block).
fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c as u32, 0x00C0..=0x024F | 0x1E00..=0x1EFF)
}

/// Whether `word` (lower case, letters only) is on the common-English list zxcvbn ships: its best
/// reading is one whole-word entry of the English list (first 10,000) or the film and TV list,
/// neither reversed nor with look-alike letters. zxcvbn keeps its dictionary type private, so its
/// name is read through `Debug`; a zxcvbn version that renames it fails the tests, never silently.
fn common_english(word: &str) -> bool {
    use zxcvbn::matching::patterns::MatchPattern;
    let entropy = zxcvbn::zxcvbn(word, &[]);
    let [only] = entropy.sequence() else {
        return false;
    };
    if only.i != 0 || only.j + 1 != word.chars().count() {
        return false;
    }
    match &only.pattern {
        MatchPattern::Dictionary(entry) if !entry.reversed && !entry.l33t => {
            match format!("{:?}", entry.dictionary_name).as_str() {
                "UsTvAndFilm" => true,
                "English" => entry.rank <= 10_000,
                _ => false,
            }
        }
        _ => false,
    }
}

/// Whether the letter whose pages are `pages` is in English (see the module docs).
pub(crate) fn english_enough<'a>(pages: impl IntoIterator<Item = &'a str>) -> bool {
    let (mut letters, mut latin, mut digits) = (0usize, 0usize, 0usize);
    let (mut words, mut hits, mut accented) = (0usize, 0usize, 0usize);
    // Every counted word that is not a hit is a short capitalised abbreviation (SOB, BID, ASA).
    let mut abbreviations_only = true;
    let mut shorthand_marker = false;
    let mut seen: HashMap<String, bool> = HashMap::new();
    let mut rivals = vec![0usize; RIVALS.len()];
    for page in pages {
        // Composed form: a letter and its accent are one character, so a word is not split there.
        let page: String = page.nfc().collect();
        shorthand_marker = shorthand_marker || has_shorthand_marker(&page);
        for c in page.chars() {
            if c.is_alphabetic() {
                letters += 1;
                latin += usize::from(is_latin(c));
            } else if c.is_ascii_digit() {
                digits += 1;
            }
        }
        for raw in page
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty())
        {
            if raw.chars().next().is_some_and(char::is_lowercase) && !raw.is_ascii() {
                accented += 1;
            }
            let length = raw.chars().count();
            if length < 3 {
                continue;
            }
            let word = raw.to_lowercase();
            let drug = DRUG_ENDINGS.iter().any(|ending| {
                word.ends_with(ending)
                    && (length >= ending.len() + 2 || (length == ending.len() && length >= 5))
            });
            if length > MAX_WORD_CHARS || drug {
                continue;
            }
            let known = match seen.get(&word) {
                Some(known) => *known,
                None if seen.len() < MAX_DISTINCT => {
                    // A word another language uses too (vous, merci, die) is never an English hit.
                    let rival_word = RIVALS.iter().any(|list| list.contains(&word.as_str()));
                    let known = !rival_word && common_english(&word);
                    seen.insert(word.clone(), known);
                    known
                }
                // Past the cap a new word is not looked up and counts neither way, nor as a vote.
                None => continue,
            };
            for (at, list) in RIVALS.iter().enumerate() {
                rivals[at] += usize::from(list.contains(&word.as_str()));
            }
            words += 1;
            hits += usize::from(known);
            if !known && !(length <= 5 && raw.chars().all(|c| c.is_uppercase())) {
                abbreviations_only = false;
            }
        }
    }
    if letters > 0 && latin * 5 < letters * 4 {
        return false;
    }
    let rival = rivals.iter().copied().max().unwrap_or(0).max(accented);
    let distinct_hits = seen.values().filter(|known| **known).count();
    if words <= 2 {
        return hits >= 1 || rival == 0;
    }
    let share = hits as f64 / words as f64;
    // High share: English, unless another language votes strongly too (cognate-heavy text).
    if share >= ENGLISH_SHARE && distinct_hits >= 2 && hits >= 2 * rival {
        return true;
    }
    // A short line of abbreviations and drug names with no other language in it and an English
    // shorthand marker ("Pt c/o SOB. Rx: ASA 81 mg PO OD, metoprolol 25 mg BID") is English.
    if words < PROSE_WORDS && rival == 0 && abbreviations_only && shorthand_marker {
        return true;
    }
    if share <= OTHER_SHARE {
        // Only a short table of results with no word on any list: digits for a quarter of the
        // letters, and nothing that says another language.
        return words < PROSE_WORDS && hits == 0 && rival == 0 && digits * 4 >= letters;
    }
    // The middle band: at least 2 different common words, and twice the other language's votes.
    distinct_hits >= 2 && hits >= 2 * rival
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
        for line in table
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        {
            let (want, text) = line.split_once('|').unwrap();
            let pages: Vec<&str> = text.split("\\f").collect();
            assert_eq!(
                english_enough(pages.iter().copied()),
                want == "en",
                "{line}"
            );
            checked += 1;
        }
        assert!(checked >= 53, "{checked}");
    }

    /// zxcvbn's lists answer as expected: common English words are found, other languages' words
    /// and drug names are not (a zxcvbn update that renames its dictionaries fails here).
    #[test]
    fn the_common_english_list_is_read_through_zxcvbn() {
        for word in [
            "the", "patient", "follow", "findings", "normal", "swelling", "heart",
        ] {
            assert!(common_english(word), "{word}");
        }
        for word in ["bonjour", "sehari", "resultados", "ramipril", "zzqx"] {
            assert!(!common_english(word), "{word}");
        }
        // Both lists are read: one word from each, by the dictionary zxcvbn names.
        for (word, list) in [("patient", "UsTvAndFilm"), ("findings", "English")] {
            let entropy = zxcvbn::zxcvbn(word, &[]);
            let [only] = entropy.sequence() else {
                panic!("{word}: more than one match");
            };
            let zxcvbn::matching::patterns::MatchPattern::Dictionary(entry) = &only.pattern else {
                panic!("{word}: not a dictionary match");
            };
            assert_eq!(format!("{:?}", entry.dictionary_name), list, "{word}");
        }
    }

    /// A letter carrying a long run of letters (encoded data) is still judged on its words, and fast.
    #[test]
    fn long_runs_of_letters_do_not_count() {
        // Letters only, so the run is one word (digits would split it into many short ones).
        let blob = "QUJDREVGRhJSktMTUPUFFSURVVldYWVo".repeat(3_000);
        let started = std::time::Instant::now();
        assert!(english_enough([format!(
            "Patient seen today. Continue current plan. {blob}"
        )
        .as_str()]));
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn letters_in_another_script_are_not_english() {
        assert!(!english_enough([
            "FAKE 请在饭后服用一片药。如果发烧，请联系诊所。the and of"
        ]));
        assert!(!english_enough([
            "FAKE Принимайте по одной таблетке после еды. the and"
        ]));
    }

    #[test]
    fn decomposed_accents_count_as_one_word() {
        // "re\u{301}sultat" (e + combining accent) is one accented word, not "r", "e" and "sultat".
        let decomposed = "Votre re\u{301}sultat est pre\u{302}t. Veuillez nous appeler.";
        assert!(!english_enough([decomposed]));
    }
}
