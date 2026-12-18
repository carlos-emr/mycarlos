import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Icon, type IconName } from "./Icon";

// Every name the type allows: a `Record` over the union, so a name added to `IconName` without a
// line here does not type-check.
const NAMES: Record<IconName, true> = {
  activity: true,
  bell: true,
  camera: true,
  clock: true,
  "fast-forward": true,
  flask: true,
  folder: true,
  "folder-plus": true,
  fullscreen: true,
  globe: true,
  grid: true,
  heart: true,
  hidden: true,
  image: true,
  info: true,
  letter: true,
  list: true,
  "lock-open": true,
  more: true,
  pause: true,
  pill: true,
  play: true,
  plus: true,
  reset: true,
  rewind: true,
  search: true,
  settings: true,
  shield: true,
  "skip-end": true,
  "skip-start": true,
  sparkle: true,
  sort: true,
  star: true,
  "text-size": true,
  trash: true,
  video: true,
  volume: true,
  "volume-down": true,
  "volume-off": true,
  "volume-up": true,
};

const drawing = (name: IconName) => {
  const svg = render(<Icon name={name} />).container.querySelector("svg");
  return { svg, shapes: svg?.innerHTML ?? "" };
};

describe("Icon", () => {
  it("draws every icon as a decorative svg that screen readers skip", () => {
    for (const name of Object.keys(NAMES) as IconName[]) {
      const { svg } = drawing(name);
      expect(svg, name).not.toBeNull();
      expect(svg).toHaveAttribute("aria-hidden", "true");
      expect(svg).toHaveClass("icon");
      expect(svg).toHaveAttribute("viewBox", "0 0 24 24");
      // The name is said by the control the icon sits in, never by the icon.
      expect(svg?.querySelector("title")).toBeNull();
    }
  });

  it("draws a shape for every name, and no two names draw the same shape", () => {
    const seen = new Map<string, IconName>();
    for (const name of Object.keys(NAMES) as IconName[]) {
      const { svg, shapes } = drawing(name);
      // A name the switch forgets is an empty, invisible svg.
      expect(svg?.childElementCount, `${name} draws nothing`).toBeGreaterThan(
        0,
      );
      // A name pasted onto another's case shows the wrong picture on its button.
      expect(seen.get(shapes), `${name} draws as ${seen.get(shapes)}`).toBe(
        undefined,
      );
      seen.set(shapes, name);
    }
    expect(seen.size).toBe(Object.keys(NAMES).length);
  });
});
