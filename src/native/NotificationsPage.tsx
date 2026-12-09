import { useEffect, useRef, type ReactNode, type RefObject } from "react";
import { useI18n } from "../i18n";

/** One clinic document on the page: its name as the patient sees it and the day it was filed. */
export interface NotificationDocument {
  id: string;
  name: string;
  filedAtMs: number;
}

/** How many seen clinic documents the Cleared list shows, newest first. */
export const CLEARED_LIMIT = 50;

/**
 * The Notifications page: the things that wait for the patient, in one place instead of above
 * the list of documents.
 *
 * - **Needs you** holds the reminders (person details, backup, recovery key) the library head
 *   used to carry. **New from your clinic** lists each new clinic document with Open and Clear,
 *   and "Clear all" (the New marker's "Mark all as seen"). A group with nothing in it is not
 *   drawn, so a page with nothing waiting says so in one line.
 * - **Cleared** (closed) lists what no longer waits: clinic documents already seen, newest first
 *   and at most {@link CLEARED_LIMIT}, each still openable, and the reminders put off with "Not
 *   now", with when they come back. Nothing new is stored for it: a seen clinic document is
 *   cleared, and the reminders keep the state they had.
 * - The library passes the pieces in, already wired to its own actions, so the reminders behave
 *   exactly as they did at the top of the records; only where they live has changed.
 * - It is a page, not a dialog: the heading takes the focus when it opens (so a screen reader
 *   starts at "Notifications"), and "Back to your documents" leaves it.
 */
export function NotificationsPage({
  needsYou,
  newDocuments,
  cleared,
  putOff = [],
  notice = "",
  headingRef,
  focusOnOpen = true,
  onBack,
}: {
  /** The reminders that need the patient, each already a labelled note; empty when none. */
  needsYou: ReactNode[];
  /** The clinic documents new on this device, with what Open, Clear and Clear all do. */
  newDocuments: {
    documents: NotificationDocument[];
    onOpen: (id: string) => void;
    onClear: (id: string) => void;
    onClearAll: () => void;
    /** Shows the list with only the new documents, wherever they are filed (the New marker's
     * "Show them"), with its "Show all documents" way back. */
    onShowInList?: () => void;
    busy?: boolean;
  };
  /** Clinic documents already seen (any order: the page sorts and caps them), and how to open one. */
  cleared: { documents: NotificationDocument[]; onOpen: (id: string) => void };
  /** Reminders put off with "Not now", each one line saying when it comes back. */
  putOff?: string[];
  /** What the last action said ("Backup reminder postponed"); read out politely. */
  notice?: string;
  /** The heading's ref, for a caller that puts the focus back after an action. */
  headingRef?: RefObject<HTMLHeadingElement | null>;
  /** Whether the heading takes the focus when the page opens. */
  focusOnOpen?: boolean;
  /** Back to the documents. */
  onBack: () => void;
}) {
  const { t } = useI18n();
  const ownHeading = useRef<HTMLHeadingElement | null>(null);
  const heading = headingRef ?? ownHeading;
  useEffect(() => {
    if (focusOnOpen) heading.current?.focus();
    // Once, when the page opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focusOnOpen]);
  const fresh = newDocuments.documents;
  const empty = needsYou.length === 0 && fresh.length === 0;
  const seen = [...cleared.documents]
    .sort((a, b) => b.filedAtMs - a.filedAtMs)
    .slice(0, CLEARED_LIMIT);
  const filed = (ms: number) =>
    t("notificationsPage.filed", { date: new Date(ms).toLocaleDateString() });
  // The visible word comes first in each button's name, then the document (WCAG 2.5.3).
  const named = (action: string, name: string) =>
    t("interface.clinicNew.named", { action, detail: name });
  return (
    <main className="library-main purpose-screen native-notifications">
      <button className="button breadcrumb" type="button" onClick={onBack}>
        <span aria-hidden="true">‹</span> {t("notificationsPage.back")}
      </button>
      <div className="main-head">
        <div>
          <h1 ref={heading} tabIndex={-1}>
            {t("notificationsPage.title")}
          </h1>
        </div>
      </div>
      <p className="status-line" role="status" aria-live="polite">
        {notice}
      </p>
      {empty && <p className="purpose-note">{t("notificationsPage.empty")}</p>}
      {needsYou.length > 0 && (
        <section
          className="native-notifications-group"
          aria-labelledby="notifications-needs-you"
        >
          <h2 id="notifications-needs-you">
            {t("notificationsPage.needsYou")}
          </h2>
          {needsYou.map((node, index) => (
            <div key={index}>{node}</div>
          ))}
        </section>
      )}
      {fresh.length > 0 && (
        <section
          className="native-notifications-group"
          aria-labelledby="notifications-new"
        >
          <h2 id="notifications-new">{t("notificationsPage.newFromClinic")}</h2>
          <ul className="native-notifications-list">
            {fresh.map((document) => (
              <li key={document.id}>
                <span className="native-notifications-name">
                  <strong>{document.name}</strong>
                  <span>{filed(document.filedAtMs)}</span>
                </span>
                <button
                  className="button"
                  type="button"
                  aria-label={named(t("notificationsPage.open"), document.name)}
                  onClick={() => newDocuments.onOpen(document.id)}
                >
                  {t("notificationsPage.open")}
                </button>
                <button
                  className="button"
                  type="button"
                  disabled={newDocuments.busy}
                  aria-label={named(
                    t("notificationsPage.clear"),
                    document.name,
                  )}
                  onClick={() => newDocuments.onClear(document.id)}
                >
                  {t("notificationsPage.clear")}
                </button>
              </li>
            ))}
          </ul>
          <div className="native-notifications-actions">
            {newDocuments.onShowInList && (
              <button
                className="button"
                type="button"
                aria-label={named(
                  t("interface.clinicNew.showThem"),
                  t("notificationsPage.newFromClinic"),
                )}
                onClick={newDocuments.onShowInList}
              >
                {t("interface.clinicNew.showThem")}
              </button>
            )}
            {fresh.length > 1 && (
              <button
                className="button"
                type="button"
                disabled={newDocuments.busy}
                onClick={newDocuments.onClearAll}
              >
                {t("notificationsPage.clearAll")}
              </button>
            )}
          </div>
        </section>
      )}
      {(seen.length > 0 || putOff.length > 0) && (
        <details className="native-notifications-cleared">
          <summary>{t("notificationsPage.cleared")}</summary>
          {putOff.length > 0 && (
            <ul className="native-notifications-list">
              {putOff.map((line) => (
                <li key={line}>{line}</li>
              ))}
            </ul>
          )}
          {seen.length > 0 && (
            <ul className="native-notifications-list">
              {seen.map((document) => (
                <li key={document.id}>
                  <span className="native-notifications-name">
                    <strong>{document.name}</strong>
                    <span>{filed(document.filedAtMs)}</span>
                  </span>
                  <button
                    className="button"
                    type="button"
                    aria-label={named(
                      t("notificationsPage.open"),
                      document.name,
                    )}
                    onClick={() => cleared.onOpen(document.id)}
                  >
                    {t("notificationsPage.open")}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </details>
      )}
    </main>
  );
}
