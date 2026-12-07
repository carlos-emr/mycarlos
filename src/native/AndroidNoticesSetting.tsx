import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useI18n } from "../i18n";

/** What the Android notices setting is, as native says it. `supported` is true on an Android phone
 * whose build has the periodic check connected (#643, piece 4), so everywhere else this renders
 * nothing. `state` says why the notices are not coming when the patient has asked for them, or why
 * the switch turned itself off. */
export type AndroidNoticesStatus = {
  supported: boolean;
  /** The patient's choice, kept on this phone. Off until they turn it on. */
  enabled: boolean;
  state:
    | "ok"
    /** The patient said no when the phone asked: the switch is off again. */
    | "refused"
    /** Notices were allowed once and are off for myCarlos in the phone's Settings now. */
    | "systemOff"
    /** The phone cannot run the background check for this install: the switch stays off. */
    | "unavailable";
  /** A test build: the "Check now" button is shown (a release build never says true). */
  checkNow: boolean;
};

const STATE_LINES = {
  refused: "androidNotices.refused",
  systemOff: "androidNotices.systemOff",
  unavailable: "androidNotices.unavailable",
} as const;

/**
 * Notices when myCarlos is closed, on an Android phone, from a check the phone runs about every
 * hour (#643). A small component of its own, like `IphonePushSetting`: it asks native for its
 * status, shows nothing unless this is such a phone, and turns the choice on or off with one
 * command. The system's notification permission (Android 13 and later) is asked by native when the
 * switch is turned on, never at install; when it is refused the switch turns itself off and says
 * why. Off by default. The honest timing sentence is always in view, not folded away.
 */
export function AndroidNoticesSetting() {
  const { t } = useI18n();
  const id = useId();
  const [status, setStatus] = useState<AndroidNoticesStatus | null>(null);
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState(false);
  const [check, setCheck] = useState<"idle" | "running" | "asked" | "failed">(
    "idle",
  );
  const mounted = useRef(false);
  const request = useRef(0);
  // True while a change is waiting for the system: its permission question takes the app out of
  // the foreground and back, which fires `focus`, and a refresh then must not make the change's
  // own answer look stale.
  const changing = useRef(false);
  const refreshOwed = useRef(false);

  const refresh = useCallback(() => {
    if (changing.current) {
      refreshOwed.current = true;
      return;
    }
    const issued = ++request.current;
    void invoke<AndroidNoticesStatus>("android_notices_status").then(
      (value) => {
        if (mounted.current && issued === request.current) setStatus(value);
      },
      // No such command (not an Android build): nothing to show.
      () => {
        if (mounted.current && issued === request.current) setStatus(null);
      },
    );
  }, []);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    mounted.current = true;
    refresh();
    // The patient may have changed the phone's Settings and come back.
    window.addEventListener("focus", refresh);
    return () => {
      mounted.current = false;
      request.current++;
      window.removeEventListener("focus", refresh);
    };
  }, [refresh]);

  if (!status?.supported) return null;

  const change = (enabled: boolean) => {
    const issued = ++request.current;
    changing.current = true;
    setSaving(true);
    setFailed(false);
    void invoke<AndroidNoticesStatus>("android_notices_set", { enabled })
      .then(
        (value) => {
          if (mounted.current && issued === request.current) setStatus(value);
        },
        () => {
          if (mounted.current && issued === request.current) setFailed(true);
        },
      )
      .finally(() => {
        changing.current = false;
        if (!mounted.current) return;
        setSaving(false);
        // A focus came while the system was asked: read the status once now that it is settled.
        if (refreshOwed.current) {
          refreshOwed.current = false;
          refresh();
        }
      });
  };

  // Test builds only: runs the one check now, the same call the hourly job makes. Nothing is shown
  // by this screen about the answer; the notice itself is the answer.
  const checkNow = () => {
    setCheck("running");
    void invoke("android_notices_check_now").then(
      () => {
        if (mounted.current) setCheck("asked");
      },
      () => {
        if (mounted.current) setCheck("failed");
      },
    );
  };

  // The state line applies to a switch that is on but not working, to the refusal that has just
  // turned it off, and to a phone that cannot run the check (the switch stays off then, and says
  // why). A system-level "off" only matters while the switch is on.
  const line =
    status.state !== "ok" &&
    (status.enabled ||
      status.state === "refused" ||
      status.state === "unavailable")
      ? STATE_LINES[status.state]
      : null;
  const describedBy = [`${id}-help`, `${id}-timing`, line ? `${id}-state` : ""]
    .filter(Boolean)
    .join(" ");
  return (
    <section className="setting-row" aria-labelledby={`${id}-title`}>
      <div>
        <h2 id={`${id}-title`}>{t("androidNotices.title")}</h2>
        <p id={`${id}-help`}>{t("androidNotices.help")}</p>
        <p id={`${id}-timing`}>{t("androidNotices.timing")}</p>
      </div>
      <div className="appearance-choice preferences-checks">
        <label className="appearance-option">
          <input
            type="checkbox"
            checked={status.enabled}
            disabled={saving}
            aria-describedby={describedBy}
            onChange={(event) => change(event.currentTarget.checked)}
          />
          <span>{t("androidNotices.allow")}</span>
        </label>
        {/* Always on the page, so what happened is read out when it comes. */}
        <p id={`${id}-state`} role="status">
          {line ? t(line) : ""}
        </p>
        {failed && <p role="alert">{t("androidNotices.error")}</p>}
        {status.checkNow && (
          <>
            <button
              className="button"
              type="button"
              disabled={check === "running" || saving}
              onClick={checkNow}
            >
              {t("androidNotices.checkNow")}
            </button>
            <p role="status">
              {check === "asked"
                ? t("androidNotices.checkAsked")
                : check === "failed"
                  ? t("androidNotices.checkFailed")
                  : ""}
            </p>
          </>
        )}
      </div>
    </section>
  );
}
