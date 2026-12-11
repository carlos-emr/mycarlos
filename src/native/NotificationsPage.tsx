import {
  isValidElement,
  useEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { Icon, type IconName } from "../Icon";
import { useI18n } from "../i18n";
import { notificationPage } from "./notificationPages";

/** One clinic document on the page: its name as the patient sees it and the day it was filed. */
export interface NotificationDocument {
  id: string;
  name: string;
  filedAtMs: number;
}

/**
 * The Notifications page: the things that wait for the patient, in one place instead of above
 * the list of documents.
 *
 * - **Needs you** holds the reminders (person details, backup, recovery key) the library head
 *   used to carry. **New from your clinic** lists each new clinic document with Open and Clear,
 *   and "Clear all" (the New marker's "Mark all as seen"). A group with nothing in it is not
 *   drawn, so a page with nothing waiting says so in one line.
 * - **Cleared** (closed) lists what no longer waits: clinic documents already seen, newest first,
 *   each still openable, and the reminders put off with "Not now", with when they come back.
 *   Nothing new is stored for it: a seen clinic document is cleared, and the reminders keep the
 *   state they had.
 * - The two lists of documents are paged ({@link notificationPage}): one page of rows is drawn,
 *   with Previous and Next under it. The counts beside the headings stay the totals. A page change
 *   moves the focus to the list's heading; a cleared last entry shows the page before; Cleared
 *   starts again at its first page each time it is opened, and the page at the first page each
 *   time it opens. The reminders (at most three of each kind) are not paged.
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
  newMarkerUnavailable = false,
  onRetryNewMarker,
  retryingNewMarker = false,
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
  /** The marker cannot safely distinguish new from already-seen clinic documents. */
  newMarkerUnavailable?: boolean;
  /** Asks the library for a fresh snapshot, which also retries marker verification. */
  onRetryNewMarker?: () => void;
  retryingNewMarker?: boolean;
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
  const empty =
    !newMarkerUnavailable && needsYou.length === 0 && fresh.length === 0;
  const seen = [...cleared.documents].sort((a, b) => b.filedAtMs - a.filedAtMs);
  const [freshPageAsked, setFreshPage] = useState(1);
  const [seenPageAsked, setSeenPage] = useState(1);
  const freshPage = notificationPage(fresh, freshPageAsked);
  const seenPage = notificationPage(seen, seenPageAsked);
  // A list that shrank under its page (the last entry of the last page cleared) shows the page
  // before; keep the asked page in step so it does not jump back when the list grows again.
  useEffect(() => {
    if (freshPage.page !== freshPageAsked) setFreshPage(freshPage.page);
  }, [freshPage.page, freshPageAsked]);
  useEffect(() => {
    if (seenPage.page !== seenPageAsked) setSeenPage(seenPage.page);
  }, [seenPage.page, seenPageAsked]);
  // After Previous or Next, the focus goes to the list's heading, so the reader starts the new
  // page from its top (the button pressed may be gone or disabled on the new page).
  const freshHeading = useRef<HTMLHeadingElement | null>(null);
  const seenSummary = useRef<HTMLElement | null>(null);
  const [focusAfterPage, setFocusAfterPage] = useState<"fresh" | "seen" | null>(
    null,
  );
  useEffect(() => {
    if (focusAfterPage === "fresh") freshHeading.current?.focus();
    if (focusAfterPage === "seen") seenSummary.current?.focus();
    if (focusAfterPage) setFocusAfterPage(null);
  }, [focusAfterPage]);
  const filed = (ms: number) =>
    t("notificationsPage.filed", { date: new Date(ms).toLocaleDateString() });
  // The visible word comes first in each button's name, then the document (WCAG 2.5.3).
  const named = (action: string, name: string) =>
    t("interface.clinicNew.named", { action, detail: name });
  // Each reminder keeps its own words and buttons; the page gives it the row's icon by what it is.
  const reminderIcon = (node: ReactNode): IconName =>
    isValidElement(node) && (node.key === "backup" || node.key === "recovery")
      ? "shield"
      : "info";
  // A group's count beside its heading. Hidden from screen readers: the list says how many it holds.
  const count = (n: number) => (
    <span className="native-notifications-count" aria-hidden="true">
      {n}
    </span>
  );
  // Previous, "Page 2 of 7", Next under a list of more than one page. Real buttons, named in full
  // ("Previous page"); each name contains its visible word (WCAG 2.5.3). The one that cannot go
  // further is disabled.
  const pager = (
    list: string,
    page: number,
    pageCount: number,
    go: (page: number) => void,
  ) =>
    pageCount > 1 && (
      <nav
        className="native-notifications-pager"
        aria-label={t("notificationsPage.pages", { list })}
      >
        <button
          className="button quiet"
          type="button"
          disabled={page <= 1}
          aria-label={t("notificationsPage.previousPage")}
          onClick={() => go(page - 1)}
        >
          <span aria-hidden="true">‹</span> {t("notificationsPage.previous")}
        </button>
        <span className="native-notifications-page">
          {t("notificationsPage.pageOf", { page, pages: pageCount })}
        </span>
        <button
          className="button quiet"
          type="button"
          disabled={page >= pageCount}
          aria-label={t("notificationsPage.nextPage")}
          onClick={() => go(page + 1)}
        >
          {t("notificationsPage.next")} <span aria-hidden="true">›</span>
        </button>
      </nav>
    );
  const documentRow = (
    document: NotificationDocument,
    onOpen: (id: string) => void,
    onClear?: (id: string) => void,
  ) => (
    <li key={document.id} className="native-notifications-row">
      <span className="native-notifications-icon">
        <Icon name="letter" />
      </span>
      <strong className="native-notifications-title">{document.name}</strong>
      <span className="native-notifications-date">
        {filed(document.filedAtMs)}
      </span>
      <span className="native-notifications-row-actions">
        <button
          className="button quiet"
          type="button"
          aria-label={named(t("notificationsPage.open"), document.name)}
          onClick={() => onOpen(document.id)}
        >
          {t("notificationsPage.open")}
        </button>
        {onClear && (
          <button
            className="button quiet"
            type="button"
            disabled={newDocuments.busy}
            aria-label={named(t("notificationsPage.clear"), document.name)}
            onClick={() => onClear(document.id)}
          >
            {t("notificationsPage.clear")}
          </button>
        )}
      </span>
    </li>
  );
  return (
    <main className="library-main purpose-screen native-notifications">
      <button className="button breadcrumb" type="button" onClick={onBack}>
        <span aria-hidden="true">‹</span> {t("notificationsPage.back")}
      </button>
      <div className="main-head">
        <div>
          <h1 id="notifications-title" ref={heading} tabIndex={-1}>
            {t("notificationsPage.title")}
          </h1>
        </div>
      </div>
      {newMarkerUnavailable && (
        <div
          className="purpose-note warning native-notifications-marker-error"
          role="alert"
        >
          <Icon name="info" />
          <span>{t("notificationsPage.markerUnavailable")}</span>
          {onRetryNewMarker && (
            <button
              className="button quiet"
              type="button"
              disabled={retryingNewMarker}
              onClick={onRetryNewMarker}
            >
              {t("portal.tryAgain")}
            </button>
          )}
        </div>
      )}
      <p className="status-line" role="status" aria-live="polite">
        {notice}
      </p>
      <div
        className="native-notifications-scroll"
        role="region"
        aria-labelledby="notifications-title"
        tabIndex={0}
        onKeyDown={(event) => {
          const region = event.currentTarget;
          if (
            event.target !== region ||
            event.altKey ||
            event.ctrlKey ||
            event.metaKey ||
            event.shiftKey ||
            region.scrollHeight <= region.clientHeight
          )
            return;
          // A native page-scroll animation can keep moving after Home or End.
          // Handle the page keys here too, keeping one eighth of a page in view.
          const pageStep = region.clientHeight * 0.875;
          let top: number;
          switch (event.key) {
            case "Home":
              top = 0;
              break;
            case "End":
              top = region.scrollHeight;
              break;
            case "PageDown":
              top = region.scrollTop + pageStep;
              break;
            case "PageUp":
              top = region.scrollTop - pageStep;
              break;
            default:
              return;
          }
          event.preventDefault();
          region.scrollTo({ top, behavior: "instant" });
        }}
      >
        {empty && (
          <div className="native-notifications-empty">
            <span className="native-notifications-icon">
              <Icon name="bell" />
            </span>
            <p>{t("notificationsPage.empty")}</p>
          </div>
        )}
        {needsYou.length > 0 && (
          <section
            className="native-notifications-group native-notifications-needs"
            aria-labelledby="notifications-needs-you"
          >
            <div className="native-notifications-group-head">
              <h2 id="notifications-needs-you">
                {t("notificationsPage.needsYou")}
                {count(needsYou.length)}
              </h2>
            </div>
            <ul className="native-notifications-list">
              {needsYou.map((node, index) => (
                <li
                  key={index}
                  className="native-notifications-row native-notifications-reminder"
                >
                  <span className="native-notifications-icon">
                    <Icon name={reminderIcon(node)} />
                  </span>
                  <div className="native-notifications-body">{node}</div>
                </li>
              ))}
            </ul>
          </section>
        )}
        {fresh.length > 0 && (
          <section
            className="native-notifications-group"
            aria-labelledby="notifications-new"
          >
            <div className="native-notifications-group-head">
              <h2 id="notifications-new" ref={freshHeading} tabIndex={-1}>
                {t("notificationsPage.newFromClinic")}
                {count(fresh.length)}
              </h2>
              <div className="native-notifications-group-actions">
                {newDocuments.onShowInList && (
                  <button
                    className="button quiet"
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
                    className="button quiet"
                    type="button"
                    disabled={newDocuments.busy}
                    onClick={newDocuments.onClearAll}
                  >
                    {t("notificationsPage.clearAll")}
                  </button>
                )}
              </div>
            </div>
            <ul className="native-notifications-list">
              {freshPage.items.map((document) =>
                documentRow(
                  document,
                  newDocuments.onOpen,
                  newDocuments.onClear,
                ),
              )}
            </ul>
            {pager(
              t("notificationsPage.newFromClinic"),
              freshPage.page,
              freshPage.pageCount,
              (page) => {
                setFreshPage(page);
                setFocusAfterPage("fresh");
              },
            )}
          </section>
        )}
        {(seen.length > 0 || putOff.length > 0) && (
          <details
            className="native-notifications-cleared"
            onToggle={(event) => {
              // Closed and opened again, Cleared starts at its first page.
              if (!event.currentTarget.open) setSeenPage(1);
            }}
          >
            <summary ref={seenSummary}>
              <span>{t("notificationsPage.cleared")}</span>
              {count(seen.length + putOff.length)}
            </summary>
            <ul className="native-notifications-list">
              {putOff.map((line) => (
                <li key={line} className="native-notifications-row">
                  <span className="native-notifications-icon">
                    <Icon name="clock" />
                  </span>
                  <span className="native-notifications-title">{line}</span>
                </li>
              ))}
              {seenPage.items.map((document) =>
                documentRow(document, cleared.onOpen),
              )}
            </ul>
            {pager(
              t("notificationsPage.cleared"),
              seenPage.page,
              seenPage.pageCount,
              (page) => {
                setSeenPage(page);
                setFocusAfterPage("seen");
              },
            )}
          </details>
        )}
      </div>
    </main>
  );
}
