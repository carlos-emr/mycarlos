/**
 * Whether the Home button was pressed while a picker this app opened was in the foreground (Android).
 *
 * A system picker hides the page on every ordinary pick, so hiding alone cannot tell "the patient left"
 * from "the patient is choosing a file". Android tells the app one thing that does: the system's
 * "close system dialogs" broadcast carries the reason `homekey` when Home is pressed. The app's Android
 * activity listens for it and keeps one flag, which this page reads when a picker settles. The flag is
 * set only between `armHomeKey` (a picker opened) and `takeHomeKey` (the picker settled), so a Home press
 * at any other time, or a signal that comes late, changes nothing here.
 *
 * Where the bridge object is not there (a computer, an iPhone, the browser checks) both calls do
 * nothing and `takeHomeKey` says `false`: those keep the hidden-page rule alone.
 */
interface HomeKeyBridge {
  /** A picker opened: forget any earlier press and listen for the next one. */
  arm(): void;
  /** The picker settled: whether Home was pressed since `arm`; stops listening. */
  take(): boolean;
}

function bridge(): HomeKeyBridge | undefined {
  const found = Reflect.get(window, "MyCarlosHomeKey") as
    | Partial<HomeKeyBridge>
    | undefined;
  return typeof found?.arm === "function" && typeof found.take === "function"
    ? (found as HomeKeyBridge)
    : undefined;
}

/** A picker (or the camera's permission question) is opening. */
export function armHomeKey(): void {
  try {
    bridge()?.arm();
  } catch {
    // A refused call is the same as no bridge: the hidden-page rule still applies.
  }
}

/** The picker settled; `true` if Home was pressed while it was open. */
export function takeHomeKey(): boolean {
  try {
    return bridge()?.take() === true;
  } catch {
    return false;
  }
}

/**
 * The event the Android activity dispatches on `window` for every Home press it is told of, armed or
 * not. It carries nothing but the fact of the press: no detail, no time, no names.
 *
 * Android can deliver the press late, after the app is back in front and the picker has already
 * settled (seen on the emulator: about 400 ms after the press, after the app restarted). `takeHomeKey`
 * at settlement then says `false`, so this event is the other path: whichever arrives first, the
 * press is seen. A paused page may get this event only when it resumes, which is why the poll at
 * settlement stays too.
 */
export const HOME_KEY_EVENT = "mycarlos-home-key";

/** Calls `listener` for each Home press the activity pushes; returns the unsubscribe. */
export function onHomeKeyNotice(listener: () => void): () => void {
  // Whatever the event carries is ignored: only that it happened counts.
  const handler = () => listener();
  window.addEventListener(HOME_KEY_EVENT, handler);
  return () => window.removeEventListener(HOME_KEY_EVENT, handler);
}
