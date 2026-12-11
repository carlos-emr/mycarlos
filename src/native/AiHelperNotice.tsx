import { useI18n } from "../i18n";
import { useRef } from "react";
import { useModalFocus } from "../useModalFocus";

export const AI_NOTICE_STORAGE_KEY = "mycarlos.skipLocalAiNotice.v1";

/** The notice about the AI helper (#72, AI_HELPER_NOTICE.md): shown before
 * the first export and before the first Summary or Explain with a model in a
 * session, and at any time from the AI helper settings or the reader's
 * Summary section (#355). The full disclosure follows the short introduction
 * in the app's language. Remembering that it was read, per vault, is a
 * later format step; for now it is shown once per unlocked session. */
export function AiHelperNotice({
  action,
  onThisDevice = false,
  answersKept = false,
  cloudSendAvailable = false,
  automaticNotice,
  onClose,
}: {
  /** "continue" before a first use; "close" when opened from the AI helper
   * settings or the reader's Summary section. */
  action: "continue" | "close";
  /** The model can run on this computer: the notice says what the AI here
   * does (part D) as well as how text is saved for another service. */
  onThisDevice?: boolean;
  /** Answers are kept in the vault with the document. Until they are, the
   * notice does not promise it. */
  answersKept?: boolean;
  /** This build offers a separate, optional cloud send from the preview. */
  cloudSendAvailable?: boolean;
  automaticNotice?: { skip: boolean; onChange: (skip: boolean) => void };
  onClose: () => void;
}) {
  const { t } = useI18n();
  const dialogRef = useRef<HTMLElement | null>(null);
  const buttonRef = useRef<HTMLButtonElement | null>(null);
  useModalFocus(true, dialogRef, onClose, buttonRef);
  return (
    <div className="dialog-backdrop" role="presentation">
      <section
        ref={dialogRef}
        className="record-dialog native-ai-notice"
        role="dialog"
        aria-modal="true"
        aria-labelledby="ai-notice-title"
      >
        <header className="dialog-head">
          <h2 id="ai-notice-title">{t("aiHelper.notice.title")}</h2>
        </header>
        <div
          aria-labelledby="ai-notice-title"
          className="native-ai-notice-body"
          role="region"
          tabIndex={0}
        >
          <p>
            <strong>{t("aiHelper.notice.testBuild")}</strong>
          </p>
          {onThisDevice && <p>{t("aiHelper.notice.deviceSummary")}</p>}
          <p>{t("aiHelper.notice.exportSummary")}</p>
          {cloudSendAvailable && <p>{t("aiHelper.notice.cloudSummary")}</p>}
          <p>{t("aiHelper.notice.adviceSummary")}</p>
          {automaticNotice && (
            <div className="native-ai-notice-preference">
              <label>
                <input
                  aria-describedby="ai-notice-preference-help"
                  type="checkbox"
                  checked={automaticNotice.skip}
                  onChange={(event) =>
                    automaticNotice.onChange(event.currentTarget.checked)
                  }
                />
                {t("aiHelper.resultLabelHide")}
              </label>
              <p id="ai-notice-preference-help">
                {t("aiHelper.notice.preferenceHelp")}
              </p>
            </div>
          )}
          <details className="native-ai-notice-details">
            <summary>{t("aiHelper.notice.details")}</summary>
            <div className="native-ai-notice-disclosure">
              <p>
                {t(
                  onThisDevice
                    ? "aiHelper.notice.intro"
                    : "aiHelper.notice.introShare",
                )}
              </p>
              {onThisDevice && (
                <>
                  <h3>{t("aiHelper.notice.modelHeading")}</h3>
                  <p>{t("aiHelper.notice.modelBody")}</p>
                  {answersKept && <p>{t("aiHelper.notice.resultsBody")}</p>}
                </>
              )}
              <h3>{t("aiHelper.notice.shareHeading")}</h3>
              <p>{t("aiHelper.notice.shareBody")}</p>
              <p>{t("aiHelper.notice.previewBody")}</p>
              <p>{t("aiHelper.notice.limitsBody")}</p>
              <p>{t("aiHelper.notice.fileBody")}</p>
              <p>{t("aiHelper.notice.serviceBody")}</p>
              <p>{t("aiHelper.notice.adviceBody")}</p>
            </div>
          </details>
        </div>
        <footer className="dialog-actions">
          <button
            ref={buttonRef}
            className="button primary"
            type="button"
            onClick={onClose}
          >
            {t(
              action === "continue"
                ? "interface.AiHelperNotice.continue"
                : "interface.AnonymizePreview.close",
            )}
          </button>
        </footer>
      </section>
    </div>
  );
}
