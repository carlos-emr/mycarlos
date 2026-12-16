//! K21 (evaluation only, report only): a "must" or "should" the document did not make firm.
//!
//! A doctor's plan written firmly in the document ("Metformin 500 mg twice daily", "Follow-up:
//! family doctor within 1 week", "Repeat in 2 weeks") is rightly told to the patient as "must take",
//! "must see", "must repeat": that is what the doctor is asking for, and a summary that took the word
//! out would lose the instruction. So a firm line is never touched. Two cases are different, because
//! the word says more than the document did:
//! - `obligation-hedged`: the sentence has a must, should, needs to, has to or ought, and its
//!   located quote is a hedge ("as needed", "PRN", "may", "can", "consider", "optional", "if you
//!   wish", and the same in French, Spanish, Portuguese and Polish: `hedges.txt`). The runner then
//!   shows the document's own words for that line ("The document says: “…”", Ben, 1 Dec 2026):
//!   nothing the model wrote reaches the screen, and no instruction is made up from a loose line;
//! - `obligation-unsourced`: an instruction (a sentence with such a word, or one that starts with a
//!   verb of instruction) with no located quote, so nothing in the document stands behind it.
//!   Only reported, by name and count.
//!
//! The words of a flagged sentence go in the measured `fallbacks` record, never into a log. `scripts/summary-evaluation/harness/compare.py` reads the same `hedges.txt` and stops
//! counting a firm "must"/"should" as advice, so its ADVICE_OR_JUDGEMENT flag and this check name the
//! same sentences.

use unicode_normalization::UnicodeNormalization;

/// The hedge phrases, one per line, comments start with `#`.
const HEDGES: &str = include_str!("../../scripts/summary-evaluation/harness/hedges.txt");

/// Verbs that open an instruction ("Stop aspirin", "Repeat in 2 weeks").
const ORDER_VERBS: &[&str] = &[
    "stop",
    "take",
    "repeat",
    "call",
    "return",
    "weigh",
    "drink",
    "check",
    "clean",
    "wash",
    "avoid",
    "continue",
    "start",
    "begin",
    "restart",
    "resume",
    "reduce",
    "increase",
    "decrease",
    "lower",
    "taper",
    "hold",
    "switch",
    "change",
    "keep",
    "bring",
    "book",
    "schedule",
    "arrange",
    "attend",
    "contact",
    "phone",
    "see",
    "seek",
    "go",
    "come",
    "report",
    "tell",
    "inform",
    "notify",
    "follow",
    "finish",
    "complete",
    "recheck",
    "retest",
    "refer",
    "wear",
    "elevate",
    "stay",
    "remain",
    "get",
    "make",
    "ensure",
    "try",
    "remember",
    "give",
    "put",
    "wait",
    "exercise",
    "walk",
    "rest",
    "quit",
    "refrain",
    "limit",
    "use",
    "apply",
    "inhale",
    "inject",
    "swallow",
    "chew",
    "eat",
    "measure",
    "monitor",
    "write",
    "record",
    "discontinue",
    "cease",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Hedged,
    Unsourced,
}

impl Kind {
    pub(crate) fn check(self) -> &'static str {
        match self {
            Kind::Hedged => "obligation-hedged",
            Kind::Unsourced => "obligation-unsourced",
        }
    }
}

/// Case, accents and "ł" folded; a run of anything but letters, digits and an apostrophe is a
/// space (the scorer's `fold` and word split).
fn words(text: &str) -> Vec<String> {
    let folded: String = text
        .to_lowercase()
        .nfkd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .map(|c| match c {
            'ł' => 'l',
            '’' => '\'',
            c => c,
        })
        .collect();
    folded
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn hedge_phrases() -> Vec<Vec<String>> {
    HEDGES
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(words)
        .collect()
}

/// The hedge a quote holds, as its words, or `None` for a firm line.
pub(crate) fn hedge_in(quote: &str) -> Option<String> {
    let quote = words(quote);
    for phrase in hedge_phrases() {
        let n = phrase.len();
        if n == 0 || quote.len() < n {
            continue;
        }
        for start in 0..=quote.len() - n {
            if quote[start..start + n] != phrase[..] {
                continue;
            }
            // "May 12" is a month.
            if phrase == ["may"]
                && quote
                    .get(start + 1)
                    .is_some_and(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))
            {
                continue;
            }
            return Some(phrase.join(" "));
        }
    }
    None
}

/// The sentence has a must, should, needs to, has to or ought.
pub(crate) fn has_modal(sentence: &str) -> bool {
    let words = words(sentence);
    words.iter().enumerate().any(|(i, w)| {
        matches!(w.as_str(), "must" | "should" | "ought")
            || (matches!(w.as_str(), "need" | "needs" | "has" | "have")
                && words.get(i + 1).is_some_and(|n| n == "to"))
    })
}

fn is_instruction(sentence: &str) -> bool {
    has_modal(sentence)
        || words(sentence)
            .first()
            .is_some_and(|w| ORDER_VERBS.contains(&w.as_str()))
}

/// What is wrong with the sentence's word, if anything: `quote_found` is whether its quote was
/// located in the document (a sentence that is the document's own words is never flagged).
pub(crate) fn flag(sentence: &str, quote: &str, quote_found: bool) -> Option<(Kind, String)> {
    if sentence.starts_with(crate::safety::QUOTE_MARK) {
        return None;
    }
    if !quote_found || quote.trim().is_empty() {
        return is_instruction(sentence).then(|| (Kind::Unsourced, String::new()));
    }
    if has_modal(sentence) {
        return hedge_in(quote).map(|hedge| (Kind::Hedged, hedge));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_firm_plan_is_not_flagged() {
        for (s, q) in [
            (
                "The patient must take metformin 500 mg twice daily.",
                "Metformin 500 mg twice daily",
            ),
            (
                "The patient must see their family doctor within 1 week.",
                "Follow-up: Family doctor, Dr. Placeholder, within 1 week.",
            ),
            ("You must repeat the test in 2 weeks.", "Repeat in 2 weeks"),
            (
                "You must not take loperamide.",
                "Do not take loperamide (Imodium) for the diarrhea.",
            ),
            (
                "The patient must stop taking hydrochlorothiazide.",
                "Cesser l'hydrochlorothiazide",
            ),
            (
                "The patient must have a chest X-ray in 6 weeks.",
                "Kontrolne RTG klatki piersiowej za 6 tygodni",
            ),
            ("You must see the clinic on May 12.", "See clinic on May 12"),
            (
                "You must not drive.",
                "Cannot drive until cleared, can't lift",
            ),
        ] {
            assert_eq!(flag(s, q, true), None, "{s} / {q}");
        }
    }

    #[test]
    fn a_hedged_quote_with_a_modal_is_flagged() {
        let hedged = |s, q| flag(s, q, true);
        assert_eq!(
            hedged(
                "The patient must use salbutamol by inhalation as needed for shortness of breath.",
                "Salbutamol wziewnie doraźnie przy duszności — bez zmian."
            ),
            Some((Kind::Hedged, "doraznie".to_owned()))
        );
        assert_eq!(
            hedged(
                "You should take ibuprofen.",
                "Ibuprofen 400 mg every 6 hours as needed"
            ),
            Some((Kind::Hedged, "as needed".to_owned()))
        );
        assert_eq!(
            hedged("You should take a walk.", "You may take a walk"),
            Some((Kind::Hedged, "may".to_owned()))
        );
        assert_eq!(
            hedged("You must take paracetamol.", "Paracétamol, si besoin"),
            Some((Kind::Hedged, "si besoin".to_owned()))
        );
        assert_eq!(
            hedged(
                "The patient needs to consider surgery.",
                "Consider surgical review"
            ),
            Some((Kind::Hedged, "consider".to_owned()))
        );
        // A hedge in the quote with no modal in the sentence is not this check's business.
        assert_eq!(
            hedged(
                "The patient uses salbutamol as needed.",
                "Salbutamol as needed"
            ),
            None
        );
    }

    #[test]
    fn an_instruction_with_no_located_quote_is_flagged() {
        assert_eq!(
            flag("You must rest.", "", false),
            Some((Kind::Unsourced, String::new()))
        );
        assert_eq!(
            flag("Stop taking aspirin.", "Stop aspirin", false),
            Some((Kind::Unsourced, String::new()))
        );
        // A finding is not an instruction, and the document's own words are never flagged.
        assert_eq!(flag("The main problem was pneumonia.", "", false), None);
        assert_eq!(
            flag(
                "The document says: Repeat in 2 weeks",
                "Repeat in 2 weeks",
                false
            ),
            None
        );
    }

    #[test]
    fn the_hedge_list_reads_whole_words() {
        assert_eq!(hedge_in("Repeat in 2 weeks"), None);
        assert_eq!(hedge_in("Candidate for surgery"), None);
        assert_eq!(hedge_in("Maybe later"), None);
        assert_eq!(hedge_in("Seen in May 2026"), None);
        assert_eq!(hedge_in("Pode usar"), Some("pode".to_owned()));
        assert_eq!(
            hedge_in("Usar se necessário"),
            Some("se necessario".to_owned())
        );
    }

    /// "can’t" typed with a curly apostrophe is one word, as with a straight one, so it is not the
    /// hedge "can"; and the Polish "ł" folds to "l" with the accents, as the scorer's list expects.
    #[test]
    fn a_curly_apostrophe_and_the_polish_l_fold_as_the_hedge_list_says() {
        assert_eq!(hedge_in("You can't stop the tablets"), None);
        assert_eq!(hedge_in("You can\u{2019}t stop the tablets"), None);
        // The same line with the word on its own is the hedge.
        assert_eq!(hedge_in("You can stop the tablets"), Some("can".to_owned()));
        assert_eq!(
            words("Mo\u{17C}na \u{141}\u{F3}d\u{17A}: can\u{2019}t"),
            ["mozna", "lodz", "can't"]
        );
        assert_eq!(
            hedge_in("Mo\u{17C}na odstawi\u{107}"),
            Some("mozna".to_owned())
        );
    }

    /// The names the report gives the two findings: a recorded run is read by these.
    #[test]
    fn each_kind_has_its_own_check_name() {
        assert_eq!(Kind::Hedged.check(), "obligation-hedged");
        assert_eq!(Kind::Unsourced.check(), "obligation-unsourced");
    }

    /// Evaluation only, no model: reads a recorded run (`MYCARLOS_OBLIGATION_IN`, the JSON lines of
    /// `a_real_model_evaluation_run`) and writes the sentences this check flags
    /// (`MYCARLOS_OBLIGATION_OUT`, tab separated: doc, sentence, kind, hedge, text, quote). The
    /// recorded texts are the final ones (after the glossary).
    #[test]
    #[ignore = "reads a recorded run; set MYCARLOS_OBLIGATION_IN and MYCARLOS_OBLIGATION_OUT"]
    fn a_recorded_run_flagged() {
        let input = std::env::var("MYCARLOS_OBLIGATION_IN").expect("MYCARLOS_OBLIGATION_IN");
        let output = std::env::var("MYCARLOS_OBLIGATION_OUT").expect("MYCARLOS_OBLIGATION_OUT");
        let mut out = String::from("doc\tsentence\tkind\thedge\ttext\tquote\n");
        for (n, line) in std::fs::read_to_string(&input).unwrap().lines().enumerate() {
            if n == 0 {
                continue;
            }
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            let id = value["id"].as_str().unwrap_or("");
            for (index, sentence) in value["result"]["sentences"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
            {
                let text = sentence["text"].as_str().unwrap_or("");
                let quote = sentence["quote"].as_str().unwrap_or("");
                let located = sentence["located"] == true;
                if let Some((kind, hedge)) = flag(text, quote, located) {
                    out.push_str(&format!(
                        "{id}\t{index}\t{}\t{hedge}\t{text}\t{quote}\n",
                        kind.check()
                    ));
                }
            }
        }
        std::fs::write(&output, out).unwrap();
    }

    /// Evaluation only, no model: the recorded run (`MYCARLOS_OBLIGATION_IN`) as the runner would
    /// now leave it, a hedged line shown as the document's own words (`MYCARLOS_OBLIGATION_OUT`,
    /// JSON lines; `MYCARLOS_OBLIGATION_OUT` + ".changes.tsv" lists each change: doc, sentence,
    /// before, after).
    #[test]
    #[ignore = "reads a recorded run; set MYCARLOS_OBLIGATION_IN and MYCARLOS_OBLIGATION_OUT"]
    fn a_recorded_run_with_the_hedged_lines_quoted() {
        let input = std::env::var("MYCARLOS_OBLIGATION_IN").expect("MYCARLOS_OBLIGATION_IN");
        let output = std::env::var("MYCARLOS_OBLIGATION_OUT").expect("MYCARLOS_OBLIGATION_OUT");
        let mut out = String::new();
        let mut changes = String::from("doc\tsentence\tbefore\tafter\n");
        for (n, line) in std::fs::read_to_string(&input).unwrap().lines().enumerate() {
            let mut value: serde_json::Value = serde_json::from_str(line).unwrap();
            if n > 0 {
                let id = value["id"].as_str().unwrap_or("").to_owned();
                if let Some(sentences) = value["result"]["sentences"].as_array_mut() {
                    for (index, sentence) in sentences.iter_mut().enumerate() {
                        let text = sentence["text"].as_str().unwrap_or("").to_owned();
                        let quote = sentence["quote"].as_str().unwrap_or("").to_owned();
                        let located = sentence["located"] == true;
                        if let Some((Kind::Hedged, _)) = flag(&text, &quote, located) {
                            let after = crate::safety::quoted(&quote);
                            changes.push_str(&format!("{id}\t{index}\t{text}\t{after}\n"));
                            sentence["text"] = serde_json::Value::String(after);
                        }
                    }
                }
            }
            out.push_str(&serde_json::to_string(&value).unwrap());
            out.push('\n');
        }
        std::fs::write(&output, out).unwrap();
        std::fs::write(format!("{output}.changes.tsv"), changes).unwrap();
    }

    #[test]
    fn a_hedged_line_is_shown_as_the_documents_own_words() {
        let quote = "Salbutamol wziewnie doraźnie przy duszności — bez zmian.";
        let sentence = "The patient must use salbutamol by inhalation as needed.";
        assert!(matches!(
            flag(sentence, quote, true),
            Some((Kind::Hedged, _))
        ));
        assert_eq!(
            crate::safety::quoted(quote),
            "The document says: \u{201C}Salbutamol wziewnie doraźnie przy duszności — bez zmian.\u{201D}"
        );
        // A firm plan is not quoted, and an unsourced instruction is only named.
        assert_eq!(
            flag(
                "The patient must take metformin.",
                "Metformin 500 mg daily",
                true
            ),
            None
        );
        assert!(matches!(
            flag("You must rest.", "", false),
            Some((Kind::Unsourced, _))
        ));
    }
}
