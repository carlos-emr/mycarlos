import {
  useTextState,
  deferredText,
  useI18n,
  t as translateNow,
} from "../i18n";
import { ClinicServiceDate } from "./ClinicServiceDate";
import { RecordSource } from "./RecordSource";
import { formatBytes } from "./recordPresentation";
import { useMediaMatch } from "./smallWindow";

import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { useModalFocus } from "../useModalFocus";
import { AI_EXPLAIN_ENABLED } from "../ai/features";
import type { AiTool, SourceSpan } from "../ai/types";
import { ReaderAiPanel, TERM_MAX, type ReaderAi } from "./ReaderAiPanel";
import { ReadingAidView } from "./ReadingAidView";
import {
  hasVaultErrorCode,
  vaultErrorMessage,
  type PageBoxes,
  type VaultRecord,
  type ViewedPage,
} from "../vault";
import { boxesToDraw, boxStyle, centreIn, type Box } from "./pageHighlight";
import {
  anchorShare,
  doubleTapZoom,
  isDoubleTap,
  isTap,
  midpoint,
  pinchedZoom,
  scrollKeeping,
  settledZoom,
  spread,
  type Tap,
} from "./pinchZoom";

/** Zoom steps, as a share of the fitted width: 1 fits the page to the reading width. */
const ZOOM_MIN = 0.5;
const ZOOM_MAX = 4;
const ZOOM_STEP = 1.25;
/** The widest picture the helper draws (pdf_view::MAX_SIDE). */
const MAX_PICTURE_WIDTH = 4096;
/** Pages kept while the reader is open, so that scrolling back is quick: at most
 * this many, and at most this many characters across picture and text data. */
const CACHED_PAGES = 6;
const CACHED_CHARACTERS = 48 * 1024 * 1024;
/** The pages drawn around the one in view, at most: fewer than the cache holds, so that drawing
 * one never pushes out another that is still wanted. */
const NEAR_PAGES = CACHED_PAGES - 1;
/** A resize settles before the page column is measured again. */
const RESIZE_SETTLE_MS = 150;
/** The most of a page's text given to the model around a term. */
const CONTEXT_MAX = 400;
/** The page in view is said (to a screen reader) once scrolling has stopped this long. */
const ANNOUNCE_SETTLE_MS = 700;
/** A page fitted to the width is never wider than this, in rem: a line of a letter stays
 * readable on a wide screen, as on paper. */
const READING_WIDTH_REM = 45;
/** A page whose shape is not known yet (not drawn) takes page 1's shape, or a letter's. */
const LETTER_SHAPE = 11 / 8.5;
/** The reader's phone layout: zoom, Details and Save go into the More menu, the summary is a
 * tab, and there is no page box (the pill says the page; pages are reached by scrolling). Width
 * only: a short wide window keeps the toolbar. */
export const READER_NARROW = "(max-width: 43.75em)";

/** Lower case, character by character, keeping the length: a character
 * whose lower case is longer (İ) stays as it is, so offsets still hold. */
function foldCase(text: string): string {
  return Array.from(text, (char) => {
    const lower = char.toLowerCase();
    return lower.length === char.length ? lower : char;
  }).join("");
}

/** The sentence of `text` that `term` is in (case aside), or "". */
export function sentenceAround(text: string, term: string): string {
  const at = foldCase(text).indexOf(foldCase(term));
  if (!term || at < 0) return "";
  const before = text.slice(0, at);
  const start =
    Math.max(
      before.lastIndexOf(". "),
      before.lastIndexOf("\n"),
      before.lastIndexOf("? "),
      before.lastIndexOf("! "),
    ) + 1;
  const after = text.slice(at + term.length).search(/[.!?](\s|$)|\n/);
  const end = after < 0 ? text.length : at + term.length + after + 1;
  const sentence = text.slice(start, end);
  const lead = sentence.length - sentence.trimStart().length;
  const body = sentence.trim();
  // A long sentence is cut to CONTEXT_MAX, but never before its term has ended: the native
  // side refuses a sentence that does not hold the term (#240).
  const from = Math.max(0, at + term.length - start - lead - CONTEXT_MAX);
  return body.slice(from, from + CONTEXT_MAX).trim();
}

/** Let a burst of zoom input settle before the pages in view are drawn again, sharper. */
const ZOOM_SETTLE_MS = 120;

/** Retains drawn pages within the reader's count and character budgets, oldest out first. Keys
 * are `page:width`. The pictures of the page in view (`inView`, its key prefix `page:`) go last:
 * the pages around it are drawn at every width too, so with oldest-first alone a zoom and back,
 * or a narrow window and back, pushed out the very picture the reader returns to. */
export function cacheDrawnPage(
  cache: Map<string, ViewedPage>,
  key: string,
  result: ViewedPage,
  inView?: number,
) {
  cache.delete(key);
  // A page may still be shown, but never retained above the cache's own bound.
  const charactersIn = (page: ViewedPage) =>
    page.image.length + page.text.length + (page.readableText?.length ?? 0);
  if (charactersIn(result) > CACHED_CHARACTERS) return;
  cache.set(key, result);
  let characters = 0;
  for (const kept of cache.values()) characters += charactersIn(kept);
  const viewed = inView === undefined ? null : `${inView}:`;
  for (const lastPass of [false, true]) {
    for (const [oldest, kept] of cache) {
      if (cache.size <= CACHED_PAGES && characters <= CACHED_CHARACTERS) return;
      if (oldest === key) continue;
      if (!lastPass && viewed !== null && oldest.startsWith(viewed)) continue;
      cache.delete(oldest);
      characters -= charactersIn(kept);
    }
  }
}

/** The pages to draw, the one in view first and then outward from it, at most NEAR_PAGES, all
 * within `first`..`last` (the pages within a screen of the view). */
export function drawOrder(
  inView: number,
  first: number,
  last: number,
): number[] {
  const order: number[] = [];
  for (let step = 0; order.length < NEAR_PAGES; step += 1) {
    const below = inView + step;
    const above = inView - step;
    const anyLeft = below <= last || above >= first;
    if (!anyLeft) break;
    if (below >= first && below <= last) order.push(below);
    if (
      step > 0 &&
      above >= first &&
      above <= last &&
      order.length < NEAR_PAGES
    )
      order.push(above);
  }
  return order;
}

/** A toolbar button. It stays in the Tab order while it cannot be used (aria-disabled, not
 * disabled): Chromium drops the focus of a button that becomes disabled, and the keys with it.
 * That happens when, say, Zoom in reaches the largest size. */
function ReaderButton({
  className,
  unavailable,
  label,
  keys,
  onPress,
  children,
}: {
  className?: string;
  unavailable: boolean;
  /** The accessible name, where the button shows an icon only. */
  label?: string;
  keys?: string;
  onPress: () => void;
  children: ReactNode;
}) {
  return (
    <button
      className={className ? `reader-tool ${className}` : "reader-tool"}
      type="button"
      aria-label={label}
      aria-disabled={unavailable}
      aria-keyshortcuts={keys}
      onClick={() => {
        if (!unavailable) onPress();
      }}
    >
      {children}
    </button>
  );
}

/** The toolbar's icons: 20 px, drawn in the text's colour, never read out (each button has its
 * words, shown or as its name). */
const ICONS = {
  x: <path d="M5 5l10 10M15 5 5 15" strokeWidth="1.8" />,
  info: (
    <>
      <circle cx="10" cy="10" r="7.25" />
      <path d="M10 9v4.5" />
      <circle cx="10" cy="6.4" r=".6" fill="currentColor" />
    </>
  ),
  save: <path d="M10 3.5v9M6 9l4 4 4-4M4 15.5h12" strokeLinejoin="round" />,
  summary: <path d="M4 5.5h12M4 9.5h12M4 13.5h7" />,
  more: (
    <g fill="currentColor" stroke="none">
      <circle cx="4.5" cy="10" r="1.5" />
      <circle cx="10" cy="10" r="1.5" />
      <circle cx="15.5" cy="10" r="1.5" />
    </g>
  ),
  minus: <path d="M5 10h10" strokeWidth="1.8" />,
  plus: <path d="M5 10h10M10 5v10" strokeWidth="1.8" />,
} as const;

function Icon({ name }: { name: keyof typeof ICONS }) {
  return (
    <svg
      className="reader-icon"
      width="20"
      height="20"
      viewBox="0 0 20 20"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      aria-hidden="true"
      focusable="false"
    >
      {ICONS[name]}
    </svg>
  );
}

/** Whether a box can still scroll the way a page key goes. */
function canScrollToward(area: HTMLElement, key: string) {
  return key === "Home" || key === "PageUp"
    ? area.scrollTop > 0
    : area.scrollTop + area.clientHeight < area.scrollHeight - 1;
}

/** The keys that go to a page (D144) from the toolbar or the page's text, and the page each one
 * goes to. In the page column itself they scroll it, as anywhere else. */
const PAGE_KEYS = new Map<string, (page: number, last: number) => number>([
  ["Home", () => 0],
  ["PageUp", (page) => page - 1],
  ["PageDown", (page) => page + 1],
  ["End", (_page, last) => last],
]);

type DocumentReaderProps = {
  record: VaultRecord;
  viewPage: (
    page: number,
    width: number,
    password?: string,
  ) => Promise<ViewedPage>;
  /** Stops a page still being drawn when superseded or when the reader closes. */
  cancelView?: () => void;
  /** Where a quoted span of a page's text is on its picture (#292), exactly
   * or not at all. Without it, Show me in the document marks the text only. */
  pageBoxes?: (
    page: number,
    span: { start: number; end: number; quoted: string },
    password?: string,
  ) => Promise<PageBoxes>;
  onClose: () => void;
  /** The AI helper's actions (#72), where this computer can offer them. */
  ai?: ReaderAi;
  /** Opens on the clinic's reading aid, under its notice, when the record has one. The original is
   * always one tap away, and the notice comes first every time the aid is shown. */
  startWithAid?: boolean;
  /** A platform-native original reader, when the reading aid remains in the app. */
  onOpenOriginal?: () => void;
  /** Where the document is kept, in words: shown in the Details column. */
  placeLabel?: string;
  /** Save a copy of the document to this computer (the toolbar's Save a copy). */
  onSaveCopy?: () => void;
  /** Opens the document's own dialog: move, rename, hide and the rest (More… in Details). */
  onMore?: () => void;
};

/** Reads a stored document inside myCarlos: its pages one under another, scrolled as one. Each
 * page is drawn by the separate PDF helper, as a picture with its text for screen readers and
 * copying: nothing in the document runs here, and nothing is saved. A document locked with its
 * own password asks for it; the password is held only while the reader is open. */
export function DocumentReader(props: DocumentReaderProps) {
  // A document change starts a new reading session, including its password/cache.
  return <ReadingDocument key={props.record.id} {...props} />;
}

function ReadingDocument({
  record,
  viewPage,
  cancelView,
  pageBoxes,
  onClose,
  ai,
  startWithAid = false,
  onOpenOriginal,
  placeLabel,
  onSaveCopy,
  onMore,
}: DocumentReaderProps) {
  useI18n();
  const narrow = useMediaMatch(READER_NARROW);
  const aid = record.readingAid;
  const [view, setView] = useState<"aid" | "original">(
    aid && startWithAid ? "aid" : "original",
  );
  const showingAid = view === "aid" && Boolean(aid);
  const dialogRef = useRef<HTMLElement | null>(null);
  const closeRef = useRef<HTMLButtonElement | null>(null);
  const pageRef = useRef<HTMLDivElement | null>(null);
  const passwordRef = useRef<HTMLInputElement | null>(null);
  useModalFocus(true, dialogRef, onClose, closeRef);
  // The page most in view (from 0), as the column is scrolled.
  const [inView, setInView] = useState(0);
  // The pages within a screen of the view: the ones worth drawing.
  const [near, setNear] = useState({ first: 0, last: 0 });
  const [zoom, setZoom] = useState(1);
  // A pinch on the pages (issue #48): the zoom when it began, the spread of the fingers, and the
  // share of the column that was between them, so that point stays between them as it grows.
  const zoomNow = useRef(zoom);
  zoomNow.current = zoom;
  const pinch = useRef<{
    zoom: number;
    spread: number;
    shareX: number;
    shareY: number;
    // Where the fingers' midpoint was at the last move: the pages follow it when only the
    // fingers move and their spread does not change.
    lastX: number;
    lastY: number;
  } | null>(null);
  const pinchAt = useRef<{
    shareX: number;
    shareY: number;
    offsetX: number;
    offsetY: number;
  } | null>(null);
  const [fitWidth, setFitWidth] = useState(0);
  const [pageCount, setPageCount] = useState<number | null>(null);
  // The document could not be opened at all (its first page failed).
  const [error, setError] = useTextState();
  // The document's own password, once given: kept while the reader is open,
  // for the pages that follow, and gone with it.
  const [password, setPassword] = useState<string | undefined>(undefined);
  const [asking, setAsking] = useState(false);
  const [wrongTries, setWrongTries] = useState(0);
  const [typed, setTyped] = useState("");
  // A refused attempt remounts the field; keep keyboard retry in that field.
  useEffect(() => {
    if (asking && wrongTries > 0) passwordRef.current?.focus();
  }, [asking, wrongTries]);
  // Pages already drawn at a width ("page:width"), so that scrolling back is quick. Memory only.
  const drawn = useRef(new Map<string, ViewedPage>());
  // Pages that could not be drawn at a width: not asked again at that width.
  const failed = useRef(new Set<string>());
  // Each page's shape (height over width), once drawn.
  const shapes = useRef(new Map<number, number>());
  // Bumped when a page is drawn or fails: the column shows what is known now.
  const [drawCount, setDrawCount] = useState(0);
  // The one page being drawn: the helper draws one at a time, so the reader asks for one at a
  // time, the page in view first, and can stop it when it is no longer wanted.
  const drawing = useRef<{ page: number; width: number; token: symbol } | null>(
    null,
  );
  // The latest way to ask for a page; a new function alone asks for nothing.
  const viewPageRef = useRef(viewPage);
  viewPageRef.current = viewPage;
  const cancelViewRef = useRef(cancelView);
  cancelViewRef.current = cancelView;
  // Clear retained pages and stop native work before disposing this reading session.
  useEffect(
    () => () => {
      drawing.current = null;
      drawn.current.clear();
      cancelViewRef.current?.();
    },
    [],
  );
  // The AI helper: which panel is open, the words last selected in the page
  // text (a term to explain), and a summary sentence's place being shown.
  const [aiTool, setAiTool] = useState<AiTool | null>(null);
  const [textOpen, setTextOpen] = useState(false);
  // Each page's picture that has loaded (its `data:` URL), for `markQuiet`.
  const [loadedImages, setLoadedImages] = useState<Record<number, string>>({});
  const [highlight, setHighlight] = useState<SourceSpan | null>(null);
  const textRef = useRef<HTMLDivElement | null>(null);
  const summaryButtonRef = useRef<HTMLButtonElement | null>(null);
  const summaryTabRef = useRef<HTMLButtonElement | null>(null);
  const markRef = useRef<HTMLElement | null>(null);
  const sheets = useRef<(HTMLDivElement | null)[]>([]);
  // The quote's boxes on the picture (#292), for the highlight they were
  // asked for: `boxes` is empty when the helper could not place every word.
  const [placed, setPlaced] = useState<{
    key: string;
    boxes: Box[];
  } | null>(null);
  const firstBoxRef = useRef<HTMLSpanElement | null>(null);
  const pageBoxesRef = useRef(pageBoxes);
  pageBoxesRef.current = pageBoxes;
  const selected = useRef("");
  const offersAi = Boolean(ai);
  // Explain is switched off in the UI (AI_EXPLAIN_ENABLED): then no button
  // opens it and the selection, which only ever filled its box, is not read.
  const offersExplain = offersAi && AI_EXPLAIN_ENABLED;
  useEffect(() => {
    if (!offersExplain) return;
    const remember = () => {
      const selection = document.getSelection();
      if (
        selection &&
        !selection.isCollapsed &&
        textRef.current?.contains(selection.anchorNode)
      )
        selected.current = selection.toString().trim().slice(0, TERM_MAX);
    };
    document.addEventListener("selectionchange", remember);
    return () => document.removeEventListener("selectionchange", remember);
  }, [offersExplain]);

  // The document's facts (Details), in the same place as the summary: only one is open at a time.
  const [detailsOpen, setDetailsOpen] = useState(false);
  const detailsButtonRef = useRef<HTMLButtonElement | null>(null);
  // On a phone the summary (a tab) and the details take the place of the pages; on a computer
  // they are a column beside them.
  // On a phone the Document tab shows the pages while the summary is kept, hidden, not closed:
  // its answer stays, and going back to the Summary tab asks the model nothing again.
  const [phonePages, setPhonePages] = useState(true);
  const summaryInPlace =
    narrow && !phonePages && (aiTool !== null || detailsOpen);
  const columnHidden = narrow && phonePages;
  // The phone's Summary tab is the one selected.
  const summaryShown = narrow && !phonePages && aiTool !== null;

  useEffect(() => {
    // The page column exists only while the original is shown; measure again when it comes back.
    if (showingAid || summaryInPlace) return;
    // The width inside the column's padding, so that a page fitted to it does not scroll
    // sideways; never wider than a reading width.
    const measure = () => {
      const area = pageRef.current;
      if (!area) return;
      const style = getComputedStyle(area);
      const padding =
        parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
      const rem =
        parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
      setFitWidth(
        Math.max(
          1,
          Math.floor(
            Math.min(area.clientWidth - padding, READING_WIDTH_REM * rem),
          ),
        ),
      );
    };
    measure();
    // Measured again once a resize settles, not on each step of it.
    let settle: number | undefined;
    const observer = new ResizeObserver(() => {
      window.clearTimeout(settle);
      settle = window.setTimeout(measure, RESIZE_SETTLE_MS);
    });
    if (pageRef.current) observer.observe(pageRef.current);
    return () => {
      window.clearTimeout(settle);
      observer.disconnect();
    };
  }, [showingAid, summaryInPlace]);

  const cssWidth = Math.max(1, Math.round(fitWidth * zoom));
  const pictureWidth = Math.min(
    MAX_PICTURE_WIDTH,
    Math.max(1, Math.round(cssWidth * (window.devicePixelRatio || 1))),
  );
  // The width pages are drawn at: the picture width once a burst of zooms has settled. Until
  // then the pages already drawn are scaled to the new size.
  const [drawWidth, setDrawWidth] = useState(0);
  const inViewNow = useRef(0);
  useEffect(() => {
    if (!fitWidth) return;
    // A page being drawn at another size is no longer wanted: stopped now, not once the zoom has
    // settled. The queue is asked again, in case the size comes back to the one it was drawing.
    const now = drawing.current;
    if (now && now.width !== pictureWidth) {
      drawing.current = null;
      cancelViewRef.current?.();
    }
    // The first size, and a size the page in view was drawn at already, are used at once.
    if (
      drawn.current.size === 0 ||
      drawn.current.has(`${inViewNow.current}:${pictureWidth}`)
    ) {
      setDrawWidth(pictureWidth);
      return;
    }
    const timer = window.setTimeout(
      () => setDrawWidth(pictureWidth),
      ZOOM_SETTLE_MS,
    );
    return () => window.clearTimeout(timer);
  }, [fitWidth, pictureWidth]);

  const remember = (key: string, result: ViewedPage) =>
    cacheDrawnPage(drawn.current, key, result, inViewNow.current);

  // Draws the next page wanted: the page in view, then the pages around it, one at a time.
  useEffect(() => {
    if (showingAid || summaryInPlace || !drawWidth || asking) return;
    // A zoom is settling: nothing is drawn at the size it is leaving.
    if (drawWidth !== pictureWidth) return;
    const now = drawing.current;
    if (now) {
      if (now.width === drawWidth) return;
      // The size changed while a page was being drawn: that picture is no longer wanted.
      drawing.current = null;
      cancelViewRef.current?.();
    }
    const last = pageCount === null ? 0 : pageCount - 1;
    const order = drawOrder(
      Math.min(inView, last),
      Math.min(near.first, last),
      Math.min(near.last, last),
    );
    const next = order.find((page) => {
      const key = `${page}:${drawWidth}`;
      return !drawn.current.has(key) && !failed.current.has(key);
    });
    if (next === undefined) return;
    const key = `${next}:${drawWidth}`;
    const token = Symbol(key);
    drawing.current = { page: next, width: drawWidth, token };
    viewPageRef.current(next, drawWidth, password).then(
      (result) => {
        if (drawing.current?.token !== token) return;
        drawing.current = null;
        remember(key, result);
        if (result.width > 0)
          shapes.current.set(next, result.height / result.width);
        setPageCount(result.pageCount);
        setError("");
        setDrawCount((count) => count + 1);
      },
      (failure: unknown) => {
        if (drawing.current?.token !== token) return;
        drawing.current = null;
        const wrong = hasVaultErrorCode(failure, "pdf_wrong_password");
        if (wrong || hasVaultErrorCode(failure, "pdf_locked")) {
          if (wrong) setWrongTries((count) => count + 1);
          setAsking(true);
          return;
        }
        if (pageCount === null) {
          // The first page could not be drawn: the document cannot be read here.
          setError(deferredText(() => vaultErrorMessage(failure)));
          return;
        }
        // One page of an open document failed: it says so in its place, and the rest go on.
        failed.current.add(key);
        setDrawCount((count) => count + 1);
      },
    );
  }, [
    asking,
    drawCount,
    drawWidth,
    inView,
    near.first,
    near.last,
    pageCount,
    password,
    pictureWidth,
    showingAid,
    summaryInPlace,
  ]);

  // The picture shown for a page: at the drawing width, or another width while it is drawn again.
  const pictureOf = (page: number): ViewedPage | null => {
    const exact = drawn.current.get(`${page}:${drawWidth}`);
    if (exact) return exact;
    for (const [key, kept] of drawn.current)
      if (key.startsWith(`${page}:`)) return kept;
    return null;
  };
  const shapeOf = (page: number) =>
    shapes.current.get(page) ?? shapes.current.get(0) ?? LETTER_SHAPE;

  // Which page is in view, and which are near it, from where the column is scrolled. Also where
  // in its page the view's top is, so that a change of size above it (a page drawn in a shape of
  // its own, a zoom) leaves the reader where they were.
  // `share` is how far down the page the view's top is; `gap` is how far above the page's top it
  // is when it is in the gap over it (a page gone to with the page box): kept in pixels, as the
  // gap does not grow with a zoom.
  const anchor = useRef<{ page: number; share: number; gap: number } | null>(
    null,
  );
  const measureView = useCallback(() => {
    const area = pageRef.current;
    if (!area) return;
    const top = area.scrollTop;
    const bottom = top + area.clientHeight;
    let best = 0;
    let bestShown = -1;
    let first = -1;
    let last = -1;
    sheets.current.forEach((sheet, page) => {
      if (!sheet) return;
      const from = sheet.offsetTop;
      const to = from + sheet.offsetHeight;
      const shown = Math.min(to, bottom) - Math.max(from, top);
      if (shown > bestShown) {
        best = page;
        bestShown = shown;
      }
      if (to >= top - area.clientHeight && from <= bottom + area.clientHeight) {
        if (first < 0) first = page;
        last = page;
      }
    });
    const sheet = sheets.current[best];
    if (sheet)
      anchor.current = {
        page: best,
        share:
          Math.max(0, top - sheet.offsetTop) / Math.max(1, sheet.offsetHeight),
        gap: Math.max(0, sheet.offsetTop - top),
      };
    setInView(best);
    if (first >= 0)
      setNear((was) =>
        was.first === first && was.last === last ? was : { first, last },
      );
  }, []);
  const frame = useRef<number | null>(null);
  const onScroll = () => {
    if (frame.current !== null) return;
    frame.current = window.requestAnimationFrame(() => {
      frame.current = null;
      measureView();
    });
  };
  useEffect(
    () => () => {
      if (frame.current !== null) window.cancelAnimationFrame(frame.current);
    },
    [],
  );

  // Two fingers on the pages zoom them, one finger moves them (the column scrolls). The
  // browser's own pinch is off on the column (touch-action in styles.css), and a two-finger move
  // is taken here before it can scroll, so the pictures and the fingers stay together. The zoom
  // buttons stay for the keyboard, and for a mouse.
  useEffect(() => {
    const box = pageRef.current;
    if (!box || showingAid || summaryInPlace) return;
    const touchPoints = (event: TouchEvent) =>
      [event.touches[0], event.touches[1]].map((touch) => ({
        x: touch.clientX,
        y: touch.clientY,
      }));
    // One finger: a tap, and two taps close together zoom (the single-finger way in). The pages
    // are moved by the browser's own scroll; only a still, short touch counts as a tap.
    let down: Tap | null = null;
    let lastTap: Tap | null = null;
    const begin = (event: TouchEvent) => {
      if (event.touches.length !== 2) {
        pinch.current = null;
        if (event.touches.length === 1) {
          const touch = event.touches[0];
          down = { x: touch.clientX, y: touch.clientY, at: event.timeStamp };
        } else {
          down = null;
        }
        if (event.touches.length > 2) lastTap = null;
        return;
      }
      // A second finger: a pinch, never a tap.
      down = null;
      lastTap = null;
      const [a, b] = touchPoints(event);
      const middle = midpoint(a, b);
      const rect = box.getBoundingClientRect();
      pinch.current = {
        zoom: zoomNow.current,
        spread: spread(a, b),
        shareX: anchorShare(
          box.scrollLeft,
          middle.x - rect.left,
          box.scrollWidth,
        ),
        shareY: anchorShare(
          box.scrollTop,
          middle.y - rect.top,
          box.scrollHeight,
        ),
        lastX: middle.x,
        lastY: middle.y,
      };
    };
    const move = (event: TouchEvent) => {
      const start = pinch.current;
      if (!start || event.touches.length !== 2) return;
      if (event.cancelable) event.preventDefault();
      const [a, b] = touchPoints(event);
      const middle = midpoint(a, b);
      const rect = box.getBoundingClientRect();
      const next = pinchedZoom(
        start.zoom,
        start.spread,
        spread(a, b),
        ZOOM_MIN,
        ZOOM_MAX,
      );
      if (next !== zoomNow.current) {
        // The zoom changes: the layout effect puts the point that was between the fingers back
        // between them.
        pinchAt.current = {
          shareX: start.shareX,
          shareY: start.shareY,
          offsetX: middle.x - rect.left,
          offsetY: middle.y - rect.top,
        };
        setZoom(next);
      } else {
        // The zoom stays (the fingers only moved, or the pinch is at the end of the range): no
        // anchor is left behind for a later zoom, and the pages follow the fingers.
        pinchAt.current = null;
        box.scrollLeft += start.lastX - middle.x;
        box.scrollTop += start.lastY - middle.y;
      }
      start.lastX = middle.x;
      start.lastY = middle.y;
    };
    const end = (event: TouchEvent) => {
      if (event.touches.length >= 2) return;
      if (pinch.current) setZoom((current) => settledZoom(current));
      // No anchor is cleared here: a move that changed the zoom has its anchor consumed by the
      // layout effect at that commit, and a move that did not change it left none (see move), so
      // none can be stale for a later zoom; clearing here could drop the anchor of the last move
      // if the lift beats React's commit of it.
      const wasPinching = pinch.current !== null;
      pinch.current = null;
      if (wasPinching) {
        down = null;
        lastTap = null;
        return;
      }
      if (event.type !== "touchend" || event.touches.length !== 0 || !down) {
        down = null;
        return;
      }
      const lifted = event.changedTouches[0];
      const up: Tap | null = lifted
        ? { x: lifted.clientX, y: lifted.clientY, at: event.timeStamp }
        : null;
      const began = down;
      down = null;
      if (!up || !isTap(began, up)) {
        lastTap = null;
        return;
      }
      if (!isDoubleTap(lastTap, up)) {
        lastTap = up;
        return;
      }
      lastTap = null;
      const rect = box.getBoundingClientRect();
      const offsetX = up.x - rect.left;
      const offsetY = up.y - rect.top;
      const next = doubleTapZoom(zoomNow.current, ZOOM_MIN, ZOOM_MAX);
      if (next === zoomNow.current) return;
      pinchAt.current = {
        shareX: anchorShare(box.scrollLeft, offsetX, box.scrollWidth),
        shareY: anchorShare(box.scrollTop, offsetY, box.scrollHeight),
        offsetX,
        offsetY,
      };
      setZoom(next);
    };
    box.addEventListener("touchstart", begin, { passive: true });
    box.addEventListener("touchmove", move, { passive: false });
    box.addEventListener("touchend", end, { passive: true });
    box.addEventListener("touchcancel", end, { passive: true });
    return () => {
      box.removeEventListener("touchstart", begin);
      box.removeEventListener("touchmove", move);
      box.removeEventListener("touchend", end);
      box.removeEventListener("touchcancel", end);
    };
  }, [showingAid, summaryInPlace]);

  // A page asked for (the page box, a page key, Show me in the document): scrolled to once its
  // place is laid out, its top just under the column's top edge.
  const [goTo, setGoTo] = useState<{ page: number; at: number } | null>(null);
  const showPage = (page: number) => {
    setInView(page);
    setGoTo({ page, at: Date.now() });
  };
  // The pages are laid out at the new size before they are painted. Then: a pinch puts the point
  // that was between the fingers back between them; a page asked for is scrolled to; otherwise
  // the view stays on the place in its page it was on, whatever changed size above it.
  useLayoutEffect(() => {
    const box = pageRef.current;
    if (!box) return;
    const at = pinchAt.current;
    if (at) {
      pinchAt.current = null;
      box.scrollLeft = scrollKeeping(at.shareX, at.offsetX, box.scrollWidth);
      box.scrollTop = scrollKeeping(at.shareY, at.offsetY, box.scrollHeight);
      measureView();
      return;
    }
    if (goTo) {
      const sheet = sheets.current[goTo.page];
      if (!sheet) return;
      const gap = parseFloat(getComputedStyle(box).paddingTop) || 0;
      box.scrollTop = Math.max(0, sheet.offsetTop - gap);
      setGoTo(null);
      measureView();
      return;
    }
    const kept = anchor.current;
    const sheet = kept ? sheets.current[kept.page] : null;
    if (!kept || !sheet) return;
    const want = Math.max(
      0,
      Math.round(sheet.offsetTop + kept.share * sheet.offsetHeight - kept.gap),
    );
    if (Math.abs(box.scrollTop - want) > 1) box.scrollTop = want;
  }, [cssWidth, drawCount, pageCount, goTo, measureView]);
  // Once the column is laid out (opened, or back from the aid or the summary tab), the pages near
  // the view are known.
  useLayoutEffect(() => {
    if (!showingAid && !summaryInPlace) measureView();
  }, [showingAid, summaryInPlace, pageCount, measureView]);

  // Focus lands on the new view's start, so a screen reader hears the notice first: when the
  // reader opens straight onto the aid, and after every switch.
  const initialAid = useRef(showingAid);
  const shownBefore = useRef(showingAid);
  useEffect(() => {
    if (initialAid.current && showingAid) {
      document.getElementById("reading-aid-title")?.focus();
      return;
    }
    if (shownBefore.current === showingAid) return;
    shownBefore.current = showingAid;
    if (showingAid) document.getElementById("reading-aid-title")?.focus();
    else pageRef.current?.focus();
  }, [showingAid]);

  const last = pageCount === null ? null : pageCount - 1;
  const onPage = last === null ? 0 : Math.min(inView, last);
  inViewNow.current = onPage;
  const current = pictureOf(onPage);
  const loading = pageCount === null && !asking && !error;
  // The text box keeps its height while its page is drawn. Emptied, it would let a scrolling
  // reader scroll up, and the new text would then come back under the toolbar (WebKit has no
  // scroll anchoring to keep the focused box in place).
  const textHeight = useRef(0);
  useLayoutEffect(() => {
    if (current && textRef.current)
      textHeight.current = textRef.current.offsetHeight;
  });
  // A document that asks for its password, or fails, takes the pages away. If the focus was in
  // them, it goes to the password field or the column, not to the window, so the keys go on
  // working. A layout effect: the focus moves in the same commit that removes them.
  useLayoutEffect(() => {
    if (!(asking || error)) return;
    // In case a removed element is still reported as focused.
    const focused = document.activeElement;
    if (focused && focused !== document.body && focused.isConnected) return;
    if (asking) passwordRef.current?.focus();
    else pageRef.current?.focus({ preventScroll: true });
  }, [asking, error]);

  const giveDocumentPassword = (event: FormEvent) => {
    event.preventDefault();
    if (!typed) return;
    setPassword(typed);
    setTyped("");
    setAsking(false);
    // The form goes away with its focus: the column takes it, so that the keys go on working.
    pageRef.current?.focus();
  };

  // A document of one page has no page box and no page keys.
  const turnsPages = last !== null && last > 0;
  const goToPage = (target: number, keepText = false) => {
    if (last === null || target < 0 || target > last) return;
    setHighlight(null);
    if (!keepText) setTextOpen(false);
    showPage(target);
  };
  // Home, End, Page Up and Page Down go to a page from the toolbar, and from the page's text at
  // its top or end. In the page column they scroll it, as anywhere else; in a box that takes
  // typing, Home and End move in what is typed. A key with Ctrl, Alt, Shift or Cmd is left to
  // the system, and so is a key with no page to go to.
  const pageWithKeys = (event: KeyboardEvent<HTMLElement>) => {
    const to = PAGE_KEYS.get(event.key);
    // The reading aid and the summary have no pages: the keys scroll them.
    if (!to || showingAid || summaryInPlace || !turnsPages || last === null)
      return;
    if (event.defaultPrevented) return;
    if (event.ctrlKey || event.altKey || event.shiftKey || event.metaKey)
      return;
    const target = event.target;
    if (
      target instanceof HTMLInputElement ||
      target instanceof HTMLTextAreaElement ||
      target instanceof HTMLSelectElement ||
      (target instanceof HTMLElement && target.isContentEditable)
    )
      return;
    if (target instanceof Node && pageRef.current?.contains(target)) return;
    // In the summary or the details the keys scroll that column.
    if (target instanceof Element && target.closest(".native-reader-column"))
      return;
    const inText =
      textRef.current !== null &&
      target instanceof Node &&
      textRef.current.contains(target);
    if (inText && canScrollToward(textRef.current as HTMLElement, event.key))
      return;
    const next = to(onPage, last);
    if (next === onPage || next < 0 || next > last) return;
    event.preventDefault();
    goToPage(next, inText);
  };

  // The page box: what is typed, while it is being typed; otherwise the page in view.
  const [pageTyped, setPageTyped] = useState<string | null>(null);
  const pageBoxRef = useRef<HTMLInputElement | null>(null);
  const goToTyped = (event?: FormEvent) => {
    event?.preventDefault();
    // After Enter the box keeps the focus with its number selected, so the next number typed
    // replaces it (once the page in view is shown in it).
    if (event)
      window.requestAnimationFrame(() => {
        if (document.activeElement === pageBoxRef.current)
          pageBoxRef.current?.select();
      });
    if (pageTyped === null || last === null) return;
    const asked = Number.parseInt(pageTyped, 10);
    setPageTyped(null);
    if (!Number.isFinite(asked)) return;
    goToPage(Math.min(last, Math.max(0, asked - 1)));
  };

  // The page in view, said once scrolling has stopped, not at every page passed.
  // The first page is said as soon as it is shown.
  const [said, setSaid] = useState<number | null>(null);
  useEffect(() => {
    if (pageCount === null) return;
    if (said === null) {
      setSaid(onPage);
      return;
    }
    const timer = window.setTimeout(() => setSaid(onPage), ANNOUNCE_SETTLE_MS);
    return () => window.clearTimeout(timer);
  }, [onPage, pageCount, said]);
  const where =
    pageCount === null
      ? ""
      : translateNow("interface.reader.where", {
          page: onPage + 1,
          total: pageCount,
        });

  const zoomable = pageCount !== null && !asking && !error;
  const pageText = current ? (current.readableText ?? current.text) : "";
  // A summary sentence's place, on the page in view. Offsets are into the page text as read;
  // the text shown here is trimmed, so they move with it.
  const lead = pageText.length - pageText.trimStart().length;
  const shownText = pageText.trim();
  const marked =
    highlight && current && highlight.page === onPage
      ? {
          start: Math.max(
            0,
            Math.min(shownText.length, highlight.start - lead),
          ),
          end: Math.max(0, Math.min(shownText.length, highlight.end - lead)),
        }
      : null;
  // Each "Show me in the document" brings the words into view and focus, even
  // the same words again: the highlight is a new object each time. Only the
  // text box scrolls to them: the focus stays on the marked words, the
  // version a screen reader reads, and the pages keep their own scroll.
  const hasCurrent = Boolean(current);
  useEffect(() => {
    const mark = markRef.current;
    // The text's own scrolling box (the focusable region inside the details),
    // not the details around it, which never scrolls.
    const box = mark?.closest<HTMLElement>(".native-reader-text > div");
    if (mark && box) centreIn(box, mark);
    mark?.focus({ preventScroll: true });
  }, [highlight, hasCurrent]);
  // The same words on the page picture (#292), asked of the PDF helper once
  // for each quote shown.
  const placeKey =
    highlight && current && highlight.page === onPage && !showingAid
      ? `${onPage}:${highlight.start}:${highlight.end}`
      : null;
  const quoted =
    placeKey && highlight ? pageText.slice(highlight.start, highlight.end) : "";
  const latestKey = useRef<string | null>(null);
  latestKey.current = placeKey;
  useEffect(() => {
    const ask = pageBoxesRef.current;
    if (!placeKey || !ask || !highlight || !quoted.trim()) return;
    if (placed?.key === placeKey) return;
    let settled = false;
    const settle = (boxes: Box[]) => {
      if (settled || latestKey.current !== placeKey) return;
      settled = true;
      setPlaced({ key: placeKey, boxes });
    };
    ask(
      highlight.page,
      { start: highlight.start, end: highlight.end, quoted },
      password,
    ).then(
      (answer) => settle(boxesToDraw(answer)),
      () => settle([]),
    );
    // `placed` is read, not watched: an answer must not ask again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [placeKey, quoted, password]);
  const boxes = placed && placed.key === placeKey ? placed.boxes : null;
  // While the picture shows the quote (its boxes are drawn), the marked words in the text stay for
  // assistive technology and the keys (the focus, the reading, Tab) but are not drawn a second
  // time: a sighted reader sees the picture's highlight only. Where the words could not be placed
  // on the picture, the text mark is the highlight and is drawn.
  // Only once the picture has actually loaded: a broken or unfinished image must never leave the
  // quote unmarked everywhere. While a new quote's boxes are on their way the previous quiet state
  // is kept (no flash of the text highlight beside the picture); if nothing could be placed the
  // text mark is drawn.
  const pictureLoaded = Boolean(
    current && loadedImages[onPage] === current.image,
  );
  const wasQuiet = useRef(false);
  const boxesPending = Boolean(
    marked && placeKey && pageBoxes && boxes === null,
  );
  const markQuiet =
    pictureLoaded &&
    Boolean(marked) &&
    (boxes ? boxes.length > 0 : boxesPending && wasQuiet.current);
  wasQuiet.current = markQuiet;
  // The column scrolls itself to the first box, on each press as well. The place kept for later
  // layout changes is taken at once: left to the next frame's scroll handler, a page that finished
  // drawing in between put the view back on the page's top, with the box below the fold.
  useEffect(() => {
    const area = pageRef.current;
    const first = firstBoxRef.current;
    if (!area || !first) return;
    centreIn(area, first);
    measureView();
  }, [highlight, boxes, measureView]);
  // The page text and its highlight, and the AI helper, belong to the original view only; the
  // clinician-approved aid is never shown beside or acted on by the helper.
  const openAid = () => {
    initialAid.current = false;
    setAiTool(null);
    setDetailsOpen(false);
    setHighlight(null);
    setTextOpen(false);
    setMenuOpen(false);
    setView("aid");
  };
  const showSource = (span: SourceSpan) => {
    // A kept answer's place on a page this document does not have is not
    // shown: the page asked for could not be drawn.
    if (pageCount !== null && span.page >= pageCount) return;
    // Back to the original first, and on a phone back to the pages from the summary tab, so the
    // column goes to the page the words are on.
    setView("original");
    setDetailsOpen(false);
    setPhonePages(true);
    setHighlight({ ...span });
    setTextOpen(true);
    showPage(span.page);
  };
  // Opening a tool may wait for the AI helper's notice; closing never does.
  const toggleAi = (tool: AiTool) => {
    if (tool === "explain" && !AI_EXPLAIN_ENABLED) return;
    if (aiTool === tool) {
      setAiTool(null);
      return;
    }
    const open = () => {
      setDetailsOpen(false);
      setPhonePages(false);
      setAiTool(tool);
    };
    if (ai?.beforeFirstUse) ai.beforeFirstUse(open);
    else open();
  };
  const closeAi = () => {
    setAiTool(null);
    (narrow ? summaryTabRef : summaryButtonRef).current?.focus();
  };
  const toggleDetails = () => {
    setAiTool(null);
    setDetailsOpen((open) => !open);
  };
  // Back on the button that opened the details: Details in the bar, or More on a phone.
  const closeDetails = () => {
    setDetailsOpen(false);
    (narrow ? menuButtonRef : detailsButtonRef).current?.focus();
  };
  // The column's own heading takes the focus when it opens on a phone, in place of the pages: the
  // focus was on the menu, which closed.
  useEffect(() => {
    if (narrow && detailsOpen)
      document.getElementById("reader-details-title")?.focus();
  }, [narrow, detailsOpen]);

  // The More menu (a phone): Details, Save a copy and the size, which have no room in the bar.
  const [menuOpen, setMenuOpen] = useState(false);
  const menuButtonRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    if (!menuOpen) return;
    menuRef.current
      ?.querySelector<HTMLElement>(
        '[role="menuitem"]:not([aria-disabled="true"])',
      )
      ?.focus();
    const away = (event: PointerEvent) => {
      if (
        event.target instanceof Node &&
        !menuRef.current?.contains(event.target) &&
        !menuButtonRef.current?.contains(event.target)
      )
        setMenuOpen(false);
    };
    document.addEventListener("pointerdown", away);
    return () => document.removeEventListener("pointerdown", away);
  }, [menuOpen]);
  useEffect(() => {
    if (!narrow) setMenuOpen(false);
  }, [narrow]);
  const menuKeys = (event: KeyboardEvent<HTMLDivElement>) => {
    const items = Array.from(
      menuRef.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [],
    );
    const at = items.indexOf(document.activeElement as HTMLElement);
    const move = (to: number) => {
      event.preventDefault();
      items[(to + items.length) % items.length]?.focus();
    };
    if (event.key === "ArrowDown") move(at + 1);
    else if (event.key === "ArrowUp") move(at - 1);
    else if (event.key === "Home") move(0);
    else if (event.key === "End") move(items.length - 1);
    else if (event.key === "Escape" || event.key === "Tab") {
      // Escape closes the menu only, not the reader under it.
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        event.nativeEvent.stopImmediatePropagation();
      }
      setMenuOpen(false);
      if (event.key === "Escape") menuButtonRef.current?.focus();
    }
  };
  const fromMenu = (action: () => void) => () => {
    setMenuOpen(false);
    menuButtonRef.current?.focus();
    action();
  };
  const zoomOut = () => setZoom((now) => Math.max(ZOOM_MIN, now / ZOOM_STEP));
  const zoomIn = () => setZoom((now) => Math.min(ZOOM_MAX, now * ZOOM_STEP));
  const percent = Math.round(zoom * 100);

  const saveLabel = translateNow("reader.saveCopy");
  const detailsLabel = translateNow("reader.details");
  const summaryLabel = translateNow("ai.summary.button");
  const showsPages = !showingAid && !summaryInPlace;
  const menuItems: {
    label: string;
    action: () => void;
    unavailable?: boolean;
  }[] = narrow
    ? [
        ...(aid && !showingAid
          ? [{ label: translateNow("readingAid.open"), action: openAid }]
          : []),
        {
          label: detailsLabel,
          action: () => {
            setDetailsOpen(true);
            setPhonePages(false);
          },
        },
        ...(onSaveCopy ? [{ label: saveLabel, action: onSaveCopy }] : []),
        ...(offersExplain && !showingAid
          ? [
              {
                label: translateNow("ai.explain.title"),
                action: () => toggleAi("explain"),
              },
            ]
          : []),
        ...(showsPages && zoomable
          ? [
              {
                label: translateNow("reader.zoomIn"),
                action: zoomIn,
                unavailable: zoom >= ZOOM_MAX,
              },
              {
                label: translateNow("reader.zoomOut"),
                action: zoomOut,
                unavailable: zoom <= ZOOM_MIN,
              },
              {
                label: translateNow("reader.fit", { percent }),
                action: () => setZoom(1),
                unavailable: zoom === 1,
              },
            ]
          : []),
      ]
    : [];

  const pageSheets =
    pageCount === null
      ? loading || asking
        ? [0]
        : []
      : [...Array(pageCount).keys()];

  return (
    <div className="dialog-backdrop native-reader-backdrop" role="presentation">
      <section
        ref={dialogRef}
        className={`record-dialog native-reader native-reader-full${
          marked ? " native-reader-highlighting" : ""
        }${narrow ? " native-reader-narrow" : ""}`}
        role="dialog"
        aria-modal="true"
        aria-labelledby="reader-title"
        aria-describedby="reader-trust"
        // A click on the reader's text keeps the focus in it, for the keys.
        tabIndex={-1}
        onKeyDown={pageWithKeys}
      >
        {/* The toolbar: the document on the left; the page box and the size in the middle; the
            summary, the details, Save a copy and Close on the right. On a phone the middle and
            Details and Save go into More, and the summary is a tab under the bar. */}
        <header className="native-reader-bar">
          <div className="native-reader-name">
            <h2 id="reader-title">{record.displayName}</h2>
            <p id="reader-trust">
              <RecordSource record={record} />
            </p>
            {record.clinicServiceDate !== undefined && (
              <p className="native-reader-service-date">
                <ClinicServiceDate value={record.clinicServiceDate} />
              </p>
            )}
          </div>
          {!narrow && showsPages && pageCount !== null && !asking && !error && (
            <div className="native-reader-middle">
              {turnsPages && (
                <form className="native-reader-pagebox" onSubmit={goToTyped}>
                  <input
                    ref={pageBoxRef}
                    type="text"
                    inputMode="numeric"
                    enterKeyHint="go"
                    autoComplete="off"
                    aria-label={translateNow("reader.pageBox")}
                    aria-describedby="reader-page-total"
                    size={Math.max(1, String(pageCount).length)}
                    value={pageTyped ?? String(onPage + 1)}
                    onFocus={(event) => event.currentTarget.select()}
                    onChange={(event) =>
                      setPageTyped(event.target.value.replace(/[^0-9]/g, ""))
                    }
                    onBlur={() => goToTyped()}
                    onKeyDown={(event) => {
                      if (event.key === "Escape" && pageTyped !== null) {
                        event.preventDefault();
                        event.stopPropagation();
                        event.nativeEvent.stopImmediatePropagation();
                        setPageTyped(null);
                      }
                    }}
                  />
                  <span id="reader-page-total">
                    {translateNow("reader.pageOf", { total: pageCount })}
                  </span>
                </form>
              )}
              {turnsPages && <span className="native-reader-divider" />}
              <ReaderButton
                className="native-reader-icon-tool"
                label={translateNow("reader.zoomOut")}
                unavailable={!zoomable || zoom <= ZOOM_MIN}
                onPress={zoomOut}
              >
                <Icon name="minus" />
              </ReaderButton>
              <ReaderButton
                className="native-reader-fit"
                label={translateNow("reader.fit", { percent })}
                unavailable={!zoomable || zoom === 1}
                onPress={() => setZoom(1)}
              >
                {translateNow("interface.reader.zoom", { percent })}
              </ReaderButton>
              <ReaderButton
                className="native-reader-icon-tool"
                label={translateNow("reader.zoomIn")}
                unavailable={!zoomable || zoom >= ZOOM_MAX}
                onPress={zoomIn}
              >
                <Icon name="plus" />
              </ReaderButton>
            </div>
          )}
          <div className="native-reader-actions">
            {!narrow && aid && !showingAid && (
              <button className="reader-tool" type="button" onClick={openAid}>
                {translateNow("readingAid.open")}
              </button>
            )}
            {!narrow && ai && !showingAid && (
              <button
                ref={summaryButtonRef}
                className="reader-tool native-reader-summary"
                type="button"
                aria-expanded={aiTool === "summary"}
                aria-controls={
                  aiTool === "summary" ? "reader-ai-panel" : undefined
                }
                onClick={() => toggleAi("summary")}
              >
                <Icon name="summary" />
                <span>{summaryLabel}</span>
              </button>
            )}
            {!narrow && offersExplain && !showingAid && (
              <button
                className="reader-tool"
                type="button"
                aria-expanded={aiTool === "explain"}
                aria-controls={
                  aiTool === "explain" ? "reader-ai-panel" : undefined
                }
                onClick={() => toggleAi("explain")}
              >
                <span>{translateNow("ai.explain.title")}</span>
              </button>
            )}
            {!narrow && (
              <button
                ref={detailsButtonRef}
                className="reader-tool native-reader-labelled"
                type="button"
                aria-expanded={detailsOpen}
                aria-controls={detailsOpen ? "reader-details" : undefined}
                onClick={toggleDetails}
              >
                <Icon name="info" />
                <span>{detailsLabel}</span>
              </button>
            )}
            {!narrow && onSaveCopy && (
              <button
                className="reader-tool native-reader-labelled"
                type="button"
                onClick={onSaveCopy}
              >
                <Icon name="save" />
                <span>{saveLabel}</span>
              </button>
            )}
            {narrow && menuItems.length > 0 && (
              <span className="native-reader-more">
                <button
                  ref={menuButtonRef}
                  className="reader-tool native-reader-icon-tool"
                  type="button"
                  aria-label={translateNow("reader.more")}
                  aria-haspopup="menu"
                  aria-expanded={menuOpen}
                  aria-controls={menuOpen ? "reader-more-menu" : undefined}
                  onClick={() => setMenuOpen((open) => !open)}
                >
                  <Icon name="more" />
                </button>
                {menuOpen && (
                  <div
                    ref={menuRef}
                    id="reader-more-menu"
                    className="native-reader-menu"
                    role="menu"
                    aria-label={translateNow("reader.more")}
                    onKeyDown={menuKeys}
                  >
                    {menuItems.map((item) => (
                      <button
                        key={item.label}
                        type="button"
                        role="menuitem"
                        tabIndex={-1}
                        aria-disabled={item.unavailable ? true : undefined}
                        onClick={
                          item.unavailable ? undefined : fromMenu(item.action)
                        }
                      >
                        {item.label}
                      </button>
                    ))}
                  </div>
                )}
              </span>
            )}
            <span className="native-reader-divider" />
            <button
              ref={closeRef}
              className="reader-tool native-reader-icon-tool native-reader-close"
              type="button"
              aria-label={translateNow("reader.close")}
              onClick={onClose}
            >
              <Icon name="x" />
            </button>
          </div>
        </header>
        {narrow && ai && !showingAid && !(detailsOpen && !phonePages) && (
          <div
            className="native-reader-tabs"
            role="tablist"
            aria-label={translateNow("reader.tabs")}
          >
            <button
              id="reader-tab-document"
              type="button"
              role="tab"
              aria-selected={!summaryShown}
              aria-controls="reader-pages"
              tabIndex={summaryShown ? -1 : 0}
              onClick={() => setPhonePages(true)}
              onKeyDown={(event) => {
                if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
                  event.preventDefault();
                  summaryTabRef.current?.focus();
                }
              }}
            >
              {translateNow("reader.tab.document")}
            </button>
            <button
              ref={summaryTabRef}
              id="reader-tab-summary"
              type="button"
              role="tab"
              aria-selected={summaryShown}
              aria-controls={summaryShown ? "reader-ai-panel" : undefined}
              tabIndex={summaryShown ? 0 : -1}
              onClick={() => {
                if (aiTool !== "summary") toggleAi("summary");
                else setPhonePages(false);
              }}
              onKeyDown={(event) => {
                if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
                  event.preventDefault();
                  (
                    event.currentTarget
                      .previousElementSibling as HTMLElement | null
                  )?.focus();
                }
              }}
            >
              {translateNow("reader.tab.summary")}
            </button>
          </div>
        )}
        {showingAid && aid ? (
          <ReadingAidView
            aid={aid}
            reviewedAtMs={aid.reviewedAtMs}
            onOpenOriginal={() => {
              if (onOpenOriginal) {
                onOpenOriginal();
                return;
              }
              initialAid.current = false;
              setView("original");
            }}
          />
        ) : (
          <div
            className={`native-reader-body${
              (aiTool || detailsOpen) && !columnHidden
                ? " native-reader-with-column"
                : ""
            }`}
          >
            {!summaryInPlace && (
              <div className="native-reader-main">
                <p
                  className={loading ? "native-dialog-status" : "sr-only"}
                  role="status"
                >
                  {loading
                    ? translateNow("interface.reader.opening", { page: 1 })
                    : said !== null && pageCount !== null
                      ? translateNow("interface.reader.where", {
                          page: said + 1,
                          total: pageCount,
                        })
                      : ""}
                </p>
                {asking && (
                  <form
                    className="native-reader-password"
                    onSubmit={giveDocumentPassword}
                  >
                    <p id="reader-password-help">
                      {translateNow(
                        "interface.DocumentReader.thisDocumentIsLockedWithItsOwn",
                      )}
                    </p>
                    <label htmlFor="reader-password">
                      {translateNow(
                        "interface.DocumentReader.documentPassword",
                      )}
                    </label>
                    <input
                      ref={passwordRef}
                      id="reader-password"
                      type="password"
                      autoComplete="off"
                      spellCheck={false}
                      value={typed}
                      aria-describedby={
                        wrongTries
                          ? "reader-password-help reader-password-error"
                          : "reader-password-help"
                      }
                      aria-invalid={wrongTries ? true : undefined}
                      onChange={(event) => setTyped(event.target.value)}
                    />
                    {wrongTries > 0 && (
                      <p
                        id="reader-password-error"
                        role="alert"
                        key={wrongTries}
                      >
                        {translateNow(
                          "interface.DocumentReader.thatPasswordDidNotOpenTheDocument",
                        )}
                      </p>
                    )}
                    <button className="button primary" disabled={!typed}>
                      {translateNow("interface.DocumentReader.open")}
                    </button>
                  </form>
                )}
                {error && <p role="alert">{error}</p>}
                {/* The pages, one under another, scrolled as one. Focusable, so that the arrow
                    and page keys scroll it where the webview does not focus scrolling areas. */}
                <div className="native-reader-stage">
                  <div
                    id="reader-pages"
                    className="native-reader-page"
                    aria-busy={loading}
                    ref={pageRef}
                    tabIndex={0}
                    role="region"
                    aria-label={translateNow("reader.pages")}
                    onScroll={onScroll}
                  >
                    {!asking &&
                      !error &&
                      pageSheets.map((page) => {
                        const picture = pictureOf(page);
                        const broken =
                          !picture &&
                          failed.current.has(`${page}:${drawWidth}`);
                        const width = cssWidth;
                        const height = Math.round(
                          width *
                            (picture && picture.width > 0
                              ? picture.height / picture.width
                              : shapeOf(page)),
                        );
                        const boxesHere =
                          page === onPage && boxes && boxes.length > 0
                            ? boxes
                            : null;
                        return (
                          <div
                            key={page}
                            ref={(sheet) => {
                              sheets.current[page] = sheet;
                            }}
                            className={`native-reader-sheet${
                              picture ? "" : " native-reader-sheet-waiting"
                            }`}
                            data-page={page + 1}
                            style={{
                              width: `${width}px`,
                              height: `${height}px`,
                            }}
                          >
                            {picture ? (
                              <span className="native-reader-picture">
                                <img
                                  src={picture.image}
                                  alt={
                                    pageCount === null
                                      ? ""
                                      : translateNow("interface.reader.where", {
                                          page: page + 1,
                                          total: pageCount,
                                        })
                                  }
                                  style={{ width: `${width}px` }}
                                  onLoad={() =>
                                    setLoadedImages((was) => ({
                                      ...was,
                                      [page]: picture.image,
                                    }))
                                  }
                                  onError={() =>
                                    setLoadedImages((was) => {
                                      const next = { ...was };
                                      delete next[page];
                                      return next;
                                    })
                                  }
                                />
                                {/* The quoted words on the picture: for seeing only. The marked
                                    text below is what a screen reader reads (#292). */}
                                {boxesHere && (
                                  <span
                                    className="native-reader-boxes"
                                    aria-hidden="true"
                                  >
                                    {boxesHere.map((box, index) => (
                                      <span
                                        key={index}
                                        ref={
                                          index === 0 ? firstBoxRef : undefined
                                        }
                                        style={boxStyle(box)}
                                      />
                                    ))}
                                  </span>
                                )}
                              </span>
                            ) : broken && pageCount !== null ? (
                              <p className="native-reader-sheet-failed">
                                {translateNow("reader.android.pageFailed", {
                                  page: page + 1,
                                  total: pageCount,
                                })}
                              </p>
                            ) : null}
                          </div>
                        );
                      })}
                  </div>
                  {/* Where the reader is, over the pages: for seeing only. The page box (on a
                      computer) and the status line above say it to a screen reader. */}
                  {turnsPages && !asking && !error && (
                    <p className="native-reader-pill" aria-hidden="true">
                      {where}
                    </p>
                  )}
                </div>
                {/* The size, said when it changes: by the buttons, by a pinch or two taps,
                    and on a phone where no percentage is on the screen. */}
                {showsPages && zoomable && (
                  <p
                    className="sr-only native-reader-zoom-said"
                    aria-live="polite"
                  >
                    {translateNow("interface.reader.zoom", { percent })}
                  </p>
                )}
                {/* Said once the boxes are known (#292). A live region of its
                    own, beside the reader's status, which says the page. */}
                {pageBoxes && (
                  <p className="sr-only" id="reader-marked" aria-live="polite">
                    {boxes && highlight
                      ? translateNow(
                          boxes.length > 0
                            ? "interface.reader.markedOnPage"
                            : "interface.reader.markedInText",
                          { page: highlight.page + 1 },
                        )
                      : ""}
                  </p>
                )}
                {/* The text of the page in view, for a screen reader and for copying. Kept while
                    its page is drawn (empty and busy), so that a page reached with the keys from
                    inside the text keeps the focus there, and the box stays open. */}
                {pageCount !== null && !asking && !error && (
                  <details
                    className={`native-reader-text${
                      markQuiet ? " native-reader-text-mark-quiet" : ""
                    }`}
                    open={textOpen}
                    onToggle={(event) => setTextOpen(event.currentTarget.open)}
                  >
                    <summary id="reader-text-title">
                      {/* "This page" is the page in view, as the pill says. */}
                      {translateNow("interface.DocumentReader.textOnThisPage")}
                    </summary>
                    {/* Focusable and scrolled on its own, so that a click in the
                        text lets the keys scroll it, and the page keys go to the
                        next page only at its top or end. */}
                    <div
                      ref={textRef}
                      tabIndex={0}
                      role="region"
                      aria-labelledby="reader-text-title"
                      aria-busy={!current}
                      style={
                        current
                          ? undefined
                          : { minHeight: `${textHeight.current}px` }
                      }
                    >
                      {!current ? (
                        ""
                      ) : !shownText ? (
                        translateNow(
                          "interface.DocumentReader.noTextCouldBeReadOnThis",
                        )
                      ) : marked && marked.end > marked.start ? (
                        <>
                          {shownText.slice(0, marked.start)}
                          <mark ref={markRef} tabIndex={-1}>
                            {shownText.slice(marked.start, marked.end)}
                          </mark>
                          {shownText.slice(marked.end)}
                        </>
                      ) : (
                        shownText
                      )}
                    </div>
                  </details>
                )}
              </div>
            )}
            {detailsOpen && (
              <aside
                id="reader-details"
                className="native-reader-column native-reader-details"
                aria-labelledby="reader-details-title"
                hidden={columnHidden}
              >
                <button
                  className="reader-tool native-reader-icon-tool native-reader-column-close"
                  type="button"
                  aria-label={translateNow("reader.closeDetails")}
                  onClick={closeDetails}
                >
                  <Icon name="x" />
                </button>
                <h3 id="reader-details-title" tabIndex={-1}>
                  {detailsLabel}
                </h3>
                <dl className="record-metadata native-reader-facts">
                  <div>
                    <dt>{translateNow("library.column.added")}</dt>
                    <dd>{new Date(record.importedAtMs).toLocaleString()}</dd>
                  </div>
                  <div>
                    <dt>{translateNow("interface.RecordDetails.file")}</dt>
                    <dd>{formatBytes(record.plaintextSize)}</dd>
                  </div>
                  {placeLabel && (
                    <div>
                      <dt>{translateNow("interface.RecordDetails.folder")}</dt>
                      <dd>{placeLabel}</dd>
                    </div>
                  )}
                </dl>
                {onMore && (
                  <button
                    className="button"
                    type="button"
                    aria-haspopup="dialog"
                    onClick={onMore}
                  >
                    {translateNow("reader.panel.more")}
                  </button>
                )}
              </aside>
            )}
            {ai && aiTool && (
              <aside
                className="native-reader-column"
                aria-labelledby="reader-ai-title"
                // On a phone's Document tab: kept, with its answer, but not shown.
                hidden={columnHidden}
              >
                {!narrow && (
                  <button
                    className="reader-tool native-reader-icon-tool native-reader-column-close"
                    type="button"
                    aria-label={translateNow("reader.closeSummary")}
                    onClick={closeAi}
                  >
                    <Icon name="x" />
                  </button>
                )}
                <ReaderAiPanel
                  key={aiTool}
                  ai={ai}
                  tool={aiTool}
                  initialTerm={aiTool === "explain" ? selected.current : ""}
                  contextFor={(term) => sentenceAround(pageText, term)}
                  onShowSource={showSource}
                  // No quoteShown: the summary never folds here. Beside the pages it has its own
                  // column, and on a phone the Document tab shows the pages in its place.
                  // Not summarizing a document too long to read at once
                  // closes the panel, back on the button that opened it.
                  onCancel={closeAi}
                  onReturnFocus={() =>
                    (narrow ? summaryTabRef : summaryButtonRef).current?.focus()
                  }
                />
              </aside>
            )}
          </div>
        )}
      </section>
    </div>
  );
}
