import { useLayoutEffect, useState, type RefObject } from "react";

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
 * Whether the search box in `labelRef` is too narrow for `hint` as its placeholder, measured
 * again whenever the box's size or the hint changes, and once the page's fonts have loaded.
 * False where the page cannot be measured (no ResizeObserver, as in a test's DOM).
 */
export function useSearchHintCut(
  labelRef: RefObject<HTMLElement | null>,
  hint: string,
): boolean {
  const [cut, setCut] = useState(false);
  useLayoutEffect(() => {
    const label = labelRef.current;
    if (!label || typeof ResizeObserver === "undefined") return;
    let live = true;
    const measure = () => {
      if (live) setCut(searchHintIsCut(label, hint));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(label);
    void document.fonts?.ready.then(measure);
    return () => {
      live = false;
      observer.disconnect();
    };
  }, [labelRef, hint]);
  return cut;
}
