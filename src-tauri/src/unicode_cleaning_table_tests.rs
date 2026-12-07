//! The generated text-cleaning tables (`unicode_cleaning_table.rs`) and their page twin
//! (`src/deidentify/unicodeCleaningTable.ts`), both written by `scripts/generate-unicode-cleaning.py`.
//! The native code refuses text by `REMOVED` and `REPLACED`; the page cleans by all four. If the two
//! copies drifted, the page and the native check would disagree about which characters are dropped,
//! so these tests keep each table well-formed and keep the two copies equal. They read the page file
//! and the generated Rust tables, and edit neither.

use crate::unicode_cleaning_table::{LINE_BREAKS, REMOVED, REPLACED, SPACES, UNICODE_VERSION};

const PAGE_TABLE: &str = include_str!("../../src/deidentify/unicodeCleaningTable.ts");

/// The ranges of one table, as the generated Rust file holds them.
type Ranges = &'static [(u32, u32)];

/// Every table with the name it has in both files, and the fewest ranges it may plausibly have: well
/// under today's counts (17, 702, 6, 1), so a regeneration passes but an empty or cut-short parse cannot.
/// While the tables are Unicode 15.0.0, their exact counts are also pinned (see the parity test).
const TABLES: [(&str, Ranges, usize); 4] = [
    ("REMOVED", REMOVED, 8),
    ("REPLACED", REPLACED, 300),
    ("SPACES", SPACES, 3),
    ("LINE_BREAKS", LINE_BREAKS, 1),
];

fn hex(text: &str) -> u32 {
    let digits = text
        .trim()
        .strip_prefix("0x")
        .unwrap_or_else(|| panic!("the page table has a number that is not 0x...: {text:?}"));
    u32::from_str_radix(digits, 16)
        .unwrap_or_else(|_| panic!("the page table has a number that is not hexadecimal: {text:?}"))
}

/// The ranges the page file lists for one table. It stops loudly when the file's shape is not the
/// generator's (a missing table, a pair that is not two hexadecimal numbers), rather than reading less.
fn page_ranges(name: &str) -> Vec<(u32, u32)> {
    let header = format!("export const {name}: readonly (readonly [number, number])[] = [");
    let start = PAGE_TABLE
        .find(&header)
        .unwrap_or_else(|| panic!("the page file has no table {name} in the generated shape"))
        + header.len();
    let body = &PAGE_TABLE[start..];
    let body = &body[..body
        .find("];")
        .unwrap_or_else(|| panic!("the page table {name} has no end"))];
    let mut ranges = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find('[') {
        let close = rest[open..]
            .find(']')
            .unwrap_or_else(|| panic!("a pair in the page table {name} has no end"))
            + open;
        let pair: Vec<&str> = rest[open + 1..close].split(',').collect();
        assert_eq!(
            pair.len(),
            2,
            "a pair in the page table {name} is not two numbers"
        );
        ranges.push((hex(pair[0]), hex(pair[1])));
        rest = &rest[close + 1..];
    }
    ranges
}

fn page_version() -> String {
    let header = "export const UNICODE_VERSION = \"";
    let start = PAGE_TABLE
        .find(header)
        .expect("the page file has no UNICODE_VERSION in the generated shape")
        + header.len();
    let end = PAGE_TABLE[start..]
        .find('"')
        .expect("the page file's UNICODE_VERSION has no end");
    PAGE_TABLE[start..start + end].to_owned()
}

fn contains(table: &[(u32, u32)], code_point: u32) -> bool {
    table
        .iter()
        .any(|&(low, high)| low <= code_point && code_point <= high)
}

#[test]
fn the_page_and_native_tables_list_the_same_ranges() {
    for (name, native, floor) in TABLES {
        let page = page_ranges(name);
        assert!(
            page.len() >= floor,
            "{name}: the page file parsed to only {} ranges (at least {floor} expected)",
            page.len()
        );
        assert!(
            native.len() >= floor,
            "{name}: the native table has only {} ranges (at least {floor} expected)",
            native.len()
        );
        // Both files cut the same way would still agree, so Unicode 15.0.0's own counts are pinned too. A
        // regeneration for another Unicode version names that version and is not held to these.
        if UNICODE_VERSION == "15.0.0" {
            let exact = match name {
                "REMOVED" => 17,
                "REPLACED" => 702,
                "SPACES" => 6,
                "LINE_BREAKS" => 1,
                other => panic!("no Unicode 15.0.0 count for {other}"),
            };
            assert_eq!(
                native.len(),
                exact,
                "{name}: Unicode 15.0.0 has {exact} ranges"
            );
        }
        if let Some(at) = (0..page.len().min(native.len())).find(|&i| page[i] != native[i]) {
            panic!(
                "{name}: the tables first differ at range {at}: page {:#x?}, native {:#x?}",
                page[at], native[at]
            );
        }
        assert_eq!(
            page.len(),
            native.len(),
            "{name}: one table is a prefix of the other"
        );
    }
}

#[test]
fn the_page_and_native_tables_name_the_same_unicode_version() {
    assert_eq!(page_version(), UNICODE_VERSION);
    assert!(
        UNICODE_VERSION
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())),
        "{UNICODE_VERSION}"
    );
}

#[test]
fn every_range_is_ordered_inside_unicode_and_clear_of_the_one_before() {
    // Adjacent ranges (one starting right after the last ended) are allowed; an overlap or a range out of
    // order is not.
    for (name, table, _) in TABLES {
        for (at, &(low, high)) in table.iter().enumerate() {
            assert!(low <= high, "{name}[{at}]: {low:#x} is above {high:#x}");
            assert!(
                high <= 0x10_ffff,
                "{name}[{at}]: {high:#x} is past U+10FFFF"
            );
            if at > 0 {
                let before = table[at - 1].1;
                assert!(
                    before < low,
                    "{name}[{at}]: starts at {low:#x} but the range before ends at {before:#x}"
                );
            }
        }
    }
}

#[test]
fn no_code_point_is_in_two_of_the_tables() {
    for (first, (name, table, _)) in TABLES.iter().enumerate() {
        for (other_name, other, _) in &TABLES[first + 1..] {
            for &(low, high) in *table {
                assert!(
                    !other
                        .iter()
                        .any(|&(o_low, o_high)| low <= o_high && o_low <= high),
                    "{name} and {other_name} both cover part of {low:#x}..={high:#x}"
                );
            }
        }
    }
}

#[test]
fn the_tables_hold_the_characters_their_names_say() {
    // Dropped: soft hyphen, zero-width space, byte order mark, tag characters, and both ends of the table.
    for code_point in [
        0x00ad, 0x200b, 0xfeff, 0xe0001, 0x3164, 0xffa0, 0xe0000, 0xe0fff,
    ] {
        assert!(contains(REMOVED, code_point), "{code_point:#x}");
    }
    // Replaced: an unassigned character, both ends of the surrogates, private use, the last scalar.
    for code_point in [0x0378, 0xd800, 0xdfff, 0xe000, 0xf8ff, 0x10_ffff] {
        assert!(contains(REPLACED, code_point), "{code_point:#x}");
    }
    // Folded to a plain space: the no-break space, an em space, the ideographic space, and the other members.
    for code_point in [0x00a0, 0x1680, 0x2003, 0x202f, 0x205f, 0x3000] {
        assert!(contains(SPACES, code_point), "{code_point:#x}");
    }
    // Folded to a line break: the line and paragraph separators.
    for code_point in [0x2028, 0x2029] {
        assert!(contains(LINE_BREAKS, code_point), "{code_point:#x}");
    }
}

#[test]
fn ordinary_text_and_the_plain_space_are_in_no_table() {
    for code_point in [0x0009, 0x000a, 0x0020, 0x002c, 0x0041, 0x00e9] {
        for (name, table, _) in TABLES {
            assert!(!contains(table, code_point), "{code_point:#x} is in {name}");
        }
    }
}
