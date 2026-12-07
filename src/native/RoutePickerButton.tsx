import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { t as translateNow } from "../i18n";

/** What native says about the iPhone's sound-route sheet (Apple's chooser for the iPhone, its
 * speaker, AirPods, other Bluetooth and AirPlay). Only `ready` shows the button. */
export type RoutePickerState = "ready" | "unavailable" | "notAnIphone";

/** The Record dialog's "choose where the sound plays" button, on an iPhone only. WebKit has no way
 * for a page to choose an output (no `setSinkId`), so the sheet is the system's: the choice it
 * makes is the route of the whole app's sound, the microphone test's playback included.
 *
 * It is never a dead button: it renders nothing until native has said `ready`, and nothing again
 * as soon as native says anything else, or fails, when it is pressed. Desktop and Android answer
 * `notAnIphone`, so nothing is shown there. */
export function RoutePickerButton({ disabled }: { disabled: boolean }) {
  const [ready, setReady] = useState(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    invoke<RoutePickerState>("iphone_route_picker_probe").then(
      (state) => {
        if (mounted.current) setReady(state === "ready");
      },
      // No such command (an older shell), or the call failed: no button.
      () => {},
    );
    return () => {
      mounted.current = false;
    };
  }, []);
  if (!ready) return null;
  return (
    <button
      className="button"
      type="button"
      disabled={disabled}
      onClick={() => {
        invoke<RoutePickerState>("iphone_route_picker_show").then(
          (state) => {
            if (mounted.current && state !== "ready") setReady(false);
          },
          () => {
            if (mounted.current) setReady(false);
          },
        );
      }}
    >
      {translateNow("interface.RecordDialog.chooseSoundRoute")}
    </button>
  );
}
