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
//! 2. Words of 3 to 22 letters, drug names (endings -pril, -olol, -statin …) and the evaluation's
//!    "FAKE" marker left out. English only on English word evidence: more than 30 % of them
//!    common-English hits, at least 2 different hits, and 4 times the votes of any other language
//!    (its function words in `RIVALS`, and lowercase words with a non-ASCII letter). On the seen
//!    letters English is at 0.56 or more with at least 15 hits per vote; other languages at 0.22 or
//!    less with at most 0.83.
//! 3. Every page of 40 counted words or more must pass on its own, and the whole letter must pass.
//!    So an English fax cover or confidentiality notice cannot carry a page in another language;
//!    a short page (a few lines of results, an address) rides with the letter.
//! 4. Shorthand ("Pt c/o SOB. Rx: ASA 81 mg PO OD"), a table of results or a word or two is never
//!    English on its own: other languages write the same shorthand (Dx, Rx, PO, OD, TA, ECG).
//! 5. A refusal says why (`LetterLanguage`): another language (its script, or 2 or more of its
//!    votes in the part that failed), or English could not be confirmed (no such evidence).
//!
//! Known limits (stated, not fixed): a page in another language whose long English notice is on
//! the SAME page can still be accepted (pages are the unit, not paragraphs); English made only of
//! words on the password and name lists ("Doctor test cancer mother") is refused, as is a letter of
//! results or shorthand only (refused as "could not confirm English").
//! Measured on the seen evaluation sets (all 30 and messy 8, FAKE) and every case of the
//! independent reviews (`letter_language_cases.txt`).

use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

/// The share of common-English words a letter (and each long page) must have more than to be
/// English. On the seen letters English starts at 0.56 and other languages end at 0.22.
const SHARE_LINE: f64 = 0.30;
/// An English letter needs this many common-English hits for every vote of another language. On
/// the seen letters English has at least 15 per vote and other languages at most 0.83.
const RIVAL_FACTOR: usize = 4;
/// A page with at least this many counted words must pass on its own: an English cover sheet or
/// confidentiality notice cannot carry a page in another language.
const LONG_PAGE_WORDS: usize = 40;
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

/// Other languages' function words: an English letter needs twice their votes, and they are
/// never English hits (none of these languages is summarised yet). No word here is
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
        "dan", "yang", "pasien", "dosis", "untuk", "dengan", "tidak", "ini", "itu", "ada", "akan",
        "dari", "pada", "saya",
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

/// What the check found: an English letter, a letter in another language, or a letter whose words
/// cannot show it is English (a page of results, an address, shorthand only). The two refusals
/// let the patient's message say which.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LetterLanguage {
    English,
    Other,
    Unconfirmed,
}

/// The counts of one page, or of a whole letter.
#[derive(Default)]
struct Tally {
    letters: usize,
    latin: usize,
    words: usize,
    hits: usize,
    accented: usize,
    rivals: Vec<usize>,
    distinct: HashSet<String>,
}

impl Tally {
    fn add(&mut self, page: &Tally) {
        self.letters += page.letters;
        self.latin += page.latin;
        self.words += page.words;
        self.hits += page.hits;
        self.accented += page.accented;
        self.rivals.resize(RIVALS.len(), 0);
        for (sum, votes) in self.rivals.iter_mut().zip(&page.rivals) {
            *sum += votes;
        }
        self.distinct.extend(page.distinct.iter().cloned());
    }

    /// The strongest other language's votes (its listed words, or lowercase accented words).
    fn rival(&self) -> usize {
        self.rivals
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
            .max(self.accented)
    }

    fn latin_script(&self) -> bool {
        self.letters == 0 || self.latin * 5 >= self.letters * 4
    }

    /// English only on English word evidence: a share of common-English words over the line, at
    /// least 2 different ones, and [`RIVAL_FACTOR`] times the other languages' votes.
    fn english(&self) -> bool {
        self.latin_script()
            && self.words > 0
            && self.hits as f64 / self.words as f64 > SHARE_LINE
            && self.distinct.len() >= 2
            && self.hits >= RIVAL_FACTOR * self.rival()
    }

    /// Why it is not English: another language shows (its script, or 2 or more of its votes), or
    /// nothing shows it is English.
    fn refusal(&self) -> LetterLanguage {
        if !self.latin_script() || self.rival() >= 2 {
            LetterLanguage::Other
        } else {
            LetterLanguage::Unconfirmed
        }
    }
}

/// Whether the letter whose pages are `pages` is in English (see the module docs). Tests only: the
/// app and the harness read [`letter_language`], which also says why a letter is refused.
#[cfg(test)]
pub(crate) fn english_enough<'a>(pages: impl IntoIterator<Item = &'a str>) -> bool {
    letter_language(pages) == LetterLanguage::English
}

/// The letter's language as the check finds it (see the module docs): each page of at least
/// [`LONG_PAGE_WORDS`] counted words must be English on its own, and the whole letter must be.
pub(crate) fn letter_language<'a>(pages: impl IntoIterator<Item = &'a str>) -> LetterLanguage {
    let mut seen: HashMap<String, bool> = HashMap::new();
    let mut letter = Tally::default();
    let mut failed_page: Option<LetterLanguage> = None;
    for page in pages {
        let tally = page_tally(page, &mut seen);
        if failed_page.is_none() && tally.words >= LONG_PAGE_WORDS && !tally.english() {
            failed_page = Some(tally.refusal());
        }
        letter.add(&tally);
    }
    if let Some(refusal) = failed_page {
        return refusal;
    }
    if letter.english() {
        LetterLanguage::English
    } else {
        letter.refusal()
    }
}

/// One page's counts. `seen` keeps each word's lookup for the whole letter (at most
/// [`MAX_DISTINCT`] words are looked up).
fn page_tally(page: &str, seen: &mut HashMap<String, bool>) -> Tally {
    let mut tally = Tally {
        rivals: vec![0; RIVALS.len()],
        ..Tally::default()
    };
    // Composed form: a letter and its accent are one character, so a word is not split there.
    let page: String = page.nfc().collect();
    for c in page.chars().filter(|c| c.is_alphabetic()) {
        tally.letters += 1;
        tally.latin += usize::from(is_latin(c));
    }
    for raw in page
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
    {
        if raw.chars().next().is_some_and(char::is_lowercase) && !raw.is_ascii() {
            tally.accented += 1;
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
        // "FAKE" marks the evaluation's synthetic letters; it says nothing about the language.
        if word == "fake" || length > MAX_WORD_CHARS || drug {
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
            tally.rivals[at] += usize::from(list.contains(&word.as_str()));
        }
        tally.words += 1;
        if known {
            tally.hits += 1;
            tally.distinct.insert(word);
        }
    }
    tally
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
            let got = letter_language(pages.iter().copied());
            match want {
                "en" => assert_eq!(got, LetterLanguage::English, "{line}"),
                "no" => assert_ne!(got, LetterLanguage::English, "{line}"),
                "other" => assert_eq!(got, LetterLanguage::Other, "{line}"),
                "unconfirmed" => assert_eq!(got, LetterLanguage::Unconfirmed, "{line}"),
                _ => panic!("unknown mark in {line}"),
            }
            checked += 1;
        }
        assert!(checked >= 85, "{checked}");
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
