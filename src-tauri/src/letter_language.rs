//! Is a letter written in English? The first release summarises English letters only (Ben, 17 Nov
//! 2026): the safety steps and the graded evaluation cover English letters, and a summary of a
//! letter in another language is a separate piece of work with its own graded round.
//!
//! A deterministic, model-free check on the text the reader sends, run before the model starts
//! (`ai_summarize`) and recorded by the evaluation harness, so "in scope" means the same thing in
//! both (`model_engine_testing::letter_is_english`). Std only.
//!
//! 1. Script: when under 80 % of the letters are Latin script, not English.
//! 2. Votes: each word that is a common function word of English, French, Spanish, Portuguese,
//!    Polish or German votes for that language (a word in several lists votes for each).
//! 3. English when English has at least [`ENOUGH`] votes and at least 1.5 times the best other
//!    language. With little evidence (every language under [`ENOUGH`]: a short line of results),
//!    English when it has more votes than every other language.
//!
//! One decision per letter, over all its pages: a bilingual letter goes by its majority.
//! Measured on the seen evaluation sets (all 30 and messy 8, FAKE): 38 of 38 right
//! (THREAT_MODEL AI-05 and docs: the English-letters scope note).

/// Votes a language needs before the margin rule applies.
const ENOUGH: usize = 5;

const ENGLISH: &[&str] = &[
    "the", "and", "of", "to", "in", "is", "for", "with", "on", "at", "by", "from", "be", "are",
    "was", "were", "your", "you", "this", "that", "it", "as", "or", "an", "a", "not", "no", "if",
    "when", "please", "patient", "will", "has", "have", "should",
];
const FRENCH: &[&str] = &[
    "le", "la", "les", "des", "du", "de", "et", "est", "pour", "avec", "sur", "dans", "une", "un",
    "au", "aux", "vous", "votre", "pas", "ne", "si", "lorsque", "veuillez", "patient", "sera",
    "ont", "doit", "être",
];
const SPANISH: &[&str] = &[
    "el", "la", "los", "las", "de", "del", "y", "es", "para", "con", "en", "una", "un", "por",
    "usted", "su", "no", "si", "cuando", "favor", "paciente", "será", "debe",
];
const PORTUGUESE: &[&str] = &[
    "o", "a", "os", "as", "de", "do", "da", "e", "é", "para", "com", "em", "uma", "um", "por",
    "você", "seu", "sua", "não", "se", "quando", "paciente", "será", "deve",
];
const POLISH: &[&str] = &[
    "i", "w", "z", "na", "do", "się", "nie", "jest", "to", "że", "jak", "od", "pan", "pani", "lub",
    "oraz", "dla", "po", "przy",
];
const GERMAN: &[&str] = &[
    "der", "die", "das", "und", "ist", "für", "mit", "auf", "in", "ein", "eine", "nicht", "sie",
    "ihr", "wenn", "bitte", "patient", "wird",
];

/// The words of `text`: runs of letters, lower-cased.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

/// Whether a letter is a Latin-script letter (ASCII letters, Latin-1 and the Latin Extended
/// blocks, and the Latin Extended Additional block).
fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(c as u32, 0x00C0..=0x024F | 0x1E00..=0x1EFF)
}

/// Whether the letter whose pages are `pages` is in English (see the module docs).
pub(crate) fn english_enough<'a>(pages: impl IntoIterator<Item = &'a str>) -> bool {
    let (mut letters, mut latin) = (0usize, 0usize);
    let mut votes = [0usize; 6];
    let lists = [ENGLISH, FRENCH, SPANISH, PORTUGUESE, POLISH, GERMAN];
    for page in pages {
        for c in page.chars().filter(|c| c.is_alphabetic()) {
            letters += 1;
            latin += usize::from(is_latin(c));
        }
        for word in words(page) {
            for (at, list) in lists.iter().enumerate() {
                if list.contains(&word.as_str()) {
                    votes[at] += 1;
                }
            }
        }
    }
    if letters > 0 && latin * 5 < letters * 4 {
        return false;
    }
    let english = votes[0];
    let other = votes[1..].iter().copied().max().unwrap_or(0);
    if english >= ENOUGH {
        // 1.5 times, in whole numbers.
        english * 2 >= other * 3
    } else {
        other < ENOUGH && english > other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seen evaluation documents in the repository (FAKE): the 18 harness documents and the 12
    /// fixtures, each with its own `lang`. Every one must be judged as its `lang` says.
    #[test]
    fn every_seen_evaluation_document_is_judged_as_its_language() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/summary-evaluation");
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

    #[test]
    fn a_short_english_line_counts_as_english_and_a_short_line_in_another_language_does_not() {
        // Little evidence: English only with more English function words than any other.
        assert!(english_enough(["Take one tablet with food. FAKE potassium 5.4 high."]));
        assert!(!english_enough(["Prendre un comprimé avec le repas. FAKE potassium 5,4."]));
        // No function words at all (a bare table): not English, nothing to go on.
        assert!(!english_enough(["FAKE K 5.4 mmol/L Na 140 Cr 88"]));
    }

    #[test]
    fn a_bilingual_letter_goes_by_its_majority() {
        let english = "FAKE. Please take the tablet in the morning and call the clinic if you have a fever. \
                       The results are normal and you should see your doctor in two weeks.";
        let french = "FAKE. Veuillez prendre le comprimé le matin.";
        assert!(english_enough([english, french]));
        let more_french = "FAKE. Veuillez prendre le comprimé le matin et appeler la clinique si vous avez \
                           de la fièvre. Les résultats sont normaux et vous devez voir votre médecin dans \
                           deux semaines pour le suivi de la pression.";
        assert!(!english_enough(["FAKE. Please call the clinic.", more_french]));
    }

    #[test]
    fn letters_in_another_script_are_not_english() {
        assert!(!english_enough(["FAKE 请在饭后服用一片药。如果发烧，请联系诊所。the and of"]));
        assert!(!english_enough(["FAKE Принимайте по одной таблетке после еды. the and"]));
    }

    #[test]
    fn ocr_noise_does_not_make_a_letter_english_or_stop_an_english_one() {
        let noise = "FAKE ~~l1l |||| ,,;; rnrn ii ll 0O0 __ ¦¦ ";
        let english = "FAKE. Please take the tablet with food and call the clinic if you have a fever.";
        assert!(english_enough([english, noise]));
        assert!(!english_enough([noise]));
    }
}
