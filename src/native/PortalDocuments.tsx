import {
  useEffect,
  useId,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import {
  formatDate,
  formatDeviceName,
  getLocale,
  useI18n,
  useTextState,
  message,
  deferredText,
  resolveText,
  t as translateNow,
  type MessageKey,
  type UiText,
} from "../i18n";
import { NoticesAfterLink } from "./NoticesAfterLink";
import { hasVaultErrorCode, vaultErrorMessage } from "../vault";
import type {
  VaultBridge,
  VaultSnapshot,
  PortalLinkSummary,
  SnapshotCapture,
} from "../vault";
import { checkClinicDocuments, documentCheckText } from "./documentCheck";
import { useModalFocus } from "../useModalFocus";
import {
  isAwaitingApproval,
  isRateLimited,
  timeLeft,
  useApprovalPolling,
  waitingNow,
  type CheckChange,
  type LiveApproval,
  type PollApproval,
  type PortalWaits,
} from "./useApprovalPolling";
import { RefusedDeliveries } from "./RefusedDeliveries";
import { ConfirmDialog } from "./ConfirmDialog";
import { QR_SCAN_PLATFORMS } from "./photo";

/** A request with more than this left is one staff may answer later in the day (contract v2):
 * a request with a clinic code or one waiting to be answered lasts ten minutes. */
const STAFF_REQUEST_MS = 60 * 60_000;

interface Props {
  bridge: VaultBridge;
  snapshot: VaultSnapshot;
  busy: boolean;
  working?: boolean;
  readOnly: boolean;
  run: (operation: () => Promise<void>) => Promise<void>;
  /** Checks a device's approval status quietly; given to the clinic setup
   * view only, which then refreshes it automatically while open (#131). */
  poll?: PollApproval;
  /** The session's per-portal waits after a portal asked to wait (#131). */
  waits?: PortalWaits;
  refresh: () => Promise<VaultSnapshot>;
  setNotice: (text: UiText) => void;
  compact?: boolean;
  showCheck?: boolean;
  /** Where the "Link another clinic" dialog is drawn: beside the library's
   * other dialogs, outside the page it makes inert while one is open (#145).
   * Without it, the dialog is drawn in place. */
  dialogHost?: HTMLElement | null;
  /** Told when that dialog opens and closes, so the library can make the
   * rest of the page inert (#145). */
  onDialogChange?: (open: boolean) => void;
}

/** "Link another clinic" (#145): the link form in the same dialog as a
 * folder's Rename (#126). Focus goes to the address; Escape, Cancel or a
 * click outside close it, and focus goes back to the button that opened it. */
function LinkClinicDialog({
  disabled,
  firstField,
  onSubmit,
  onClose,
  children,
}: {
  disabled: boolean;
  firstField: RefObject<HTMLInputElement | null>;
  onSubmit: (event: FormEvent) => void;
  onClose: () => void;
  children: ReactNode;
}) {
  const { t } = useI18n();
  const dialogRef = useRef<HTMLElement | null>(null);
  useModalFocus(true, dialogRef, onClose, firstField);
  return (
    <div className="dialog-backdrop" role="presentation" onMouseDown={onClose}>
      <section
        ref={dialogRef}
        className="record-dialog native-rename-dialog portal-link-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="portal-link-dialog-title"
        aria-describedby="portal-link-dialog-intro"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <header className="dialog-head">
          <h2 id="portal-link-dialog-title">{t("portal.linkAnother")}</h2>
        </header>
        <form onSubmit={onSubmit}>
          <div className="native-rename-fields">
            <p id="portal-link-dialog-intro">{t("portal.intro")}</p>
            <p>{t("portal.connectConsent")}</p>
            {/* Implied consent (pilot decision 3): how to stop, before linking. */}
            <p className="portal-unlink-notice">{t("portal.unlinkNotice")}</p>
            {children}
          </div>
          <footer className="dialog-actions">
            <button className="button" type="button" onClick={onClose}>
              {t("common.cancel")}
            </button>
            <button
              className="button primary"
              type="submit"
              disabled={disabled}
            >
              {t("portal.link")}
            </button>
          </footer>
        </form>
      </section>
    </div>
  );
}

/** The first link that has finished linking (an incomplete one has not).
 * From the snapshot only, on purpose: a link the portal later says was removed
 * still counts, so live state alone never makes a vault look newly linked. */
const workingLink = (links: PortalLinkSummary[] | undefined) =>
  (links ?? []).find((link) => !link.incomplete) ?? null;
/** When the patient stopped checking this clinic, or undefined for a link
 * that was never stopped. The app leaves the field out for such a link; a
 * null (as the app sent before #675) means the same, never "stopped at 0",
 * which showed a working link as "Stopped on 1969-12-31". */
const stoppedAt = (link: PortalLinkSummary): number | undefined =>
  typeof link.stoppedAtMs === "number" ? link.stoppedAtMs : undefined;
/** What a device's card says about its approval: a message, or the error
 * an automatic check failed with. Only the saved, verified state says the
 * clinic approved it; what the latest automatic check found (`live`) only
 * describes a request that is still open. */
type CardState = { key: MessageKey } | { failed: unknown };
function cardState(link: PortalLinkSummary, live?: LiveApproval): CardState {
  const say = (key: MessageKey) => ({ key });
  if (link.incomplete) return say("portal.incomplete");
  if (link.clinicApproved)
    return say(
      link.approvalByCode ? "portal.approvedByCode" : "portal.approved",
    );
  if (link.approvalRequestLimitReached) return say("portal.approvalContact");
  if (link.approvalStatus === "expired")
    return say("portal.approvalExpiredCard");
  if (link.approvalStatus === "cancelled")
    return say("portal.approvalCancelled");
  if (
    link.approvalStatus === "accepted" ||
    ["staff_required", "no_accepted_approver"].includes(
      link.approvalReason ?? "",
    )
  )
    return say("portal.approvalContact");
  if (link.approvalStatus === "refused")
    return say(
      link.approvalReason === "code_attempts"
        ? "portal.codeLocked"
        : "portal.approvalRefused",
    );
  if (!link.approvalRequested) return say("portal.notRequested");
  // A check that failed says why; a network failure or a portal asking to
  // wait says only that the state is not known: never that the request
  // expired or was refused.
  if (live?.kind === "failed") return { failed: live.error };
  if (live?.kind === "missing") return say("portal.approvalMissing");
  if (live?.kind === "unreachable") return say("portal.approvalUnreachable");
  if (live?.kind === "refused") return say("portal.approvalUnanswered");
  if (live?.kind === "wait") return say("portal.approvalWait");
  if (link.approvalStatus === "challenge_ready") {
    // The clinic asked for the code it emailed (#141).
    if (!link.approvalByCode) return say("portal.approvalPickedUp");
    if (link.approvalCodeLocked) return say("portal.codeLocked");
    return say(
      link.approvalCodeSubmitted ? "portal.codeSubmitted" : "portal.codeNeeded",
    );
  }
  if (live?.kind === "waiting") return say("portal.awaitingClinic");
  return say("portal.awaiting");
}
/** Two card states are the same when they say the same thing. The comparison of two failed
 * states (by code, below) is not reached today: a failed link is dropped from what automatic
 * checks watch (`checked` in useApprovalPolling.ts), and every check or request the patient
 * starts ends in `polling.restart(known)`, where `known` is the link's waiting state or nothing,
 * so a change never goes from one failed state straight to another. Kept for a change that
 * would let it. */
function sameState(a: CardState, b: CardState): boolean {
  if ("key" in a || "key" in b)
    return "key" in a && "key" in b && a.key === b.key;
  const code = (value: unknown) =>
    typeof value === "object" && value !== null
      ? (value as { code?: unknown }).code
      : value;
  return code(a.failed) === code(b.failed);
}

export function PortalDocuments({
  bridge,
  snapshot,
  busy,
  working = false,
  readOnly,
  run,
  poll,
  waits,
  refresh,
  setNotice,
  compact = false,
  showCheck = true,
  dialogHost,
  onDialogChange,
}: Props) {
  const { locale, t } = useI18n();
  const deviceNameHelpId = useId();
  const [address, setAddress] = useState("");
  const [code, setCode] = useState("");
  // The name the patient typed for this device, if any. Until they type one,
  // `device` is the default in the language in use ("myCarlos on Windows").
  const [typedDevice, setDevice] = useState<string | null>(null);
  const [platformName, setPlatformName] = useState<string | null>(null);
  // An Android phone or tablet: the Scan the QR code button is shown only there (#639), and only when the
  // build has a scanner. A computer, and for now an iPhone, types the address and code.
  const [phone, setPhone] = useState(false);
  const [scanning, setScanning] = useState(false);
  const device =
    typedDevice ??
    (platformName ? formatDeviceName(locale, platformName) : "myCarlos");
  const [person, setPerson] = useState("");
  // The link the notices step follows, while it is offered.
  const [offerNotices, setOfferNotices] = useState<string | null>(null);
  // The first working clinic link (#235): when the vault, open here, goes from
  // no working link to one, document notices are offered once. Watching the
  // vault rather than one button keeps it right whichever action made the link.
  // Only the full panel offers it, so a compact copy never opens a second one.
  // Links not known yet (linking off, or no list in this snapshot) are not
  // "no link": an already linked vault must not look newly linked at unlock.
  const firstWorking =
    snapshot.portalLinkingEnabled === true && snapshot.portalLinks !== undefined
      ? (workingLink(snapshot.portalLinks)?.id ?? "")
      : null;
  const hasWorkingLink = firstWorking === null ? null : firstWorking !== "";
  const hadWorkingLink = useRef<boolean | null>(null);
  useEffect(() => {
    if (compact || hasWorkingLink === null) return;
    if (hadWorkingLink.current === false && hasWorkingLink && firstWorking)
      setOfferNotices(firstWorking);
    hadWorkingLink.current = hasWorkingLink;
  }, [hasWorkingLink, firstWorking, compact]);
  // The panel's own status line: a copy result, or what an automatic check
  // found that changed. Read out politely; nothing here takes focus. A
  // check's change is already on the device's card, so it is only heard.
  // Its text follows the app's language after it is set (main's text state).
  const [statusText, setStatusText] = useTextState();
  const [statusHeardOnly, setStatusHeardOnly] = useState(false);
  const statusLine = { text: statusText, heardOnly: statusHeardOnly };
  const statusOwnerRef = useRef<{
    capture: SnapshotCapture;
    partial: boolean;
  } | null>(null);
  const setStatusLine = (next: { text: UiText; heardOnly?: boolean }) => {
    setStatusText(next.text);
    setStatusHeardOnly(Boolean(next.heardOnly));
  };
  useEffect(() => {
    const owner = statusOwnerRef.current;
    if (
      owner &&
      (owner.capture.epoch !== snapshot.capture.epoch ||
        (owner.partial
          ? owner.capture.sequence <= snapshot.capture.sequence
          : owner.capture.sequence < snapshot.capture.sequence))
    ) {
      statusOwnerRef.current = null;
      if (statusHeardOnly) setStatusLine({ text: "" });
    }
  }, [snapshot.capture.epoch, snapshot.capture.sequence, statusHeardOnly]);
  const [connecting, setConnecting] = useState(false);
  const [focusLink, setFocusLink] = useState<string | null>(null);
  // After Try again (#143), focus goes back to the button, or to the
  // clinic's name once its documents verified and the button is gone.
  const [focusAfterRetry, setFocusAfterRetry] = useState<string | null>(null);
  // "Remove this link" (#160): the link being confirmed, and the heading to
  // focus once it is gone (the card that was there is not).
  const [removing, setRemoving] = useState<PortalLinkSummary | null>(null);
  // "Stop checking this clinic" and "Remove all incomplete attempts" (#160).
  const [stopping, setStopping] = useState<PortalLinkSummary | null>(null);
  const [removingAll, setRemovingAll] = useState(false);
  const [focusAfterRemove, setFocusAfterRemove] = useState<string | null>(null);
  useEffect(() => {
    if (!focusAfterRetry || busy || working) return;
    if (document.activeElement === document.body) {
      (
        document.getElementById(`portal-try-again-${focusAfterRetry}`) ??
        document.getElementById(`portal-link-title-${focusAfterRetry}`)
      )?.focus();
    }
    setFocusAfterRetry(null);
  }, [focusAfterRetry, busy, working, snapshot.portalLinks]);
  useEffect(() => {
    if (focusAfterRemove === null || busy || working) return;
    (
      (focusAfterRemove
        ? document.getElementById(`portal-link-title-${focusAfterRemove}`)
        : null) ??
      document.getElementById("portal-earlier-toggle") ??
      document.getElementById("portal-title")
    )?.focus();
    setFocusAfterRemove(null);
  }, [focusAfterRemove, busy, working, snapshot.portalLinks]);
  // "Link another clinic" (#145): its dialog, and where focus goes once a
  // link sent from it is over: the clinic's heading, or else back to the
  // button that opened it.
  const [linkDialog, setLinkDialog] = useState(false);
  // The last working link turned removed while the dialog was open (#293): the form moves to the
  // panel, and the focus goes to its first field once the dialog has gone.
  const [formToFocus, setFormToFocus] = useState(false);
  const linkAnotherRef = useRef<HTMLButtonElement | null>(null);
  const addressRef = useRef<HTMLInputElement | null>(null);
  // The panel's own form, for the focus after a dialog is dropped: `addressRef` is shared with the
  // dialog's field and goes null when that field unmounts.
  const panelFormRef = useRef<HTMLFormElement | null>(null);
  const returnToLinkAnother = useRef(false);
  // From the moment a link is sent until the work ends, its form (or the
  // dialog's opener) is disabled. Focus that was there waits on the panel's
  // heading, not on the page, and counts as lost when the work ends: it then
  // goes to the new clinic. If no link came of it, focus sent from the
  // panel's form stays on the heading, so the reason (the app's status line)
  // is heard rather than cut off by a focus move, and the form is the next
  // stop. Sent from the dialog, it goes back to Link another clinic (#145),
  // which is not the next stop from the heading.
  const sectionRef = useRef<HTMLElement | null>(null);
  const [linking, setLinking] = useState(false);
  const parked = () => {
    const active = document.activeElement;
    return (
      active === null ||
      active === document.body ||
      active.id === "portal-title"
    );
  };
  // The code each device's clinic emailed, as typed, and what the last try
  // with it found (#141). The code is cleared once it has been sent.
  const [approvalCodes, setApprovalCodes] = useState<Record<string, string>>(
    {},
  );
  const [codeIssues, setCodeIssues] = useState<Record<string, UiText>>({});
  // Only working links are listed. Attempts that never finished, and devices
  // a check found removed from their portal, wait behind a button; each
  // card's device code and fingerprint wait behind "Show device details".
  const [showEarlier, setShowEarlier] = useState(false);
  const [detailsOpen, setDetailsOpen] = useState<Record<string, boolean>>({});
  const submitting = useRef(false);
  const codeRevision = useRef(0);
  const submittedRevision = useRef<number | null>(null);
  const shown = useRef(true);
  useEffect(() => {
    shown.current = true;
    void bridge
      .platform()
      .then((platform) => {
        const os: Record<string, string> = {
          windows: "Windows",
          macos: "macOS",
          linux: "Linux",
          android: "Android",
          ios: "iOS",
        };
        if (shown.current && os[platform]) setPlatformName(os[platform]);
        if (shown.current)
          // Android only: the iPhone scanner is not in this build, so an iPhone would show a button that
          // always fails. QR_SCAN_PLATFORMS gets "ios" in the change that adds the iPhone scanner.
          setPhone(QR_SCAN_PLATFORMS.has(platform));
      })
      .catch(() => {});
    return () => {
      shown.current = false;
    };
  }, [bridge]);
  // A device's heading. A device listed with the earlier attempts while they
  // are hidden has none: focus goes to the button that shows them, else to
  // the panel's heading.
  const focusDevice = (linkId: string) =>
    (
      document.getElementById(`portal-link-title-${linkId}`) ??
      document.getElementById("portal-earlier-toggle") ??
      document.getElementById("portal-title")
    )?.focus();
  useEffect(() => {
    if (connecting || !focusLink) return;
    // A failed attempt is saved, and listed with the earlier attempts.
    const saved = snapshot.portalLinks?.some((link) => link.id === focusLink);
    const target =
      document.getElementById(`portal-link-title-${focusLink}`) ??
      (saved ? document.getElementById("portal-earlier-toggle") : null);
    if (!target) return;
    if (parked()) target.focus();
    returnToLinkAnother.current = false;
    setFocusLink(null);
  }, [connecting, focusLink, snapshot.portalLinks]);
  useEffect(() => {
    // The status line goes back to its own text when clinic work ends; an
    // earlier "copied", or an earlier check's change, must not be read out
    // again then.
    if (connecting || working) setStatusLine({ text: "" });
  }, [connecting, working]);
  const available = Boolean(
    snapshot.portalLinkingEnabled &&
      bridge.connectPortal &&
      bridge.checkDocuments,
  );
  const links = snapshot.portalLinks ?? [];
  // The library makes the page inert while the dialog is open. It is told in
  // the same event that opens or closes the dialog, so that the page is no
  // longer inert when the dialog hands focus back to its button.
  const dialogChange = useRef(onDialogChange);
  dialogChange.current = onDialogChange;
  const showLinkDialog = (open: boolean) => {
    setLinkDialog(open);
    dialogChange.current?.(open);
  };
  useEffect(() => {
    if (!linked && linkDialog) {
      // The "Link another clinic" button is gone and the same fields now stand on the panel (what
      // was typed is kept: the fields are one set of state). Do not leave the patient in a dialog
      // that has no button to come back to, and do not drop the focus on the page body.
      setFormToFocus(true);
      showLinkDialog(false);
    }
  });
  useEffect(() => {
    if (!formToFocus || linkDialog) return;
    // The dialog's own cleanup has already tried to return the focus to a button that is gone.
    panelFormRef.current?.querySelector<HTMLInputElement>("input")?.focus();
    setFormToFocus(false);
  });
  useEffect(() => () => dialogChange.current?.(false), []);
  useEffect(() => {
    if (connecting || focusLink || !returnToLinkAnother.current) return;
    // A refused link leaves the button disabled for a render after
    // `connecting` ends; wait until it can take focus again.
    if (linkAnotherRef.current?.disabled) return;
    returnToLinkAnother.current = false;
    if (parked()) linkAnotherRef.current?.focus();
  }, [connecting, focusLink, busy, working, readOnly]);
  useEffect(() => {
    if (!linking && !connecting) return;
    const active = document.activeElement;
    if (
      active === null ||
      active === document.body ||
      (sectionRef.current?.contains(active) && active.matches(":disabled"))
    )
      document.getElementById("portal-title")?.focus();
  }, [linking, connecting, busy, working, readOnly]);
  // In the language now in use, also when read again later (deferred text).
  const stateText = (state: CardState) =>
    "key" in state ? translateNow(state.key) : vaultErrorMessage(state.failed);
  // A control an automatic check is about to remove or disable, if it has
  // focus: focus then goes to its device's heading, not to the page.
  const checkFocus = useRef<{
    linkId: string;
    control: Element;
    // The check put the vault into read-only recovery: the render that
    // disables the control comes after the app reads the vault again.
    untilReadOnly: boolean;
  } | null>(null);
  // Said once, when an automatic check changes what a card says (#131). A
  // check that finds nothing new says nothing; nor does the first check
  // confirming that the portal has a request the card already calls saved.
  const said = ({
    before,
    after,
    recovery,
    capture,
    afterCapture,
  }: CheckChange) => {
    // Kept for the session, so the device stays with the earlier attempts
    // after this view is left and opened again.
    if (
      after.live?.kind === "failed" &&
      hasVaultErrorCode(after.live.error, "portal_device_removed")
    )
      waits?.deviceRemoved(after.link.id);
    const focused = document.activeElement;
    if (
      focused &&
      document.getElementById(`portal-link-${after.link.id}`)?.contains(focused)
    )
      checkFocus.current = {
        linkId: after.link.id,
        control: focused,
        untilReadOnly: recovery === true,
      };
    const was = cardState(before.link, before.live);
    const now = cardState(after.link, after.live);
    if (
      sameState(was, now) ||
      ("key" in was &&
        "key" in now &&
        was.key === "portal.awaiting" &&
        now.key === "portal.awaitingClinic")
    )
      return;
    const several = links.length > 1;
    statusOwnerRef.current = capture
      ? { capture, partial: true }
      : afterCapture
        ? { capture: afterCapture, partial: false }
        : null;
    setStatusLine({
      text: deferredText(() =>
        several
          ? translateNow("portal.clinicIssue", {
              clinic: after.link.clinicName ?? after.link.portalBase,
              detail: stateText(now),
            })
          : stateText(now),
      ),
      heardOnly: true,
    });
  };
  useEffect(() => {
    // After the render that follows a check: was the focused control removed
    // or disabled by it? Only then is focus moved, and only to that device.
    const remembered = checkFocus.current;
    if (!remembered) return;
    const { linkId, control, untilReadOnly } = remembered;
    const active = document.activeElement;
    if (active !== control && active !== document.body && active !== null) {
      checkFocus.current = null;
      return;
    }
    if (untilReadOnly && !readOnly) return;
    checkFocus.current = null;
    if (control.isConnected && !(control as HTMLButtonElement).disabled) return;
    focusDevice(linkId);
  });
  // The control in a code form that had focus when its code was sent
  // (#141), `from`. While the clinic work runs it is disabled, and focus falls
  // to the page. Once the work is over, focus goes to `control`: back to
  // `from`, or, for a code to correct, to the code's field, which says why.
  // If the form has gone (the code was taken, or no more are), it goes to its
  // device's heading. Never while focus is somewhere the patient put it.
  const codeFocus = useRef<{
    linkId: string;
    from: HTMLElement;
    control: HTMLElement;
    done: boolean;
  } | null>(null);
  const [, setCodeDone] = useState(0);
  useEffect(() => {
    const pending = codeFocus.current;
    if (!pending) return;
    const active = document.activeElement;
    // Still on the control that sent the code (the browser may move focus
    // off a disabled control only later) counts as not moved by the patient.
    const lost = active === document.body || active === null;
    const stayed = active === pending.from || active === pending.control;
    if (!lost && !stayed) {
      codeFocus.current = null;
      return;
    }
    if (!pending.done) return;
    const { control, linkId } = pending;
    if (control.isConnected && control.matches(":disabled")) return;
    codeFocus.current = null;
    if (!lost && active === control) return;
    if (control.isConnected) control.focus();
    else focusDevice(linkId);
  });
  const polling = useApprovalPolling({
    links,
    capture: snapshot.capture,
    poll,
    waits,
    enabled: available && !compact && !readOnly,
    busy: busy || connecting || working,
    onChange: said,
  });
  // Only working links are listed: an attempt that never finished, or a
  // device a check found removed from its portal account, is kept in the
  // vault (#130) and listed only when the patient asks for earlier attempts.
  const removedNow = (link: PortalLinkSummary) => {
    const live = polling.live[link.id];
    return (
      link.clinicRemoved === true ||
      stoppedAt(link) !== undefined ||
      waits?.isRemoved(link.id) === true ||
      (live?.kind === "failed" &&
        hasVaultErrorCode(live.error, "portal_device_removed"))
    );
  };
  const workingLinks = links.filter(
    (link) => !link.incomplete && !removedNow(link),
  );
  const earlierLinks = links.filter(
    (link) => link.incomplete || removedNow(link),
  );
  const incompleteCount = links.filter((link) => link.incomplete).length;
  // The link form is on the panel until a clinic is linked: an attempt left incomplete is not
  // one, and neither is a device a check found removed from its portal (#293), which cannot
  // work until it is connected again. After a working link, the clinics come first and the form
  // opens from "Link another clinic" (#145).
  const linked = workingLinks.length > 0;
  if (!available) return null;
  const terminal = (link: PortalLinkSummary) =>
    ["refused", "expired", "cancelled", "accepted"].includes(
      link.approvalStatus ?? "",
    );
  const disabled = busy || readOnly || connecting || working;
  /** Checks every clinic; `first` runs before, in the same operation, and
   * `after` once it has ended. */
  const check = (first?: () => Promise<void>, after?: () => void) => {
    polling.hold();
    // What this check found for each open request: the portal has it,
    // unless the check names a problem with that device's clinic.
    let known: Record<string, LiveApproval | undefined> = {};
    void run(async () => {
      // Only Try again has a first step. A plain check starts at once, in the
      // same turn as the press, as before.
      if (first) await first();
      const { result, vault: next } = await checkClinicDocuments({
        bridge,
        links,
        waits,
        refresh,
      });
      known = Object.fromEntries(
        (next.portalLinks ?? []).map((link) => [
          link.id,
          isAwaitingApproval(link) &&
          !result.issues?.some((issue) => issue.linkId === link.id)
            ? waitingNow()
            : undefined,
        ]),
      );
      // Reported after leaving this view too, as for connecting.
      setNotice(deferredText(() => documentCheckText(result)));
    }).finally(() => {
      polling.restart(known);
      after?.();
    });
  };
  /** Removes a link that delivered nothing. Focus then goes to the next card's
   * heading, else the previous one's, else the panel's heading (the rule for
   * removing the last working clinic, #382). */
  const remove = (link: PortalLinkSummary) => {
    setRemoving(null);
    const ids = [...workingLinks, ...earlierLinks].map((l) => l.id);
    const at = ids.indexOf(link.id);
    const next = ids[at + 1] ?? ids[at - 1] ?? "";
    void run(async () => {
      try {
        await bridge.removePortalLink!(link.id);
      } catch (error) {
        // The vault refused: documents from this clinic are saved, or notices are on. Nothing
        // changed, so focus stays where it is, and the card (read again, so a notices switch
        // that just came on shows) says which reason applies.
        if (hasVaultErrorCode(error, "invalid")) {
          await refresh();
          return;
        }
        throw error;
      }
      // Only a removal that happened moves focus to a card that is still there.
      setFocusAfterRemove(next);
      await refresh();
      setStatusLine({ text: message("portal.removed") });
    });
  };
  /** Stops asking a clinic that holds saved documents; the card then sits with the earlier attempts. */
  const stopChecking = (link: PortalLinkSummary) => {
    setStopping(null);
    const ids = [...workingLinks, ...earlierLinks].map((l) => l.id);
    const at = ids.indexOf(link.id);
    const next = ids[at + 1] ?? ids[at - 1] ?? "";
    void run(async () => {
      await bridge.stopCheckingPortalLink!(link.id);
      // Only a change that happened moves focus.
      setFocusAfterRemove(next);
      await refresh();
      setStatusLine({ text: message("portal.stoppedDone") });
    });
  };
  const removeAll = () => {
    setRemovingAll(false);
    void run(async () => {
      await bridge.removeIncompletePortalLinks!();
      setFocusAfterRemove("");
      await refresh();
      setStatusLine({ text: message("portal.removedAll") });
    });
  };
  const checkButton = (
    <button
      className="button"
      type="button"
      disabled={disabled || !links.some((link) => !link.incomplete)}
      onClick={() => check()}
    >
      {t(working && compact ? "portal.working" : "portal.check")}
    </button>
  );
  if (compact) return showCheck && links.length > 0 ? checkButton : null;
  /** Sends the link form; false when nothing was sent. */
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (
      disabled ||
      submitting.current ||
      !code ||
      submittedRevision.current === codeRevision.current
    )
      return false;
    submitting.current = true;
    setLinking(true);
    const revision = codeRevision.current;
    const previousIds = new Set(links.map((link) => link.id));
    polling.hold();
    let known: Record<string, LiveApproval | undefined> = {};
    void run(async () => {
      // A reply after a lock is not the next session's wait (#128).
      const session = waits?.session();
      submittedRevision.current = revision;
      if (shown.current) {
        setConnecting(true);
        // Native owns the transient code from this point. A repeated callback
        // cannot reuse this form attempt, even before React paints the clear.
        setCode("");
      }
      try {
        const result = await bridge.connectPortal!({
          portalBase: address,
          code,
          deviceName: device,
          profileId: person || null,
        });
        await refresh();
        if (shown.current) {
          setFocusLink(result.link.id);
          // The next clinic has its own address: the form opens empty for it.
          setAddress("");
        }
        // The portal answered the request: it has it open (#131).
        known = {
          [result.link.id]: result.approvalError ? undefined : waitingNow(),
        };
        if (isRateLimited(result.approvalError))
          waits?.wait(
            result.link.portalBase,
            result.approvalError.retryAfterMs,
            session,
          );
        // Reported even after the patient has left this view: the link exists
        // whether or not anyone is looking, and the line must not keep an
        // older error beside it. The setter drops it for a finished session.
        // A partial result gives the reason first, then where to look: the
        // reason's "try again" means the saved request, not a new link.
        const approvalError = result.approvalError;
        setNotice(
          deferredText(() =>
            approvalError
              ? `${vaultErrorMessage(approvalError)} ${translateNow("portal.linkedApprovalIssue")}`
              : translateNow("portal.connected"),
          ),
        );
      } catch (error) {
        const next = await refresh();
        const attempt = next.portalLinks?.find(
          (link) => !previousIds.has(link.id),
        );
        if (shown.current && attempt) setFocusLink(attempt.id);
        throw error;
      }
    }).finally(() => {
      submitting.current = false;
      if (shown.current) {
        setConnecting(false);
        setLinking(false);
      }
      polling.restart(known);
    });
    return true;
  };
  const submitFromDialog = (event: FormEvent) => {
    if (!submit(event)) return;
    returnToLinkAnother.current = true;
    showLinkDialog(false);
  };
  // The patient's own request or restart for one device: it finishes before
  // automatic checks begin again, and an answer from the portal means it has
  // the request open.
  const requestAction = (
    link: PortalLinkSummary,
    send: (linkId: string) => Promise<void>,
  ) => {
    polling.hold();
    let known: LiveApproval | undefined;
    void run(async () => {
      const session = waits?.session();
      try {
        await send(link.id);
        known = waitingNow();
      } catch (error) {
        if (isRateLimited(error))
          waits?.wait(link.portalBase, error.retryAfterMs, session);
        throw error;
      } finally {
        await refresh();
      }
    }).finally(() => polling.restart({ [link.id]: known }));
  };
  // The code the clinic emailed for one device's request (#141). The native
  // side checks it against this clinic and sends it only if it matches; the
  // clinic's answer then comes through the automatic checks.
  const submitCode = (event: FormEvent, link: PortalLinkSummary) => {
    event.preventDefault();
    if (disabled || !bridge.submitApprovalCode) return;
    const typed = approvalCodes[link.id] ?? "";
    setCodeIssues((issues) => ({ ...issues, [link.id]: "" }));
    const active = document.activeElement;
    codeFocus.current =
      active instanceof HTMLElement &&
      document.getElementById(`portal-code-form-${link.id}`)?.contains(active)
        ? { linkId: link.id, from: active, control: active, done: false }
        : null;
    polling.hold();
    let known: LiveApproval | undefined;
    void run(async () => {
      const session = waits?.session();
      try {
        await bridge.submitApprovalCode!(link.id, typed);
        known = waitingNow();
        if (shown.current) {
          setApprovalCodes((codes) => ({ ...codes, [link.id]: "" }));
          setStatusLine({ text: message("portal.codeSubmitted") });
        }
      } catch (error) {
        if (isRateLimited(error))
          waits?.wait(link.portalBase, error.retryAfterMs, session);
        // What the code itself met is said beside it; anything else is
        // said as for the other clinic actions.
        const retry = ["approval_code_mismatch", "approval_code_format"].some(
          (code) => hasVaultErrorCode(error, code),
        );
        const final = ["approval_code_locked", "approval_code_not_open"].some(
          (code) => hasVaultErrorCode(error, code),
        );
        if (!retry && !final) throw error;
        if (shown.current) {
          setCodeIssues((issues) => ({
            ...issues,
            [link.id]: deferredText(() => vaultErrorMessage(error)),
          }));
          // A code to correct: focus goes back to its field, which the
          // error describes, rather than to Confirm code, so the reason is
          // heard however the code was sent.
          const field = document.getElementById(`portal-code-${link.id}`);
          if (retry && field && codeFocus.current?.linkId === link.id)
            codeFocus.current.control = field;
          if (final) {
            // The form may go with the next state: also said in the panel.
            setApprovalCodes((codes) => ({ ...codes, [link.id]: "" }));
            setStatusLine({
              text: deferredText(() => vaultErrorMessage(error)),
            });
          }
        }
      } finally {
        await refresh();
      }
    }).finally(() => {
      if (codeFocus.current?.linkId === link.id) codeFocus.current.done = true;
      setCodeDone((count) => count + 1);
      polling.restart({ [link.id]: known });
    });
  };
  // Scan the portal's link QR (#639). The camera opens only from this tap. What it reads goes to
  // native, which checks it is the portal's link QR (five members, an https address, the link-code
  // alphabet) and gives back only the address and the code: they fill the two fields and nothing is
  // sent until the patient taps Connect. A refused permission or a QR that is not the portal's
  // leaves the typed fields as they were.
  const canScan = phone && Boolean(bridge.scanLinkQr && bridge.parseLinkQr);
  const scan = () => {
    if (disabled || scanning || !canScan) return;
    setScanning(true);
    void (async () => {
      try {
        const scanned = await bridge.scanLinkQr!({
          title: t("portal.scan"),
          hint: t("portal.scanWindowHint"),
          cancel: t("common.cancel"),
        });
        if (!shown.current) return;
        if (scanned.status === "text") {
          const filled = await bridge.parseLinkQr!(scanned.text);
          if (!shown.current) return;
          // A new code, so a repeated tap on Connect is not mistaken for the last attempt's.
          codeRevision.current += 1;
          setAddress(filled.portalUrl);
          setCode(filled.code);
          setStatusLine({ text: message("portal.scanFilled") });
        } else if (scanned.status === "denied") {
          setStatusLine({ text: message("portal.scanDenied") });
        }
      } catch (error) {
        if (shown.current)
          setStatusLine({ text: deferredText(() => vaultErrorMessage(error)) });
      } finally {
        if (shown.current) setScanning(false);
      }
    })();
  };
  // The link form's fields: on the panel before a clinic is linked, in the
  // "Link another clinic" dialog after (#145).
  const linkFields = (
    <>
      {canScan && (
        <>
          <button
            className="button"
            type="button"
            onClick={scan}
            disabled={disabled || scanning}
          >
            {t("portal.scan")}
          </button>
          <p>{t("portal.scanHelp")}</p>
        </>
      )}
      <label>
        {t("portal.address")}
        <input
          ref={addressRef}
          type="url"
          required
          value={address}
          maxLength={1024}
          autoCapitalize="none"
          spellCheck={false}
          onChange={(e) => setAddress(e.target.value)}
          disabled={disabled}
        />
      </label>
      <label>
        {t("portal.code")}
        <input
          type="text"
          required
          value={code}
          maxLength={64}
          autoComplete="off"
          autoCapitalize="characters"
          spellCheck={false}
          onChange={(e) => {
            codeRevision.current += 1;
            setCode(e.target.value);
          }}
          disabled={disabled}
        />
      </label>
      <label>
        {t("portal.deviceName")}
        <input
          required
          value={device}
          maxLength={64}
          aria-describedby={deviceNameHelpId}
          onChange={(e) => setDevice(e.target.value)}
          disabled={disabled}
        />
      </label>
      {/* The clinic stores this name: say so, and ask for a device name, not a person's. */}
      <p id={deviceNameHelpId}>{t("portal.deviceNameHelp")}</p>
      <label>
        {t("portal.person")}
        <select
          value={person}
          onChange={(e) => setPerson(e.target.value)}
          disabled={disabled}
        >
          <option value="">{t("portal.matchPerson")}</option>
          {snapshot.profiles
            .filter((p) => p.id !== snapshot.sharedProfileId)
            .map((p) => (
              <option key={p.id} value={p.id}>
                {p.displayName}
              </option>
            ))}
        </select>
      </label>
      <p>{t("portal.routing")}</p>
    </>
  );
  const linkDialogShown = linkDialog && (
    <LinkClinicDialog
      disabled={disabled}
      firstField={addressRef}
      onSubmit={submitFromDialog}
      onClose={() => showLinkDialog(false)}
    >
      {linkFields}
    </LinkClinicDialog>
  );
  const card = (link: PortalLinkSummary) => {
    const live = polling.live[link.id];
    // By the portal's clock, never this device's (#131).
    const left = isAwaitingApproval(link) ? timeLeft(live, polling.now) : null;
    // The latest check says the portal removed this device: neither a
    // retry nor a new request can work until it is connected again.
    const stoppedAtMs = stoppedAt(link);
    const stopped = stoppedAtMs !== undefined;
    const removed =
      link.clinicRemoved === true ||
      stopped ||
      (live?.kind === "failed" &&
        hasVaultErrorCode(live.error, "portal_device_removed"));
    // Each card has the same buttons and fields: each says whose clinic
    // it is for, by the card's heading, as its description.
    const whose = `portal-link-title-${link.id}`;
    return (
      <div className="portal-link" id={`portal-link-${link.id}`} key={link.id}>
        <h3 id={`portal-link-title-${link.id}`} tabIndex={-1}>
          {link.clinicName ?? link.portalBase}
        </h3>
        <p className="portal-address">{link.portalBase}</p>
        {/* Which of several cards for the same address this is: the device's name and the day it
            was linked (#160). Both are text: the name is what the patient typed. */}
        <p className="portal-device-line">
          {link.linkedAtMs
            ? t("portal.deviceLineLinked", {
                device: link.deviceName,
                date: formatDate(
                  new Date(link.linkedAtMs),
                  { dateStyle: "medium" },
                  getLocale(),
                ),
              })
            : t("portal.deviceLine", { device: link.deviceName })}
        </p>
        <p>{stateText(cardState(link, live))}</p>
        <RefusedDeliveries
          link={link}
          disabled={disabled}
          onTryAgain={
            readOnly || !bridge.forgetRefusedDeliveries
              ? undefined
              : () =>
                  check(
                    () => bridge.forgetRefusedDeliveries!(link.id),
                    () => setFocusAfterRetry(link.id),
                  )
          }
        />
        {left !== null && (
          <p>
            {left > STAFF_REQUEST_MS
              ? // A request staff may answer later in the day (contract v2, #144): no
                // minute countdown, but how long it stays open and that unlocking checks.
                t("portal.approvalStaffOpen", {
                  count: Math.round(left / 3_600_000),
                })
              : left > 0
                ? t("portal.approvalTimeLeft", {
                    count: Math.ceil(left / 60_000),
                  })
                : // A new request may start by the portal's clock;
                  // otherwise "checking" only while checks run.
                  link.approvalCanRestart
                  ? t("portal.approvalTimeOverRestart", {
                      button: t("portal.restartApproval"),
                    })
                  : t(
                      polling.checking?.has(link.id)
                        ? "portal.approvalTimeUp"
                        : "portal.approvalTimeOver",
                    )}
          </p>
        )}
        {polling.checking?.has(link.id) && <p>{t("portal.autoChecking")}</p>}
        {!readOnly &&
          isAwaitingApproval(link) &&
          ((polling.stopped && live?.kind !== "missing") ||
            (live?.kind === "failed" &&
              // Checking again cannot help a removed device.
              !hasVaultErrorCode(live.error, "portal_device_removed"))) && (
            <p>{t("portal.autoCheckStopped", { button: t("portal.check") })}</p>
          )}
        {!readOnly &&
          !removed &&
          !link.clinicApproved &&
          link.approvalStatus === "challenge_ready" &&
          link.approvalByCode &&
          !link.approvalCodeSubmitted &&
          !link.approvalCodeLocked &&
          bridge.submitApprovalCode && (
            <form
              className="native-inline-form portal-code-form"
              id={`portal-code-form-${link.id}`}
              noValidate
              onSubmit={(event) => submitCode(event, link)}
            >
              <label>
                {t("portal.codeLabel")}
                <input
                  id={`portal-code-${link.id}`}
                  className="portal-code-input"
                  type="text"
                  inputMode="numeric"
                  autoComplete="one-time-code"
                  autoCapitalize="none"
                  spellCheck={false}
                  maxLength={32}
                  value={approvalCodes[link.id] ?? ""}
                  aria-describedby={
                    codeIssues[link.id]
                      ? `portal-code-hint-${link.id} portal-code-issue-${link.id}`
                      : `portal-code-hint-${link.id}`
                  }
                  aria-invalid={codeIssues[link.id] ? true : undefined}
                  onChange={(event) => {
                    const value = event.target.value;
                    setApprovalCodes((codes) => ({
                      ...codes,
                      [link.id]: value,
                    }));
                    setCodeIssues((issues) => ({
                      ...issues,
                      [link.id]: "",
                    }));
                  }}
                  disabled={disabled}
                />
              </label>
              <p id={`portal-code-hint-${link.id}`}>{t("portal.codeHint")}</p>
              <button
                className="button"
                type="submit"
                disabled={disabled}
                aria-describedby={whose}
              >
                {t("portal.codeSubmit")}
              </button>
              <p id={`portal-code-issue-${link.id}`} aria-live="polite">
                {resolveText(codeIssues[link.id] ?? "")}
              </p>
            </form>
          )}
        <details
          className="portal-device-details"
          open={detailsOpen[link.id] ?? false}
          onToggle={(event) => {
            const open = event.currentTarget.open;
            setDetailsOpen((all) => ({ ...all, [link.id]: open }));
          }}
        >
          <summary>
            {t(
              detailsOpen[link.id]
                ? "portal.deviceDetailsHide"
                : "portal.deviceDetailsShow",
            )}
          </summary>
          {/* It asks staff to compare the fingerprint shown here. */}
          {!link.incomplete && !link.clinicApproved && (
            <p>{t("portal.compare")}</p>
          )}
          <label>
            {t("portal.deviceCode")}
            <input
              readOnly
              aria-describedby={whose}
              value={link.deviceKeyId}
              spellCheck={false}
              onFocus={(event) => event.currentTarget.select()}
              onClick={(event) => event.currentTarget.select()}
            />
          </label>
          <button
            className="button"
            type="button"
            disabled={disabled}
            aria-describedby={whose}
            onClick={() => {
              void navigator.clipboard
                ?.writeText(link.deviceKeyId)
                .then(() => setStatusLine({ text: message("portal.copied") }))
                .catch(() =>
                  setStatusLine({ text: message("portal.copyFailed") }),
                );
              if (!navigator.clipboard)
                setStatusLine({ text: message("portal.copyFailed") });
            }}
          >
            {t("portal.copy")}
          </button>
          <label>
            {t("portal.fingerprint")}
            <textarea
              readOnly
              aria-describedby={whose}
              value={link.deviceFingerprint}
              rows={4}
              spellCheck={false}
              onFocus={(event) => event.currentTarget.select()}
              onClick={(event) => event.currentTarget.select()}
            />
          </label>
        </details>
        {stoppedAtMs !== undefined && (
          <p>
            {t("portal.stopped", {
              date: new Date(stoppedAtMs).toLocaleDateString(),
            })}
          </p>
        )}
        {link.clinicRemoved && !stopped && <p>{t("portal.deviceRemoved")}</p>}
        {!readOnly &&
          link.hasDocuments &&
          link.noticesEnrolled &&
          !link.incomplete && (
            <p className="portal-remove-kept">{t("portal.removeNotices")}</p>
          )}
        {!readOnly &&
          bridge.stopCheckingPortalLink &&
          link.hasDocuments &&
          !link.noticesEnrolled &&
          !link.incomplete &&
          !removed && (
            <button
              id={`portal-stop-${link.id}`}
              className="button"
              type="button"
              aria-describedby={whose}
              disabled={disabled}
              onClick={() => setStopping(link)}
            >
              {t("portal.stopLink")}
            </button>
          )}
        {!readOnly &&
          bridge.removePortalLink &&
          (link.hasDocuments ? (
            <p className="portal-remove-kept">{t("portal.removeKept")}</p>
          ) : link.noticesEnrolled ? (
            <p className="portal-remove-kept">{t("portal.removeNotices")}</p>
          ) : (
            <button
              id={`portal-remove-${link.id}`}
              className="button"
              type="button"
              aria-describedby={whose}
              disabled={disabled}
              onClick={() => setRemoving(link)}
            >
              {t("portal.removeLink")}
            </button>
          ))}
        {!link.incomplete && !link.clinicApproved && (
          <>
            <button
              className="button"
              type="button"
              aria-describedby={whose}
              disabled={
                disabled ||
                removed ||
                terminal(link) ||
                !bridge.requestDeviceApproval
              }
              onClick={() => requestAction(link, bridge.requestDeviceApproval!)}
            >
              {t(
                link.approvalRequested
                  ? "portal.retryApproval"
                  : "portal.requestApproval",
              )}
            </button>
            {/* Offered once the request has ended; not while the portal's
                  clock still gives it time, whatever this device's says. */}
            {link.approvalCanRestart && !(left !== null && left > 0) && (
              <button
                className="button"
                type="button"
                aria-describedby={whose}
                disabled={disabled || removed || !bridge.restartDeviceApproval}
                onClick={() =>
                  requestAction(link, bridge.restartDeviceApproval!)
                }
              >
                {t("portal.restartApproval")}
              </button>
            )}
          </>
        )}
      </div>
    );
  };
  return (
    <section
      className="portal-documents"
      aria-labelledby="portal-title"
      ref={sectionRef}
    >
      {/* Focusable for the check after unlocking, which may disable the
          control that had focus (#128). */}
      <h2
        id="portal-title"
        tabIndex={-1}
        // Where focus waits while a link is made: it says what is happening.
        aria-describedby={linking || connecting ? "portal-status" : undefined}
      >
        {t("portal.title")}
      </h2>
      {!linked && <p className="section-intro">{t("portal.intro")}</p>}
      {!linked && <p>{t("portal.connectConsent")}</p>}
      {/* Consent to receive documents is implied by linking (Ben, 3 Dec 2026,
          pilot decision 3), so how to stop is said where the link is made and
          stays beside the clinics, whose rows hold the controls it names. */}
      <p className="portal-unlink-notice">{t("portal.unlinkNotice")}</p>
      <p>{t("portal.unlockCheckConsent")}</p>
      {!linked && (
        <form
          ref={panelFormRef}
          className="native-inline-form"
          onSubmit={submit}
        >
          {linkFields}
          <button className="button" type="submit" disabled={disabled}>
            {t("portal.link")}
          </button>
        </form>
      )}
      {workingLinks.map(card)}
      {linked && (
        <button
          ref={linkAnotherRef}
          className="button"
          type="button"
          aria-haspopup="dialog"
          disabled={disabled}
          onClick={() => showLinkDialog(true)}
        >
          {t("portal.linkAnother")}
        </button>
      )}
      {earlierLinks.length > 0 && (
        <>
          <button
            id="portal-earlier-toggle"
            className="button portal-earlier-toggle"
            type="button"
            aria-expanded={showEarlier}
            aria-controls="portal-earlier"
            onClick={() => setShowEarlier((open) => !open)}
          >
            {showEarlier
              ? t("portal.earlierHide")
              : t("portal.earlierShow", { count: earlierLinks.length })}
          </button>
          <div id="portal-earlier" hidden={!showEarlier}>
            {showEarlier && earlierLinks.map(card)}
            {showEarlier &&
              !readOnly &&
              bridge.removeIncompletePortalLinks &&
              incompleteCount > 0 && (
                <button
                  className="button"
                  type="button"
                  disabled={disabled}
                  onClick={() => setRemovingAll(true)}
                >
                  {t("portal.removeAll", { count: incompleteCount })}
                </button>
              )}
          </div>
        </>
      )}
      <p role="status" id="portal-status">
        {connecting ? (
          t("portal.connecting")
        ) : working ? (
          t("portal.working")
        ) : statusLine.heardOnly ? (
          <span className="sr-only">{statusLine.text}</span>
        ) : (
          statusLine.text
        )}
      </p>
      {showCheck && checkButton}
      {stopping && (
        <ConfirmDialog
          title={t("portal.stopTitle")}
          confirmLabel={t("portal.stopConfirm")}
          onCancel={() => {
            const id = stopping.id;
            setStopping(null);
            requestAnimationFrame(() =>
              (
                document.getElementById(`portal-stop-${id}`) ??
                document.getElementById(`portal-link-title-${id}`)
              )?.focus(),
            );
          }}
          onConfirm={() => stopChecking(stopping)}
        >
          {t("portal.stopBody", {
            clinic: stopping.clinicName ?? stopping.portalBase,
          })}
        </ConfirmDialog>
      )}
      {removingAll && (
        <ConfirmDialog
          title={t("portal.removeAllTitle")}
          confirmLabel={t("portal.removeAllConfirm")}
          danger
          onCancel={() => {
            setRemovingAll(false);
            requestAnimationFrame(() =>
              document.getElementById("portal-earlier-toggle")?.focus(),
            );
          }}
          onConfirm={removeAll}
        >
          {t("portal.removeAllBody", { count: incompleteCount })}
        </ConfirmDialog>
      )}
      {removing && (
        <ConfirmDialog
          title={t("portal.removeTitle")}
          confirmLabel={t("portal.removeConfirm")}
          danger
          onCancel={() => {
            const id = removing.id;
            setRemoving(null);
            // The dialog's opener is still there: focus goes back to the button that opened it.
            requestAnimationFrame(() =>
              (
                document.getElementById(`portal-remove-${id}`) ??
                document.getElementById(`portal-link-title-${id}`)
              )?.focus(),
            );
          }}
          onConfirm={() => remove(removing)}
        >
          {t("portal.removeBody", {
            clinic: removing.clinicName ?? removing.portalBase,
            device: removing.deviceName,
          })}
        </ConfirmDialog>
      )}
      {linkDialogShown &&
        (dialogHost
          ? createPortal(linkDialogShown, dialogHost)
          : linkDialogShown)}
      {offerNotices && (
        <NoticesAfterLink
          onClose={(wasShown) => {
            const linked = offerNotices;
            setOfferNotices(null);
            // Nothing was shown: the focus stays where the patient put it.
            if (!wasShown) return;
            // Then to the new clinic's heading, where the panel has one: the
            // control that made the link may be gone once a clinic is linked.
            requestAnimationFrame(() =>
              document.getElementById(`portal-link-title-${linked}`)?.focus(),
            );
          }}
        />
      )}
    </section>
  );
}
