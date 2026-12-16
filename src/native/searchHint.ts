import { useLayoutEffect, useState } from "react";

// #732: the library's search box shows its hint ("Search everything in <person>") as the box's
// placeholder. Where the box is too narrow for it (a phone with large text, App zoom, a long
// name) the placeholder is cut off with no way to read the rest, so the hint goes above the
// typing line instead, where it wraps. This decides which, by measuring: a width breakpoint
// cannot, as the room left depends on the buttons beside the box and on the name.

let measuringContext: CanvasRenderingContext2D | null | undefined;

/**
 * Whether `hint`, as the search box's placeholder, would be cut off. The room is the box's
 * typing line as it is when the hint is a placeholder (the box less its padding, the icon and
 * the gap), so the answer is the same whichever way the hint is shown now: showing it above
 * cannot change the answer and make the box switch back.
 */
export function searchHintIsCut(label: HTMLElement, hint: string): boolean {
  const input = label.querySelector("input");
  if (!input || !hint) return false;
  measuringContext ??= document.createElement("canvas").getContext("2d");
  if (!measuringContext) return false;
  const box = getComputedStyle(label);
  const field = getComputedStyle(input);
  measuringContext.font = field.font;
  const icon = label.querySelector("svg");
  const room =
    label.clientWidth -
    parseFloat(box.paddingLeft) -
    parseFloat(box.paddingRight) -
    (icon ? icon.getBoundingClientRect().width : 0) -
    (parseFloat(box.columnGap) || 0) -
    parseFloat(field.paddingLeft) -
    parseFloat(field.paddingRight);
  return measuringContext.measureText(hint).width > room;
}

/**
 * Whether the search box `label` is too narrow for `hint` as its placeholder, measured again
 * whenever the box's size, the text size or the hint changes, and once the page's fonts have loaded. False where
 * the page cannot be measured (no ResizeObserver, as in a test's DOM).
 *
 * `label` is the element itself, kept in state by a callback ref, not a ref object: the search row
 * is left out while Security or Preferences is open, and the box it brings back is a new element,
 * which a ref object's unchanged identity would never re-measure (App zoom is changed there).
 */
export function useSearchHintCut(
  label: HTMLElement | null,
  hint: string,
): boolean {
  const [cut, setCut] = useState(false);
  useLayoutEffect(() => {
    if (!label || typeof ResizeObserver === "undefined") return;
    let live = true;
    const measure = () => {
      if (live) setCut(searchHintIsCut(label, hint));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(label);
    // A text-size change (the system font scale on Android, or the reader's text size) can leave
    // the box's size as it was, as its minimum height already fits the larger text. A hidden copy
    // of the hint on one line changes size with the text, so that change is measured too.
    const probe = document.createElement("span");
    probe.setAttribute("aria-hidden", "true");
    probe.textContent = hint;
    probe.style.cssText =
      "position:fixed;top:0;left:0;visibility:hidden;pointer-events:none;white-space:pre";
    document.body.append(probe);
    observer.observe(probe);
    void document.fonts?.ready.then(measure);
    return () => {
      live = false;
      observer.disconnect();
      probe.remove();
    };
  }, [label, hint]);
  return cut;
}
