import { useEffect, useRef, type ReactNode, type RefObject } from "react";
import { useI18n } from "../i18n";

/**
 * The Notifications page: the things that wait for the patient, in one place instead of above
 * the list of documents.
 *
 * - **Needs you** holds the reminders (person details, backup, recovery key) the library head
 *   used to carry. **New from your clinic** holds the "{N} new" strip. A group with nothing in it
 *   is not drawn, so a page with nothing waiting says so in one line.
 * - The library passes the pieces in, already wired to its own actions, so the reminders behave
 *   exactly as they did at the top of the records; only where they live has changed.
 * - It is a page, not a dialog: the heading takes the focus when it opens (so a screen reader
 *   starts at "Notifications"), and "Back to your documents" leaves it.
 */
export function NotificationsPage({
  needsYou,
  newFromClinic,
  notice = "",
  headingRef,
  focusOnOpen = true,
  onBack,
}: {
  /** The reminders that need the patient, each already a labelled note; empty when none. */
  needsYou: ReactNode[];
  /** The "{N} new from your clinic" strip, or null when nothing is new. */
  newFromClinic: ReactNode | null;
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
  const empty = needsYou.length === 0 && !newFromClinic;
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
      {/* The strip is its own labelled region whose heading is the count, so it needs no
          second heading here. */}
      {newFromClinic}
    </main>
  );
}
