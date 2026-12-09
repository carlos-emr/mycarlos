import allowList from "../deidentify/eponymAllowList.json";
import {
  readsAsMedicalTerm,
  type Removed,
  type RemovedKind,
} from "../deidentify/deidentify";

/**
 * Helpers for the preview of the text prepared for an AI (AnonymizePreview.tsx). They only read
 * a de-identification result; they find nothing new to remove, and they are not part of the
 * rules in src/deidentify.
 */

/** How many details of each kind were taken out, in the order each kind first appears in the
 * document. The input is the automatic result's list plus every removal the patient made, so
 * the counts follow the preview as it changes. */
export function removalCounts(
  removed: readonly Removed[],
): { kind: RemovedKind | "date"; count: number }[] {
  const counts = new Map<RemovedKind | "date", number>();
  for (const part of removed)
    counts.set(part.kind, (counts.get(part.kind) ?? 0) + 1);
  return [...counts].map(([kind, count]) => ({ kind, count }));
}

// ---- Words still in the text that may identify someone ----------------------------------

/** A word or number left in the text to send that the patient should look at. */
export interface WordToCheck {
  /** Where it is in the text to send (the same offsets `removeMore` takes). */
  start: number;
  end: number;
  word: string;
}

/**
 * Capitalised words never worth a "check this" wherever they stand: the drug list the name rules
 * already use (read, not changed), a title before a name, and the days of the week. The match is by
 * the lower-cased word. Eponym words are NOT here: "Wilson" is a surname as often as a disease, so it
 * is skipped only inside one of its clinical phrases (`readsAsMedicalTerm`), as the name rules skip
 * it. Months are not here either: "May", "June" and "April" are also first names, so a month is
 * skipped only beside a date (`MONTHS`, `standsInADate`).
 */
const KNOWN_WORDS: ReadonlySet<string> = (() => {
  const words = new Set<string>();
  for (const drug of allowList.drugs) words.add(drug.toLowerCase());
  for (const word of [
    // Titles.
    "dr",
    "dre",
    "mr",
    "mrs",
    "ms",
    "miss",
    "mme",
    "mlle",
    "prof",
    "pr",
    "sr",
    "sra",
    // Weekdays in English, French and Spanish.
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "lundi",
    "mardi",
    "mercredi",
    "jeudi",
    "vendredi",
    "samedi",
    "dimanche",
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
  ])
    words.add(word);
  return words;
})();

/** Months in English and French (the other languages' months are not listed, so a name such as
 * "Junio" is flagged), skipped only where `standsInADate` says the word is used as a month. */
const MONTHS: ReadonlySet<string> = new Set([
  "january",
  "february",
  "march",
  "april",
  "may",
  "june",
  "july",
  "august",
  "september",
  "october",
  "november",
  "december",
  "janvier",
  "février",
  "mars",
  "avril",
  "mai",
  "juin",
  "juillet",
  "août",
  "septembre",
  "octobre",
  "novembre",
  "décembre",
]);

// A number next to the month ("June 3", "June 2024", "3 June", "1er mai"), or a word that puts a
// time before it ("in May", "since April", "depuis juin"). "Seen with June Smith" has neither.
// "by", "from" and "of" also stand before a person ("Call from May", "Referred by April"), so
// after them the month needs its number ("by May 2024", "of June 3").
const NUMBER_AFTER = /^[ \t]*,?[ \t]*\d/u;
const NUMBER_BEFORE = /\d(?:st|nd|rd|th|er|e)?[ \t.,\-/]*$/iu;
const TIME_WORD_BEFORE =
  /(?<![\p{L}])(?:in|since|until|till|through|early|late|mid|next|last|this|en|depuis|jusqu['’]en|de|d['’]|du|au|desde|hasta|em)[ \t]*-?[ \t]*$/iu;

function standsInADate(text: string, start: number, end: number): boolean {
  const before = text.slice(Math.max(0, start - 24), start);
  return (
    NUMBER_AFTER.test(text.slice(end, end + 8)) ||
    NUMBER_BEFORE.test(before) ||
    TIME_WORD_BEFORE.test(before)
  );
}

/** Whether one part of a word (or the whole word) at `start`..`end` is a known public word there. */
function isKnownHere(text: string, start: number, end: number): boolean {
  const lower = text.slice(start, end).toLowerCase();
  if (KNOWN_WORDS.has(lower)) return true;
  if (MONTHS.has(lower)) return standsInADate(text, start, end);
  return readsAsMedicalTerm(text, start, end);
}

const WORD = /\p{L}[\p{L}\p{M}]*(?:-\p{L}[\p{L}\p{M}]*)*/gu;
const LONG_NUMBER = /(?<![\p{L}\p{N}])\d{3,}(?![\p{L}\p{N}])/gu;
const TITLE_BEFORE_STOP = /\b(?:Dr|Dre|Mr|Mrs|Ms|Mme|Mlle|Prof|Pr|St|Ste)\.$/i;

/** Whether the word at `index` starts a sentence or a line (a list bullet and a number before
 * it do not count): a capital there is only grammar. A colon is not a sentence end, so a word
 * after a label ("Referred by: Patel") is still looked at; neither is "Dr." a sentence end. */
function startsASentence(text: string, index: number): boolean {
  let at = index - 1;
  while (at >= 0 && /[ \t"'“‘«(\[]/.test(text[at])) at -= 1;
  if (at < 0) return true;
  const before = text[at];
  if (before === "\n" || before === "\r") return true;
  if (/[.!?…]/.test(before))
    return !TITLE_BEFORE_STOP.test(text.slice(Math.max(0, at - 5), at + 1));
  const lineStart = text.lastIndexOf("\n", at) + 1;
  return /^[\s\-–—•*·\d.)]*$/.test(text.slice(lineStart, index));
}

/**
 * Every word that starts with a capital letter and does not start a sentence, unless it is a
 * known medical or eponym word, and every number of three or more digits, that is still in the
 * text to send. Placeholders and marked removals (`removed`) and the words already offered as
 * possible names (`taken`) are left out. The result is only a list to look at: nothing is
 * removed or decided here, and the rules that find names live in src/deidentify.
 */
export function wordsToCheck(
  toSend: string,
  removed: readonly Removed[],
  taken: readonly { sentStart: number; sentEnd: number }[] = [],
): WordToCheck[] {
  const covered = (start: number, end: number) =>
    removed.some((part) => start < part.sentEnd && end > part.sentStart) ||
    taken.some((part) => start < part.sentEnd && end > part.sentStart);
  const found: WordToCheck[] = [];
  for (const match of toSend.matchAll(WORD)) {
    const word = match[0];
    const start = match.index;
    const end = start + word.length;
    if (!/^\p{Lu}/u.test(word) || !/\p{Ll}/u.test(word) || word.length < 2)
      continue;
    if (covered(start, end) || startsASentence(toSend, start)) continue;
    // A hyphenated word is skipped only when EVERY part is known here: "Wolff-Parkinson-White" is,
    // "Lee-Addison" and "Marie-Mai" are names with one known part and are looked at.
    let at = start;
    const known = word.split("-").every((piece) => {
      const pieceStart = at;
      at += piece.length + 1;
      return isKnownHere(toSend, pieceStart, pieceStart + piece.length);
    });
    if (known) continue;
    found.push({ start, end, word });
  }
  for (const match of toSend.matchAll(LONG_NUMBER)) {
    const start = match.index;
    const end = start + match[0].length;
    if (!covered(start, end)) found.push({ start, end, word: match[0] });
  }
  return found.sort((a, b) => a.start - b.start);
}
