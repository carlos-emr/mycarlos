import type { DocumentText, SourceSpan } from "./types";

/**
 * Finds the words a model quoted in the document, so a summary sentence can
 * link to the place it came from.
 *
 * A model copies text loosely: it joins lines, changes the case, swaps curly
 * and straight quotes, or drops the closing full stop. The match therefore
 * compares both texts after collapsing white space, folding case, accents
 * and compatibility forms (NFKD without combining marks), and treating curly
 * quotes as straight ones, while keeping a map back to the page's own
 * offsets. A space right before a comma is dropped on both sides: a PDF's
 * text layer often puts the comma of a wrapped line at the start of the next
 * one ("biopsy\n, with"), and a model copies it either way. A quote with
 * "..." or "…" in it must match each part, in order, on one page.
 *
 * The Rust runner matches quotes by the same rule before a summary reaches
 * this file (`quote_locate.rs`, used by the runner's gate, the addressee step
 * and the safety checks); a change here needs the same change there.
 *
 * A word a PDF breaks at the end of a line ("meto-" then "prolol") is matched both
 * ways: a quote of the whole word ("metoprolol") finds it with the hyphen and
 * the break left out, and a quote of a compound ("amoxicillin-clavulanate")
 * with only the break left out. The page's text is only compared this way, never
 * changed, and a hyphen that is not at a line end ("blood-pressure" on one
 * line, a range, a hyphen before a capital or a blank line) is never dropped.
 * A soft hyphen is never part of a word.
 *
 * It is an exact match after that, never a guess: a quote that is not in the
 * document gives `null`, and the sentence then shows without a link. The
 * first match wins.
 *
 * A quote has to be worth finding: each part, after folding and trimming,
 * needs at least 12 characters or at least 3 words (a word is a run of
 * letters or digits, or one Chinese, Japanese or Korean character). A model
 * that cites "mg" or "the" would otherwise get a real-looking link to any
 * page, which is what the check is for (THREAT_MODEL.md AI-05). The Rust
 * gate keeps a quote of one short part for its own checks (the addressee and
 * safety steps); this reader still shows that sentence without a link.
 */
export function locateQuote(
  document: DocumentText,
  quote: string,
): SourceSpan | null {
  const parts = quote
    .split(/\.\.\.|…/)
    .map((part) => trimEnds(fold(part).text))
    .filter((part) => part.length > 0);
  if (parts.length === 0 || !parts.every(substantial)) return null;
  for (const page of document.pages) {
    if (!page.text) continue;
    // The page as it stands first (so what was found before is found at the same place), then, when
    // it has a word broken at a line end, with the hyphen and the break left out ("metoprolol")
    // and with only the break left out ("amoxicillin-clavulanate").
    const breaks = lineEndHyphens(page.text);
    const modes: Break[] =
      breaks.length > 0 ? ["plain", "drop", "keep"] : ["plain"];
    for (const mode of modes) {
      const span = matchParts(fold(page.text, mode, breaks), parts);
      if (span) return { page: page.index, start: span.start, end: span.end };
    }
  }
  return null;
}

/** How a word broken at a line end is folded: as it stands, with the hyphen and the line break left
 * out, or with only the line break left out. Only a page's text is folded the last two ways; the
 * text itself is never changed (`quote_locate.rs` does the same). */
type Break = "plain" | "drop" | "keep";

/** A letter, a hyphen, optional spaces, ONE line break, optional spaces and a lowercase letter: a
 * word split over two lines. A blank line or a capital after the break is no split word, nor is a
 * digit before the hyphen (a range). No look-behind: older WebViews have none. */
const LINE_END_HYPHEN =
  /\p{Alphabetic}([-‐])[ \t]*\r?\n[ \t]*(?=\p{Lowercase})/gu;

/** Where each such hyphen is and where the next word starts, as UTF-16 offsets `[hyphen, resume)`. */
function lineEndHyphens(text: string): Array<[number, number]> {
  const found: Array<[number, number]> = [];
  for (const match of text.matchAll(LINE_END_HYPHEN)) {
    const letter = match[0].codePointAt(0)! > 0xffff ? 2 : 1;
    found.push([match.index! + letter, match.index! + match[0].length]);
  }
  return found;
}

const MIN_CHARACTERS = 12;
const MIN_WORDS = 3;
const WORD =
  /\p{Script=Han}|\p{Script=Hiragana}|\p{Script=Katakana}|\p{Script=Hangul}|[\p{L}\p{N}]+/gu;

/** Whether a folded, trimmed quote part is long enough to mean one place. */
function substantial(part: string): boolean {
  if (part.length >= MIN_CHARACTERS) return true;
  let words = 0;
  for (const _ of part.matchAll(WORD)) if (++words >= MIN_WORDS) return true;
  return false;
}

interface Folded {
  text: string;
  /** For each UTF-16 unit of `text`, where its source character starts and
   * ends in the original. */
  starts: number[];
  ends: number[];
}

const QUOTES: Record<string, string> = {
  "‘": "'",
  "’": "'",
  "‚": "'",
  "‛": "'",
  "“": '"',
  "”": '"',
  "„": '"',
  "«": '"',
  "»": '"',
  "「": '"',
  "」": '"',
};

function fold(
  original: string,
  mode: Break = "plain",
  breaks: Array<[number, number]> = [],
): Folded {
  let text = "";
  const starts: number[] = [];
  const ends: number[] = [];
  let at = 0;
  let next = 0;
  for (const char of original) {
    const end = at + char.length;
    if (mode !== "plain") {
      while (next < breaks.length && breaks[next][1] <= at) next++;
      const split = breaks[next];
      if (
        split &&
        at >= split[0] &&
        at < split[1] &&
        (mode === "drop" || at > split[0])
      ) {
        at = end;
        continue;
      }
    }
    // A soft hyphen only marks where a word may break: it is never part of a word.
    if (char === "­") {
      at = end;
      continue;
    }
    let out = /\s/.test(char)
      ? " "
      : (QUOTES[char] ??
        char.normalize("NFKD").toLowerCase().replace(/\p{M}/gu, ""));
    if (out === " " && text.endsWith(" ")) out = "";
    if (out === "," && text.endsWith(" ")) {
      text = text.slice(0, -1);
      starts.pop();
      ends.pop();
    }
    for (let i = 0; i < out.length; i++) {
      starts.push(at);
      ends.push(end);
    }
    text += out;
    at = end;
  }
  return { text, starts, ends };
}

/** Drops white space and the punctuation a model adds or leaves off at the
 * ends of a quote. */
function trimEnds(text: string): string {
  return text.replace(/^[\s"'.,;:]+|[\s"'.,;:]+$/g, "");
}

function matchParts(
  folded: Folded,
  parts: string[],
): { start: number; end: number } | null {
  let from = 0;
  let first = -1;
  let last = -1;
  for (const part of parts) {
    const found = folded.text.indexOf(part, from);
    if (found < 0) return null;
    if (first < 0) first = found;
    last = found + part.length - 1;
    from = found + part.length;
  }
  return { start: folded.starts[first], end: folded.ends[last] };
}
