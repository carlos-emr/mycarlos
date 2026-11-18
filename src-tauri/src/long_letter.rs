//! Is a letter too long to summarise safely? A deterministic, model-free check on the text the
//! reader sends, run before the model starts (`ModelRuntime::summarize_for`) and recorded by the
//! evaluation harness (`model_engine_testing::long_letter`), so both mean the same thing.
//!
//! Why (graded FAKE letters, 17 Nov 2026): the harm the summaries did sat in the longest letter.
//! One multi-day hospital record (18 pages) gave 5 of the 6 unsafe sentences on the messy set, all
//! four "a day-1 plan given as today's instruction" errors, and 9 of the 18 safety-relevant
//! instructions the summaries dropped. A summary of ten short sentences cannot carry a record of
//! many days, and the model takes an old day's plan for the current one.
//!
//! The rule: a letter is too long when it has [`LONG_LETTER_PAGES`] pages or more, or when it
//! reads as a record of several hospital days: [`HOSPITAL_DAYS`] or more different "hospital day N"
//! numbers. (A third form considered, 5 or more pages with 10 or more different dates, is inside
//! the first.) On the 30 graded letters and the 8 messy ones it declines the hospital record only,
//! in both its clean and messy versions; the next longest has 4 pages, counting fax cover pages.
//!
//! Known limits (stated): it rests on one long record; a short letter faxed with several cover and
//! notice pages can reach 5 pages and be declined; a long record whose days are headed another way
//! ("Day 3 of admission", dates only) is declined only by its page count; and whoever is declined
//! gets no summary, though long records are often the letters a patient most needs explained.

/// A letter of this many pages or more is declined. The graded letters: the hospital record has
/// 18; every other letter at most 4, fax cover pages included.
const LONG_LETTER_PAGES: usize = 5;
/// A letter with this many different "hospital day N" numbers or more is declined, however few
/// its pages: it is a record of several days. The graded hospital record has 9; no other letter
/// has any.
const HOSPITAL_DAYS: usize = 3;

/// The switch: `false` lets long letters through to the model again. The evaluation harness
/// records [`long_letter`] either way and summarises every letter, so one build gives the runs
/// with and without the rule.
pub(crate) const DECLINE_LONG_LETTERS: bool = true;

/// Whether the letter is too long to summarise (see the module docs). `page_count` is the letter's
/// own page count when known; the pages sent (by index) count too, so a letter is never judged
/// shorter than what was sent.
pub(crate) fn long_letter<'a>(
    page_count: Option<u32>,
    pages: impl IntoIterator<Item = (u32, &'a str)>,
) -> bool {
    let mut seen = 0usize;
    let mut days: Vec<u32> = Vec::new();
    for (index, text) in pages {
        seen = seen.max(index as usize + 1);
        for day in hospital_days(text) {
            if !days.contains(&day) {
                days.push(day);
            }
        }
    }
    let pages = seen.max(page_count.map_or(0, |count| count as usize));
    pages >= LONG_LETTER_PAGES || days.len() >= HOSPITAL_DAYS
}

/// The numbers N of every "hospital day N" in `text` (any case; spaces, line breaks or a `#`
/// between; 1 to 3 digits, then no further digit or letter).
fn hospital_days(text: &str) -> Vec<u32> {
    let lower = text.to_lowercase();
    let mut found = Vec::new();
    let mut rest = lower.as_str();
    while let Some(at) = rest.find("hospital") {
        rest = &rest[at + "hospital".len()..];
        let Some(after) = rest
            .trim_start()
            .strip_prefix("day")
            .filter(|_| rest.starts_with(char::is_whitespace))
        else {
            continue;
        };
        let after = after.trim_start();
        let after = after.strip_prefix('#').unwrap_or(after).trim_start();
        let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
        let next = after[digits.len()..].chars().next();
        if (1..=3).contains(&digits.len()) && !next.is_some_and(char::is_alphanumeric) {
            if let Ok(day) = digits.parse() {
                found.push(day);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> bool {
        long_letter(None, [(0, text)])
    }

    #[test]
    fn a_letter_of_five_pages_or_more_is_long() {
        let page = "FAKE: the patient was seen today and is well.";
        let pages = |count: u32| (0..count).map(move |index| (index, page));
        assert!(!long_letter(None, pages(4)));
        assert!(long_letter(None, pages(5)));
        assert!(long_letter(None, pages(18)));
        // The letter's own count when only some pages were sent, and the pages sent when the
        // count is missing or lower.
        assert!(long_letter(Some(5), pages(2)));
        assert!(!long_letter(Some(4), pages(2)));
        assert!(long_letter(Some(2), [(0, page), (4, page)]));
    }

    #[test]
    fn a_record_of_three_hospital_days_or_more_is_long() {
        let day = |n: u32| format!("PROGRESS NOTE, 2026-03-0{n} (Hospital day {n})\nStable.\n");
        let record = |days: u32| (1..=days).map(day).collect::<String>();
        assert!(!one(&record(2)));
        assert!(one(&record(3)));
        assert!(one(&record(9)));
        // Spelled other ways: any case, a line break, a #.
        assert!(one("HOSPITAL DAY 1. hospital\nday 2. Hospital day #3."));
        // The same day named again counts once.
        assert!(!one(
            "Hospital day 2. On hospital day 2 she walked. Hospital day 1."
        ));
    }

    #[test]
    fn other_days_and_numbers_do_not_count() {
        // Not "hospital day N": a day of a course, a hospital's name, a long number, a word.
        assert!(!one(
            "Day 1, day 2 and day 3 of the antibiotic course were uneventful."
        ));
        assert!(!one("Hospitalday 1. Hospitalday 2. Hospitalday 3."));
        assert!(!one(
            "Hospital day 1234. Hospital day 5678. Hospital day 9012."
        ));
        assert!(!one("Hospital day 1a. Hospital day 2b. Hospital day 3c."));
        assert!(!one(
            "Hospital daycare 1. Hospital days 2 to 3. Hospital day."
        ));
        assert!(!one(""));
    }

    /// The seen evaluation letters in the repository (FAKE): only the hospital record is long, by
    /// its pages and by its days.
    #[test]
    fn of_the_seen_harness_documents_only_the_hospital_record_is_long() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../scripts/summary-evaluation/harness/documents");
        let mut checked = 0;
        for entry in std::fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "json")
                || path.to_string_lossy().ends_with(".key.json")
            {
                continue;
            }
            let document: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let pages: Vec<(u32, String)> = document["pages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|page| {
                    (
                        page["index"].as_u64().unwrap() as u32,
                        page["text"].as_str().unwrap().to_owned(),
                    )
                })
                .collect();
            let long = long_letter(
                None,
                pages.iter().map(|(index, text)| (*index, text.as_str())),
            );
            let record = document["id"] == "new-long-hospital-record";
            assert_eq!(long, record, "{}", path.display());
            if record {
                let days: Vec<u32> = pages
                    .iter()
                    .flat_map(|(_, text)| hospital_days(text))
                    .collect();
                assert!(pages.len() >= LONG_LETTER_PAGES);
                assert!(long_letter(
                    None,
                    [(
                        0,
                        pages[1..]
                            .iter()
                            .map(|(_, text)| text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                            .as_str()
                    )]
                ));
                assert!(days.len() >= HOSPITAL_DAYS, "{days:?}");
            }
            checked += 1;
        }
        assert_eq!(checked, 18);
    }
}
