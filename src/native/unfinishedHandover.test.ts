import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  rememberUnfinishedHandover,
  takeUnfinishedHandover,
} from "./unfinishedHandover";

// The note that a handover's key was shown and not used (#360). A small fake of the webview's
// storage stands in for the real one, in a browser and in plain node alike.
type FakeStorage = {
  getItem: (key: string) => string | null;
  setItem: (key: string, value: string) => void;
  removeItem: (key: string) => void;
};

let store: Map<string, string>;
let fake: FakeStorage;
let saved: PropertyDescriptor | undefined;
let hadWindow: boolean;

const install = (storage: FakeStorage) => {
  Object.defineProperty(globalThis.window, "localStorage", {
    value: storage,
    configurable: true,
  });
};

beforeEach(() => {
  hadWindow = "window" in globalThis;
  if (!hadWindow) (globalThis as { window?: object }).window = {};
  saved = Object.getOwnPropertyDescriptor(globalThis.window, "localStorage");
  store = new Map();
  fake = {
    getItem: (key) => store.get(key) ?? null,
    setItem: (key, value) => void store.set(key, String(value)),
    removeItem: (key) => void store.delete(key),
  };
  install(fake);
});

afterEach(() => {
  if (saved) Object.defineProperty(globalThis.window, "localStorage", saved);
  else delete (globalThis.window as { localStorage?: unknown }).localStorage;
  if (!hadWindow) delete (globalThis as { window?: object }).window;
});

describe("the unfinished handover note", () => {
  it("is found once, then forgotten", () => {
    expect(takeUnfinishedHandover()).toBe(false);
    rememberUnfinishedHandover(true);
    expect(takeUnfinishedHandover()).toBe(true);
    expect(takeUnfinishedHandover()).toBe(false);
  });

  it("is cleared when the handover is finished", () => {
    rememberUnfinishedHandover(true);
    rememberUnfinishedHandover(false);
    expect(takeUnfinishedHandover()).toBe(false);
  });

  it("holds no key and no name: the stored value is a plain flag", () => {
    rememberUnfinishedHandover(true);
    expect([...store.values()]).toEqual(["1"]);
  });

  it("is kept per vault: one vault's note is never told at another's unlock", () => {
    rememberUnfinishedHandover(true, "slot-a");
    expect(takeUnfinishedHandover("slot-b")).toBe(false);
    expect(takeUnfinishedHandover()).toBe(false);
    expect(takeUnfinishedHandover("slot-a")).toBe(true);
    expect(takeUnfinishedHandover("slot-a")).toBe(false);
  });

  it("the single-vault note and a vault's note do not touch each other", () => {
    rememberUnfinishedHandover(true);
    rememberUnfinishedHandover(true, "slot-a");
    rememberUnfinishedHandover(false, "slot-a");
    expect(takeUnfinishedHandover("slot-a")).toBe(false);
    expect(takeUnfinishedHandover()).toBe(true);
  });

  it("only a stored 1 counts", () => {
    store.set("mycarlos.unfinishedHandover.v1", "yes");
    expect(takeUnfinishedHandover()).toBe(false);
    expect(store.size).toBe(0);
  });

  it("does not fail when the webview has no storage to write or read", () => {
    install({
      getItem: () => {
        throw new Error("no storage");
      },
      setItem: () => {
        throw new Error("no storage");
      },
      removeItem: () => {
        throw new Error("no storage");
      },
    });
    expect(() => rememberUnfinishedHandover(true)).not.toThrow();
    expect(() => rememberUnfinishedHandover(false)).not.toThrow();
    expect(takeUnfinishedHandover()).toBe(false);
  });
});
