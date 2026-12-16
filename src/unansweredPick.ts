/**
 * An import picker that never answers (#706).
 *
 * On Android the system file picker is a separate activity: the page is hidden while it is open and
 * shown again when it closes. Now and then, after Back from the picker, the page came back but the
 * pick never settled, and the library stayed on "Working…" with the vault open. So an import pick
 * is settled as "nothing picked" once the page has been shown again for `UNANSWERED_PICK_WAIT_MS`
 * after the picker hid it and still no answer came. While the page stays hidden (the patient is
 * choosing) nothing is timed, and where a picker never hides the page (a computer's dialog) nothing
 * is timed either, however long the choice takes.
 *
 * An answer that comes after that is not lost and does not settle the pick twice: files picked
 * after all go to `onLate`, which imports them; a late "nothing picked" is only traced.
 *
 * Each step is traced on the device's log through the app's Android activity (`MyCarlosPicker`),
 * in fixed words only: never a name, a path or anything picked. Where there is no such activity
 * (a computer, an iPhone, the browser checks) the trace does nothing.
 */

/** How long the page waits, once it is back in front, for an answer the picker still owes. */
export const UNANSWERED_PICK_WAIT_MS = 5_000;

/** The only words the trace ever carries. */
export type PickTrace =
  | "picked"
  | "cancelled"
  | "unanswered"
  | "late pick"
  | "late cancel"
  | "late refusal";

interface PickerTraceBridge {
  settled(outcome: PickTrace): void;
}

/** Writes one fixed word to the device's log, where the Android activity offers it. */
export function tracePick(outcome: PickTrace): void {
  try {
    const found = Reflect.get(window, "MyCarlosPicker") as
      | Partial<PickerTraceBridge>
      | undefined;
    if (typeof found?.settled === "function") found.settled(outcome);
  } catch {
    // A trace that cannot be written changes nothing.
  }
}

/**
 * The event the Android activity dispatches on `window`, a few times, after any activity it opened
 * (a picker, the camera) has given its result. It carries nothing.
 *
 * It is there because the answer itself can be held up: the native side wakes its event loop to hand
 * the answer to the page, and a wake-up that lands just as the app comes back in front is used up by
 * that, so the answer waits until something else wakes the loop. Seen on the emulator as a cancelled
 * pick the page learned of 30 seconds late, after Home, with the vault still open (#706). Any call
 * to the native side wakes the loop again, so the page answers this event with one harmless call
 * (the vault's status) while a picker is still owed an answer.
 */
export const ACTIVITY_RESULT_EVENT = "mycarlos-activity-result";

/** Calls `listener` each time the activity says a result came back; returns the unsubscribe. */
export function onActivityResultNotice(listener: () => void): () => void {
  const handler = () => listener();
  window.addEventListener(ACTIVITY_RESULT_EVENT, handler);
  return () => window.removeEventListener(ACTIVITY_RESULT_EVENT, handler);
}

/**
 * The picker's answer, or `nothing` once the page has been back in front for `waitMs` after the
 * picker hid it with no answer. A refusal before that is passed on as it came.
 */
export function settleUnansweredPick<T>(
  pick: Promise<T>,
  nothing: T,
  onLate: (answer: T) => void,
  waitMs = UNANSWERED_PICK_WAIT_MS,
): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    let settled = false;
    let gaveUp = false;
    let hidden = document.visibilityState === "hidden";
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stopTimer = () => {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
    };
    const finish = () => {
      settled = true;
      stopTimer();
      document.removeEventListener("visibilitychange", onVisibility);
    };
    const giveUp = () => {
      if (settled) return;
      gaveUp = true;
      finish();
      tracePick("unanswered");
      resolve(nothing);
    };
    function onVisibility() {
      if (settled) return;
      if (document.visibilityState === "hidden") {
        // The picker (or another app) is in front: the patient may still be choosing.
        hidden = true;
        stopTimer();
      } else if (hidden && timer === undefined) {
        timer = setTimeout(giveUp, waitMs);
      }
    }
    document.addEventListener("visibilitychange", onVisibility);
    pick.then(
      (answer) => {
        const real = answer !== nothing && answer != null;
        if (gaveUp) {
          tracePick(real ? "late pick" : "late cancel");
          if (real) onLate(answer);
          return;
        }
        finish();
        tracePick(real ? "picked" : "cancelled");
        resolve(answer);
      },
      (error: unknown) => {
        if (gaveUp) {
          tracePick("late refusal");
          return;
        }
        finish();
        reject(error);
      },
    );
  });
}
