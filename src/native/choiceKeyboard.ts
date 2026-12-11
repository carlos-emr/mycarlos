import type { KeyboardEvent } from "react";

/** All choices are Tab stops. Arrows move focus; Enter and Space choose. */
export function choiceKeyboard(event: KeyboardEvent<HTMLFieldSetElement>) {
  if (
    !(event.target instanceof HTMLInputElement) ||
    event.target.type !== "radio"
  )
    return;
  if (event.key === "Enter") {
    event.preventDefault();
    event.target.click();
    return;
  }
  const direction =
    event.key === "ArrowRight" || event.key === "ArrowDown"
      ? 1
      : event.key === "ArrowLeft" || event.key === "ArrowUp"
        ? -1
        : 0;
  if (!direction) return;
  event.preventDefault();
  const choices = [
    ...event.currentTarget.querySelectorAll<HTMLInputElement>(
      'input[type="radio"]:not(:disabled)',
    ),
  ];
  const index = choices.indexOf(event.target);
  if (index >= 0)
    choices[(index + direction + choices.length) % choices.length]?.focus();
}
