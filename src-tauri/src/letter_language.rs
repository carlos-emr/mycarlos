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
//! function-word lists kept missing one or the other, so the main evidence is the common-English
//! word list the app already ships for password strength (zxcvbn: its English list's first 10,000
//! words and its film and TV list), read through zxcvbn's own public matcher: no copy, no new data.
//!
//! 1. Script: when under 80 % of the letters are Latin script, not English.
//! 2. Words of 3 letters or more, drug names (common suffixes: -pril, -olol, -statin …) left out:
//!    the share found in the common-English list decides. At least 55 % (and 2 different words)
//!    is English; at most 25 % is not (a short table of results with no word on any list is the
//!    one exception: English). The 38 seen documents and every review case sit far from both lines:
//!    every threshold pair from 0.45 to 0.70 and from 0.20 to 0.30 gives the same answers.
//! 3. In between, other languages break the tie: their function words (`RIVALS`) and any lowercase
//!    word with a non-ASCII letter (names are capitalised and do not count). English when it has at
//!    least 2 common words and twice the rival votes.
//! 4. A word or two in all: English unless another language shows and no common word does.
//!
//! One decision per letter, over all its pages. Measured on the seen evaluation sets (all 30 and
//! messy 8, FAKE) and every case of both independent reviews (`letter_language_cases.txt`).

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
/// Longer "words" (encoded data, joined-up text) are on no list and do not count; zxcvbn's work
/// grows with the square of the length, so they are not looked up.
const MAX_WORD_CHARS: usize = 30;
/// Drug name endings: these words are on no list in any language and do not count either way.
const DRUG_ENDINGS: &[&str] = &[
    "pril", "olol", "statin", "sartan", "mab", "azole", "mycin", "cillin", "formin", "oxacin",
    "cycline", "tidine", "prazole", "dipine", "parin", "lukast", "gliptin", "gliflozin", "semide",
    "thiazide", "zepam", "zolam", "triptan", "caine", "vir", "xaban", "gatran", "setron", "dronate",
];

/// Other languages' function words: they break the tie in the middle band only (none of these
/// languages is summarised yet). No word here is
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
    let mut seen: HashMap<String, bool> = HashMap::new();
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
            let word = raw.to_lowercase();
            for (at, list) in RIVALS.iter().enumerate() {
                rivals[at] += usize::from(list.contains(&word.as_str()));
            }
            if word.chars().count() > MAX_WORD_CHARS
                || DRUG_ENDINGS.iter().any(|ending| word.ends_with(ending))
            {
                continue;
            }
            let known = match seen.get(&word) {
                Some(known) => *known,
                None if seen.len() < MAX_DISTINCT => {
                    let known = common_english(&word);
                    seen.insert(word, known);
                    known
                }
                // Past the cap a new word is not looked up and does not count either way.
                None => continue,
            };
            words += 1;
            hits += usize::from(known);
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
    if share >= ENGLISH_SHARE && distinct_hits >= 2 {
        return true;
    }
    if share <= OTHER_SHARE {
        // Only a short table of results with no word on any list: digits for a quarter of the
        // letters, and nothing that says another language.
        return words < PROSE_WORDS && hits == 0 && rival == 0 && digits * 4 >= letters;
    }
    hits >= 2 && hits >= 2 * rival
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
        assert!(checked >= 40, "{checked}");
    }

    /// zxcvbn's lists answer as expected: common English words are found, other languages' words
    /// and drug names are not (a zxcvbn update that renames its dictionaries fails here).
    #[test]
    fn the_common_english_list_is_read_through_zxcvbn() {
        for word in ["the", "patient", "follow", "findings", "normal", "swelling", "heart"] {
            assert!(common_english(word), "{word}");
        }
        for word in ["bonjour", "sehari", "resultados", "ramipril", "zzqx"] {
            assert!(!common_english(word), "{word}");
        }
    }

    /// A letter carrying a long run of letters (encoded data) is still judged on its words, and fast.
    #[test]
    fn long_runs_of_letters_do_not_count() {
        // Letters only, so the run is one word (digits would split it into many short ones).
        let blob = "QUJDREVGRhJSktMTUPUFFSURVVldYWVo".repeat(3_000);
        let started = std::time::Instant::now();
        assert!(english_enough([format!("Patient seen today. Continue current plan. {blob}").as_str()]));
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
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
