import { invoke } from "@tauri-apps/api/core";
import { useEffect, useId, useRef, useState } from "react";
import { useI18n } from "../i18n";
import { MoreAbout } from "./MoreAbout";

/**
 * What native says of the Time Machine choice: only a Mac has one (`supported`). `leftOut`: the
 * patient chose to include the vault, but the folder is still excluded (native read the flag back),
 * so Time Machine does not have it yet.
 */
export type TimeMachineStatus = {
  supported: boolean;
  included: boolean;
  leftOut: boolean;
};

/** Whether a Mac's vault is kept out of Time Machine, by choice or because including it failed. */
export function outOfTimeMachine(status: TimeMachineStatus | null): boolean {
  return Boolean(status?.supported && (!status.included || status.leftOut));
}

/**
 * The choice as native has it, or null until known, while `enabled` (and in a browser, where
 * there is none). The library reads it to word the backup reminder for a Mac whose vault is kept
 * out of Time Machine, so it asks only while a reminder is due.
 */
export function useTimeMachineStatus(
  enabled: boolean,
): TimeMachineStatus | null {
  const [status, setStatus] = useState<TimeMachineStatus | null>(null);
  useEffect(() => {
    if (!enabled || !("__TAURI_INTERNALS__" in window)) return;
    let live = true;
    const refresh = () => {
      void invoke<TimeMachineStatus>("backup_time_machine_status").then(
        (value) => {
          if (live) setStatus(value);
        },
        () => {
          if (live) setStatus(null);
        },
      );
    };
    refresh();
    // Changed in Preferences while the library is in view behind it: read again on focus.
    window.addEventListener("focus", refresh);
    return () => {
      live = false;
      window.removeEventListener("focus", refresh);
    };
  }, [enabled]);
  return enabled ? status : null;
}

/**
 * Settings > Preferences on a Mac (#696, Ben's decision): include the vault in Time Machine. Off
 * unless the patient turns it on, so the vault is kept out of Time Machine as it is kept out of
 * iCloud on an iPhone; the backup reminder says so more firmly while it is off. Native owns the
 * choice and the folder's exclusion; this only asks, and shows what native says. Not shown off a
 * Mac.
 */
export function TimeMachineSetting() {
  const { t } = useI18n();
  const id = useId();
  const [status, setStatus] = useState<TimeMachineStatus | null>(null);
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState<
    "timeMachine.error" | "timeMachine.excludeFailed" | null
  >(null);
  const request = useRef(0);
  const mounted = useRef(false);
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    mounted.current = true;
    const issued = ++request.current;
    void invoke<TimeMachineStatus>("backup_time_machine_status").then(
      (value) => {
        if (mounted.current && issued === request.current) setStatus(value);
      },
      () => {
        if (mounted.current && issued === request.current) setStatus(null);
      },
    );
    return () => {
      mounted.current = false;
      request.current++;
    };
  }, []);
  const save = (enabled: boolean) => {
    const issued = ++request.current;
    setSaving(true);
    setFailed(null);
    void invoke<TimeMachineStatus>("backup_set_time_machine", { enabled })
      .then(
        (value) => {
          if (mounted.current && issued === request.current) setStatus(value);
        },
        (error: unknown) => {
          if (!mounted.current || issued !== request.current) return;
          // Turning it off is kept even when the exclusion could not be set: the box shows off,
          // and says the vault stays closed until it can be. Anything else changed nothing.
          const excludeFailed =
            typeof error === "object" &&
            error !== null &&
            (error as { code?: unknown }).code === "backup_exclusion_failed";
          if (excludeFailed) {
            setStatus((now) => now && { ...now, included: false });
            setFailed("timeMachine.excludeFailed");
          } else {
            setFailed("timeMachine.error");
          }
        },
      )
      .finally(() => {
        if (mounted.current) setSaving(false);
      });
  };
  if (!status?.supported) return null;
  return (
    <section className="setting-row">
      <div>
        <h2>{t("timeMachine.title")}</h2>
        <p id={`${id}-summary`}>{t("timeMachine.summary")}</p>
        <MoreAbout label={t("preferences.moreTimeMachine")}>
          <p id={`${id}-help`}>{t("timeMachine.help")}</p>
        </MoreAbout>
      </div>
      <div className="appearance-choice preferences-checks">
        <label className="appearance-option">
          <input
            type="checkbox"
            checked={status.included}
            disabled={saving}
            aria-describedby={`${id}-summary ${id}-help`}
            onChange={(event) => save(event.currentTarget.checked)}
          />
          <span>{t("timeMachine.include")}</span>
        </label>
        {failed && <p role="alert">{t(failed)}</p>}
        {/* On, but the folder is still excluded: the switch alone would say Time Machine has it. */}
        {!failed && status.included && status.leftOut && (
          <p role="alert">{t("timeMachine.leftOut")}</p>
        )}
      </div>
    </section>
  );
}
