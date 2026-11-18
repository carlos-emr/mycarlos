//! Is a letter too long to summarise safely? A deterministic, model-free check on the text the
//! reader sends, run before the model starts (`ModelRuntime::summarize_for`) and recorded by the
//! evaluation harness (`model_engine_testing::long_letter`), so both mean the same thing.
//!
//! Why (graded FAKE letters, 17 Nov 2026): the harm the summaries did sat in the longest letter.
//! One multi-day hospital record (18 pages) gave 5 of the 6 unsafe sentences on the messy set, all
//! four "a day-1 plan given as today's instruction" errors, and 9 of the 18 safety-relevant
//! instructions the summaries dropped. This rule declines such a letter; it does not fix why the
//! model gave a day-1 plan as current (a second read found that happened with the discharge page in
//! view), so it removes the letter, not the cause. Whether it is on by default is Ben's decision
//! after the prompt candidates are graded (R2 and later).
//!
//! The rule: a letter is too long when it is long in both pages and text ([`LONG_PAGES`] pages or
//! more and [`LONG_TEXT_CHARS`] characters or more, so fax cover pages or an attached table alone
//! do not decide), or when it reads as a record of several hospital days ([`HEADING_DAYS`] or more
//! different "hospital day N" numbers in headings, on [`HEADING_PAGES`] pages or more). A heading
//! is a line that opens with "hospital day N", or names it after "progress note"; a sentence that
//! mentions hospital days does not count (review, 18 Nov 2026). Graded letters: the hospital
//! record has 18 pages, 25,916 characters and 9 heading days (its messy copy 29,794 and 5); every
//! other letter, clean or messy, has at most 4 pages, 6,203 characters and no heading day. It
//! declines the hospital record and its messy copy only. The length line sits well above ordinary
//! long letters (a dense 5-page discharge summary or operative report is about 12,000 characters)
//! and leaves multi-day records of fewer pages to the heading rule.
//!
//! Known limits (stated): it rests on one long record, and every graded letter has 1 to 4 pages,
//! so how often real letters of 8 pages or more are declined is unknown; days headed another way
//! ("HD#3", "Day 3 of admission", "Hospital Day One", dated daily notes) or in another language
//! count only through length; a letter of 8 long pages of mostly tables can be declined; the lines
//! rest on one record with 9 days; and
//! whoever is declined gets no summary, though long records are often the letters a patient most
//! needs explained.

/// Long in pages: this many or more (and [`LONG_TEXT_CHARS`]). Raised from 5 on review: a dense
/// ordinary letter of 5 pages must not be declined.
const LONG_PAGES: usize = 8;
/// Long in text: this many characters or more (and [`LONG_PAGES`]); about 5,000 of the model's
/// tokens. The hospital record has 25,916 (messy 29,794); every other graded letter at most 6,203.
const LONG_TEXT_CHARS: usize = 20_000;
/// A record of several hospital days: this many different heading day numbers or more ...
const HEADING_DAYS: usize = 3;
/// ... on this many pages or more (a short stay told on one or two pages is summarised).
const HEADING_PAGES: usize = 3;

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
    let (mut seen, mut chars) = (0usize, 0usize);
    let mut days: Vec<u32> = Vec::new();
    for (index, text) in pages {
        seen = seen.max(index as usize + 1);
        chars += text.chars().count();
        for day in heading_days(text) {
            if !days.contains(&day) {
                days.push(day);
            }
        }
    }
    let pages = seen.max(page_count.map_or(0, |count| count as usize));
    (pages >= LONG_PAGES && chars >= LONG_TEXT_CHARS)
        || (pages >= HEADING_PAGES && days.len() >= HEADING_DAYS)
}

/// The numbers N of the "hospital day N" headings in `text`: on a line that opens with it, or
/// that names it after "progress note" (any case).
fn heading_days(text: &str) -> Vec<u32> {
    let mut found = Vec::new();
    for line in text.lines() {
        let lower = line.to_lowercase();
        let mut from = 0;
        while let Some(at) = lower[from..].find("hospital") {
            let start = from + at;
            from = start + "hospital".len();
            let before = &lower[..start];
            if before.trim().is_empty() || before.contains("progress note") {
                found.extend(day_number(&lower[from..]));
            }
        }
    }
    found
}

/// N when `rest` (after "hospital") is " day N": spaces and a `#` allowed between, 1 to 3 digits,
/// then no further digit or letter.
fn day_number(rest: &str) -> Option<u32> {
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let after = rest.trim_start().strip_prefix("day")?.trim_start();
    let after = after.strip_prefix('#').unwrap_or(after).trim_start();
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    let next = after[digits.len()..].chars().next();
    if (1..=3).contains(&digits.len()) && !next.is_some_and(char::is_alphanumeric) {
        digits.parse().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `count` pages of `chars` characters each (FAKE).
    fn pages(count: u32, chars: usize) -> Vec<(u32, String)> {
        (0..count)
            .map(|index| {
                (
                    index,
                    "FAKE note. ".repeat(chars / 11 + 1)[..chars].to_owned(),
                )
            })
            .collect()
    }

    fn long(page_count: Option<u32>, pages: &[(u32, String)]) -> bool {
        long_letter(page_count, pages.iter().map(|(i, t)| (*i, t.as_str())))
    }

    #[test]
    fn a_letter_long_in_both_pages_and_text_is_long() {
        assert!(long(None, &pages(8, 2_500)));
        assert!(long(None, &pages(18, 1_500)));
        // A dense ordinary letter of 5 to 7 pages is summarised.
        assert!(!long(None, &pages(5, 2_400)));
        assert!(!long(None, &pages(7, 2_800)));
        // Many pages of little text (fax cover pages, a notice), or much text on few pages.
        assert!(!long(None, &pages(8, 2_499)));
        assert!(!long(None, &pages(12, 500)));
        assert!(!long(None, &pages(4, 10_000)));
        // The letter's own count when only some pages were sent, and the pages sent when the
        // count is missing or lower.
        assert!(long(Some(8), &pages(2, 10_000)));
        assert!(!long(Some(7), &pages(2, 10_000)));
        let gap = vec![(0, "x".repeat(10_000)), (7, "x".repeat(10_000))];
        assert!(long(Some(2), &gap));
    }

    #[test]
    fn a_record_of_three_hospital_day_headings_on_three_pages_is_long() {
        let heading = |n: u32| {
            format!("PROGRESS NOTE, 2026-03-0{n} (Hospital day {n})\nFAKE: stable overnight.\n")
        };
        let record = |days: u32, count: u32| -> Vec<(u32, String)> {
            (0..count)
                .map(|index| {
                    let text: String = (1..=days)
                        .filter(|day| day % count == index)
                        .map(heading)
                        .collect();
                    (index, text)
                })
                .collect()
        };
        assert!(long(None, &record(3, 3)));
        assert!(long(None, &record(9, 4)));
        assert!(!long(None, &record(2, 3)));
        // A short stay told on one or two pages is summarised.
        assert!(!long(None, &record(3, 2)));
        assert!(!long(None, &record(5, 1)));
        // Headings that open a line, in any case, with a # or spaces.
        let opened = |text: &str| {
            long(
                None,
                &[(0, text.to_owned()), (1, String::new()), (2, String::new())],
            )
        };
        assert!(opened(
            "HOSPITAL DAY 1\nok\n  hospital day #2: ok\nHospital  Day 3 - home"
        ));
        // The same day named again counts once.
        assert!(!opened("Hospital day 2\nHospital day 2\nHospital day 1"));
    }

    #[test]
    fn mentions_and_other_days_do_not_count() {
        let three = |text: &str| {
            long(
                None,
                &[(0, text.to_owned()), (1, String::new()), (2, String::new())],
            )
        };
        // A sentence that mentions hospital days is not a heading.
        assert!(!three(
            "She started oxygen on hospital day 1, was weaned on hospital day 2 and went home \
             on hospital day 4."
        ));
        // Not "hospital day N": a day of a course, a hospital's name, a long number, a word.
        assert!(!three("Day 1\nDay 2\nDay 3"));
        assert!(!three("Hospitalday 1\nHospitalday 2\nHospitalday 3"));
        assert!(!three(
            "Hospital day 1234\nHospital day 5678\nHospital day 9012"
        ));
        assert!(!three("Hospital day 1a\nHospital day 2b\nHospital day 3c"));
        assert!(!three(
            "Hospital daycare 1\nHospital days 2 to 3\nHospital day"
        ));
        assert!(!three(""));
    }

    /// The seen evaluation letters in the repository (FAKE): only the hospital record is long, by
    /// its length and by its day headings.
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
            let record = document["id"] == "new-long-hospital-record";
            assert_eq!(long(None, &pages), record, "{}", path.display());
            let chars: usize = pages.iter().map(|(_, text)| text.chars().count()).sum();
            let mut days: Vec<u32> = pages
                .iter()
                .flat_map(|(_, text)| heading_days(text))
                .collect();
            days.sort_unstable();
            days.dedup();
            if record {
                assert!(pages.len() >= LONG_PAGES && chars >= LONG_TEXT_CHARS);
                assert!(days.len() >= HEADING_DAYS, "{days:?}");
            } else {
                assert!(
                    chars < LONG_TEXT_CHARS / 2 && days.is_empty(),
                    "{}",
                    path.display()
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 18);
    }
}
