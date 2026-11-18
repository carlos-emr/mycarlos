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
//! The rule (review round 7): English text that is not the clinical content must never vouch for
//! text that is. Six review rounds each found a new instance of that one shape (a footer, a
//! cover page, short pages, a page past the lookup cap), so the rule no longer has pages at all:
//! 1. Fax and confidentiality sentences (`BOILERPLATE`) are removed first: a notice is never the
//!    English evidence.
//! 2. Script: when under 80 % of the remaining letters are Latin script, not English.
//! 3. Counted words: 3 to 22 letters; left out as neutral are units (µmol, mmol …), short
//!    capitalised abbreviations (WBC, ALT, TA, RDV), drug names (-pril, -olol, -statin …) and the
//!    evaluation's "FAKE" marker.
//! 4. EVERY run of 30 counted words in letter order (a shorter letter is one run) must be English
//!    on its own: more than 30 % common-English hits, at least 2 different hits, and 4 times the
//!    votes of any other language (its `RIVALS` words, and lowercase words with a non-ASCII
//!    letter). A foreign passage of 10 to 27 counted words or more (by language) fails its own
//!    run, whatever English surrounds it. Seen letters: the lowest English run is 0.43, the
//!    highest non-English letter 0.22; English has at least 15 hits per vote, other languages at
//!    most 0.83. Run sizes from 25 to 40 give the same answers on every case.
//! 5. Short foreign passages must not add up (review rounds 7 and 8). A counted word is "quiet"
//!    when it sits in a sentence of 6 or more counted words with under 20 % hits, or in any run of
//!    8 counted words in a row with at most 1 hit (so joining clauses with commas changes
//!    nothing). A letter of 60 or more counted words is refused when over 35 % of them are quiet,
//!    or over 10 % when the quiet text is spread out: in 4 or more separate stretches, or in 2 or
//!    more that are mostly lowercase non-English words. A stretch where half or more of the words
//!    are followed by a comma is a list (medicines, problems, names), not quiet; one list without
//!    commas is one stretch, mostly capitalised. So an English letter with lists is kept. Seen English letters
//!    are at 0.08 or under, each in one stretch; the 48 review letters alternating English and
//!    foreign sentences or clauses that pass rule 4 are at just over 0.10 to 0.65, in 2 to 7.
//! 6. A refusal says why (`LetterLanguage`): another language (its script; 2 or more of its votes;
//!    or failing text that is mostly lowercase non-English words, i.e. prose in a language with
//!    no list), or English could not be confirmed (results, an address or shorthand only).
//!
//! Known limits (stated): one foreign passage inside English text can pass when it is short
//! enough not to fail its own run, which is 10 to 27 counted words depending on the language (the
//! longest measured: Turkish without accents 27, Dutch 22, Italian and Vietnamese 21; French 13,
//! Polish and Hungarian 10), and a few such passages can pass while they stay under a tenth of
//! the letter or come in one stretch (measured in review round 9: a foreign chunk of 6 words
//! between English ones of 12 to 20, or one foreign sentence after every 4 to 8 English ones);
//! foreign words written as a list, each followed by a comma, are not counted as quiet; English
//! with over a third of its words in lists of names or brands without commas is refused; a notice in a wording `BOILERPLATE` does not know still counts as
//! English text; very
//! long letters (over 3,000 different words) are judged with every later new word counting as not
//! English, so they may be refused; English made only of words on zxcvbn's password and name lists
//! ("Doctor test cancer mother") is refused, as is a letter of results or shorthand only.
//! Measured on the seen evaluation sets (all 30 and messy 8, FAKE) and every case of the
//! independent reviews (`letter_language_cases.txt`).

use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

/// The share of common-English words every window must have more than to be English. On the seen
/// letters the lowest English window is 0.43; whole non-English letters reach at most 0.22.
const SHARE_LINE: f64 = 0.30;
/// A window needs this many common-English hits for every vote of another language. On the seen
/// letters English has at least 15 per vote and other languages at most 0.83.
const RIVAL_FACTOR: usize = 4;
/// The window: every run of this many counted words, in order across the whole letter, must pass
/// on its own (a letter with fewer is one window). So English text that is not the clinical
/// content (a cover sheet, a notice, an English paragraph) cannot vouch for text that is not
/// English: a foreign passage of 10 to 27 counted words or more (by language) fails its own
/// window. Every size from 25 to 40 gives the same answers on the seen letters and the review
/// cases.
const WINDOW_WORDS: usize = 30;
/// Quiet words (rule 5 of the module docs): a sentence of at least this many counted words, under a
/// fifth of them common-English hits, is quiet. Shorter sentences (an address, a heading, a drug
/// line) are judged only by the runs below.
const QUIET_SENTENCE_WORDS: usize = 6;
/// Any run of this many counted words in a row with at most [`QUIET_RUN_HITS`] hits is quiet,
/// wherever the sentences end. With 10 instead of 8, foreign clauses of 10 words between English
/// ones passed; 8 keeps every seen English letter at 0.08 or under.
const QUIET_RUN_WORDS: usize = 8;
const QUIET_RUN_HITS: usize = 1;
/// Letters with fewer counted words are judged by their windows only (a letterhead and one line).
const QUIET_LETTER_WORDS: usize = 60;
/// Refused whatever its shape when over this share (in %) of the counted words is quiet ...
const QUIET_SHARE_ANY: usize = 35;
/// ... and over this share when the quiet text is spread out (see [`quiet_refusal`]).
const QUIET_SHARE_SPREAD: usize = 10;
/// Spread out: in this many separate stretches, or in 2 that are mostly lowercase prose.
const QUIET_SPREAD_STRETCHES: usize = 4;
/// At most this many different words are looked up (a 1 MiB letter stays fast); a new word past
/// that counts as not English, so a page past the cap is judged too, never skipped.
const MAX_DISTINCT: usize = 3_000;
/// Units of measure: neutral, like drug names (not words of any language).
const UNITS: &[&str] = &[
    "mmol", "umol", "nmol", "pmol", "mmhg", "mosm", "meq", "mcg", "kpa", "bpm", "mcmol",
];
/// Sentences holding one of these are fax or confidentiality boilerplate: removed before counting,
/// so a notice can never be the English evidence. Matched in lower case; "fax" as a whole word.
const BOILERPLATE: &[&str] = &[
    "confidential",
    "facsimile",
    "intended recipient",
    "privileged",
    "unauthorized",
    "unauthorised",
    "disclosure",
    "notify us",
    "return of the original",
    "do not forward",
];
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

/// Other languages' function words: an English run needs 4 times their votes, and they are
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
/// cannot show it is English (results, an address or shorthand only). The two refusals let the
/// patient's message say which.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LetterLanguage {
    English,
    Other,
    Unconfirmed,
}

/// One counted word, in letter order.
struct Token {
    /// The word's number in the letter (same word, same number).
    id: usize,
    hit: bool,
    /// The other languages whose lists hold the word (bit `i` for `RIVALS[i]`).
    votes: u32,
    /// Lowercase with a non-ASCII letter: a vote for "another language" even without a list.
    accented: bool,
    /// Starts with a lowercase letter (prose, not a name or a heading).
    lowercase: bool,
    /// Followed straight away by a comma: an item of a list (see [`quiet_refusal`]).
    comma: bool,
}

/// Whether the letter whose pages are `pages` is in English (see the module docs). Tests only: the
/// app and the harness read [`letter_language`], which also says why a letter is refused.
#[cfg(test)]
pub(crate) fn english_enough<'a>(pages: impl IntoIterator<Item = &'a str>) -> bool {
    letter_language(pages) == LetterLanguage::English
}

/// The letter's language as the check finds it (see the module docs).
pub(crate) fn letter_language<'a>(pages: impl IntoIterator<Item = &'a str>) -> LetterLanguage {
    let mut seen: HashMap<String, (usize, bool)> = HashMap::new();
    let (mut letters, mut latin) = (0usize, 0usize);
    let mut tokens: Vec<Token> = Vec::new();
    // Whether each counted word sits in a quiet sentence (rule 5).
    let mut quiet: Vec<bool> = Vec::new();
    for page in pages {
        // Composed form: a letter and its accent are one character, so a word is not split there.
        let page: String = page.nfc().collect();
        for sentence in sentences(&page).filter(|s| !boilerplate(s)) {
            for c in sentence.chars().filter(|c| c.is_alphabetic()) {
                letters += 1;
                latin += usize::from(is_latin(c));
            }
            let start = tokens.len();
            tokens.extend(words(sentence).filter_map(|(raw, comma)| {
                token(raw, &mut seen).map(|token| Token { comma, ..token })
            }));
            let words = &tokens[start..];
            let hits = words.iter().filter(|t| t.hit).count();
            let is_quiet = words.len() >= QUIET_SENTENCE_WORDS && hits * 5 < words.len();
            quiet.resize(tokens.len(), is_quiet);
        }
    }
    if letters > 0 && latin * 5 < letters * 4 {
        return LetterLanguage::Other;
    }
    if tokens.is_empty() {
        return LetterLanguage::Unconfirmed;
    }
    let size = WINDOW_WORDS.min(tokens.len());
    let mut window = Window::new(seen.len());
    for (at, token) in tokens.iter().enumerate() {
        window.add(token);
        if at >= size {
            window.remove(&tokens[at - size]);
        }
        if at + 1 >= size {
            if let Some(refusal) = window.refusal() {
                return refusal;
            }
        }
    }
    // Every window passed; short foreign passages must not add up (rule 5).
    quiet_refusal(&tokens, quiet).unwrap_or(LetterLanguage::English)
}

/// Rule 5 of the module docs: `Some` refusal when the quiet words (`quiet` marks those in quiet
/// sentences; the quiet runs are marked here) are too many for a letter of `tokens`.
fn quiet_refusal(tokens: &[Token], mut quiet: Vec<bool>) -> Option<LetterLanguage> {
    let total = tokens.len();
    if total < QUIET_LETTER_WORDS {
        return None;
    }
    for (at, run) in tokens.windows(QUIET_RUN_WORDS).enumerate() {
        if run.iter().filter(|t| t.hit).count() <= QUIET_RUN_HITS {
            quiet[at..at + QUIET_RUN_WORDS].fill(true);
        }
    }
    // A stretch where half or more of the words are followed by a comma is a list (medicines,
    // problems, names), not prose: it is not quiet (found in review round 9).
    let mut at = 0;
    while at < total {
        let end = (at..total).find(|&next| !quiet[next]).unwrap_or(total);
        let stretch = &tokens[at..end];
        if stretch.iter().filter(|token| token.comma).count() * 2 >= stretch.len() {
            quiet[at..end].fill(false);
        }
        at = end + 1;
    }
    let (mut words, mut prose, mut stretches) = (0usize, 0usize, 0usize);
    for (at, token) in tokens.iter().enumerate() {
        if quiet[at] {
            words += 1;
            prose += usize::from(!token.hit && token.lowercase);
            stretches += usize::from(at == 0 || !quiet[at - 1]);
        }
    }
    let mostly_prose = prose * 10 >= words * 6;
    let spread = stretches >= QUIET_SPREAD_STRETCHES || (stretches >= 2 && mostly_prose);
    let refused = words * 100 > total * QUIET_SHARE_ANY
        || (words * 100 > total * QUIET_SHARE_SPREAD && spread);
    refused.then_some(if mostly_prose {
        LetterLanguage::Other
    } else {
        LetterLanguage::Unconfirmed
    })
}

/// A sentence's runs of letters, each with whether a comma follows it straight away.
fn words(sentence: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut rest = sentence;
    std::iter::from_fn(move || {
        let start = rest.find(char::is_alphabetic)?;
        let word = &rest[start..];
        let end = word
            .find(|c: char| !c.is_alphabetic())
            .unwrap_or(word.len());
        rest = &word[end..];
        Some((&word[..end], rest.starts_with(',')))
    })
}

/// The letter's sentences: ends at . ! ? ; : before a space, at a line break and at a page break.
fn sentences(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let mut chars = rest.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let end = match c {
                '\n' | '\r' | '\u{c}' => Some((at, at + c.len_utf8())),
                '.' | '!' | '?' | ';' | ':'
                    if chars.peek().is_none_or(|(_, next)| next.is_whitespace()) =>
                {
                    Some((at + 1, at + 1))
                }
                _ => None,
            };
            if let Some((stop, next)) = end {
                let sentence = &rest[..stop];
                rest = &rest[next..];
                return Some(sentence);
            }
        }
        let sentence = rest;
        rest = "";
        Some(sentence)
    })
}

/// Whether a sentence is fax or confidentiality boilerplate (see [`BOILERPLATE`]).
fn boilerplate(sentence: &str) -> bool {
    let lower = sentence.to_lowercase();
    BOILERPLATE.iter().any(|phrase| lower.contains(phrase))
        || lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == "fax")
}

/// The counted word `raw` is, or `None` for a word that says nothing about the language: under 3
/// letters, a unit (µ…, mmol…), a short capitalised abbreviation (WBC, ALT, TA, RDV), the
/// evaluation's "FAKE" marker, a drug name, or a run of letters over [`MAX_WORD_CHARS`].
fn token(raw: &str, seen: &mut HashMap<String, (usize, bool)>) -> Option<Token> {
    let length = raw.chars().count();
    let first = raw.chars().next()?;
    if length < 3 || matches!(first, 'µ' | 'μ') || length > MAX_WORD_CHARS {
        return None;
    }
    if length <= 5 && raw.chars().all(char::is_uppercase) {
        return None;
    }
    let word = raw.to_lowercase();
    let drug = DRUG_ENDINGS.iter().any(|ending| {
        word.ends_with(ending)
            && (length >= ending.len() + 2 || (length == ending.len() && length >= 5))
    });
    if word == "fake" || drug || UNITS.contains(&word.as_str()) {
        return None;
    }
    let votes = RIVALS
        .iter()
        .enumerate()
        .filter(|(_, list)| list.contains(&word.as_str()))
        .fold(0u32, |bits, (at, _)| bits | (1 << at));
    let next = seen.len();
    let (id, hit) = *seen.entry(word).or_insert_with_key(|word| {
        // A word another language uses too (vous, merci, die) is never an English hit; past the
        // lookup cap a new word counts as not English.
        (
            next,
            votes == 0 && next < MAX_DISTINCT && common_english(word),
        )
    });
    Some(Token {
        id,
        hit,
        votes,
        accented: first.is_lowercase() && !raw.is_ascii(),
        lowercase: first.is_lowercase(),
        comma: false,
    })
}

/// The counts of the current window.
struct Window {
    words: usize,
    hits: usize,
    accented: usize,
    prose: usize,
    rivals: [usize; 32],
    /// How many times each hit word is in the window, and how many different ones.
    hit_counts: Vec<usize>,
    distinct: usize,
}

impl Window {
    fn new(different_words: usize) -> Self {
        Window {
            words: 0,
            hits: 0,
            accented: 0,
            prose: 0,
            rivals: [0; 32],
            hit_counts: vec![0; different_words],
            distinct: 0,
        }
    }

    fn add(&mut self, token: &Token) {
        self.change(token, true);
    }

    fn remove(&mut self, token: &Token) {
        self.change(token, false);
    }

    fn change(&mut self, token: &Token, add: bool) {
        let step = |count: &mut usize| {
            if add {
                *count += 1;
            } else {
                *count -= 1;
            }
        };
        step(&mut self.words);
        if token.hit {
            step(&mut self.hits);
            let count = &mut self.hit_counts[token.id];
            if add && *count == 0 {
                self.distinct += 1;
            }
            step(count);
            if !add && *count == 0 {
                self.distinct -= 1;
            }
        } else if token.lowercase {
            step(&mut self.prose);
        }
        if token.accented {
            step(&mut self.accented);
        }
        for (at, votes) in self.rivals.iter_mut().enumerate() {
            if token.votes & (1 << at) != 0 {
                step(votes);
            }
        }
    }

    /// `None` when the window is English: a share of hits over [`SHARE_LINE`], at least 2 different
    /// ones, and [`RIVAL_FACTOR`] times the votes of any other language. Otherwise why not:
    /// another language when it has 2 or more votes, or when most of the window (60 %) is
    /// lowercase words that are not English (prose in a language without a list); else English
    /// could not be confirmed.
    fn refusal(&self) -> Option<LetterLanguage> {
        let rival = self
            .rivals
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
            .max(self.accented);
        let english = self.hits as f64 / self.words as f64 > SHARE_LINE
            && self.distinct >= 2
            && self.hits >= RIVAL_FACTOR * rival;
        if english {
            None
        } else if rival >= 2 || self.prose * 10 >= self.words * 6 {
            Some(LetterLanguage::Other)
        } else {
            Some(LetterLanguage::Unconfirmed)
        }
    }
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
        assert!(checked >= 100, "{checked}");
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
