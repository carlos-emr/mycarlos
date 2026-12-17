import carlosLogo from "../brand/carlos-logo.jpg";
import { cloudAiBuild } from "../cloudAi";
import { cloudAiNativeBridge } from "../cloudAiNative";
import { missingDetails } from "./PersonDetails";
import {
  useTextState,
  deferredText,
  useI18n,
  t as translateNow,
  message,
  joinText,
  UiError,
  type UiText,
  type MessageKey,
} from "../i18n";
import type {
  ArrivedWhileHidden,
  BackupSize,
  HiddenFolder,
  ImportPick,
  PatientProfile,
  PendingRecording,
  PersonDetails,
} from "../vault";
import { NotificationsPage } from "./NotificationsPage";
import { ClinicNewStrip } from "./ClinicNewStrip";
import { bellCountText } from "./notificationPages";
import { notificationCount } from "./notificationCount";
import { PersonSuggestion } from "./PersonSuggestion";
import { usePersonSuggestions } from "./usePersonSuggestions";
import { MenuButton, type MenuItem } from "./MenuButton";
import {
  LibraryAddActions,
  AddFileDialog,
  type AddFileChoice,
} from "./AddFileDialog";
import { LibrarySidebar } from "./LibrarySidebar";
import { personFolderName, topLevelName } from "./personFolderName";
import { sharedAddedText } from "./receivedNotice";
import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
} from "react";
import { Icon } from "../Icon";
import {
  isLockedError,
  isWrongPdfPassword,
  isCancelledError,
  isMissingVaultError,
  localDateText,
  namedDamage,
  vaultErrorMessage,
  type BoxKey,
  type SavedBackup,
  type VaultBridge,
  type VaultFolder,
  type VaultRecord,
  type VaultSnapshot,
} from "../vault";
import { RenameDialog, type RenameTarget } from "./RenameDialog";
import { HiddenDocuments } from "./HiddenDocuments";
import { AuditHistory } from "./AuditHistory";
import { UnlockPdfDialog } from "./UnlockPdfDialog";
import {
  RecoveryKeySetup,
  type OpeningRecoverySetup,
} from "./RecoveryKeySetup";
import { ProfileExportDialog, ProfileImportDialog } from "./ProfileHandover";
import { ConfirmDialog } from "./ConfirmDialog";
import { PreferencesSettings } from "./PreferencesSettings";
import { OpenSourceNotices } from "./OpenSourceNotices";
import { AiSettings } from "./AiSettings";
import { PortalDocuments } from "./PortalDocuments";
import { ClinicRequests } from "./send/ClinicRequests";
import type { PollApproval, PortalWaits } from "./useApprovalPolling";
import { SecuritySettings, speedTestShownByBuild } from "./SecuritySettings";
import { useEvaluationBuild } from "./buildType";
import { ArrivedWhileHiddenDialog } from "./HiddenPeople";
import { FileUnderDialog, fileUnderPlan } from "./FileUnder";
import { RecordDetails } from "./RecordDetails";
import { AndroidDocumentReader } from "./AndroidDocumentReader";
import { DocumentReader } from "./DocumentReader";
import { IphoneDocumentReader } from "./IphoneDocumentReader";
import { modelRunsHere, nativeLocalModel } from "../ai/localModel";
import type { ModelStatus } from "../ai/types";
import { AnonymizePreview } from "./AnonymizePreview";
import { AI_NOTICE_STORAGE_KEY, AiHelperNotice } from "./AiHelperNotice";
import { MoveTargetSelect, parseMoveTarget } from "./MoveTargetSelect";
import { CameraDialog } from "./CameraDialog";
import { PhotoViewer } from "./PhotoViewer";
import { RecordDialog, type RecordEnd } from "./RecordDialog";
import { AddVideoStatus, type AddVideoApi } from "./AddVideo";
import { importCanTakeVideo } from "./useAddVideo";
import { VideoViewer } from "./VideoViewer";
import { VideoHelp } from "./VideoHelp";
import { RecordingRecovery } from "./RecordingRecovery";
import { isNoSpace, videoRecordingAvailable } from "./video";
import { namedAsPdf, photoName } from "./photo";
import { BackupReminderNote, type BackupDevice } from "./BackupReminderNote";
import { outOfTimeMachine, useTimeMachineStatus } from "./TimeMachineSetting";
import {
  dayOf,
  dayStartMs,
  dueBackupReminder,
  SNOOZE_DAYS,
} from "./backupReminder";
import { LibraryItems } from "./LibraryItems";
import {
  NAME_INPUT_MAX_LENGTH,
  clinicsOf,
  nameTooLong,
  searchKey,
} from "./recordPresentation";
import { useVaultDragDrop, type DragItem } from "./useVaultDragDrop";
import { folderPath, folderSubtree, recordPath } from "./folderTree";
import { ANNOUNCE_DELAY_MS } from "./announce";
import { useLibraryFocus } from "./useLibraryFocus";
import { useSearchHintCut } from "./searchHint";
import { useMediaMatch } from "./smallWindow";
import type { UnfinishedRecoveryKey } from "./unfinishedRecoveryKey";
import {
  OLD_BACKUPS_EXPOSED,
  OLD_BACKUPS_KEEP,
  OLD_BACKUPS_ROUTINE,
  readOldBackupsGuide,
  rememberOldBackupsGuide,
  type OldBackupsGuide,
} from "./oldBackups";

type NativeSection =
  | "records"
  | "shared"
  | "hidden"
  | "history"
  | "security"
  | "preferences"
  | "notices"
  | "notifications"
  | "ai";
/** The phone's tabs. Records holds the people and Shared with me, as the
 * sidebar's top-level folders do on a computer (Ben, 21 Oct). */
const PHONE_TABS: ReadonlyArray<[NativeSection, MessageKey]> = [
  ["records", "interface.VaultLibrary.records"],
  ["security", "security.title"],
  ["preferences", "sidebar.preferences"],
];
/** Where the AI helper can run (a computer), its settings have a tab too, for
 * narrow windows, where the sidebar is hidden (#72). */
const AI_TAB: [NativeSection, MessageKey] = ["ai", "ai.preferences.title"];

/** The people a vault keeps records for: every profile but Shared with me's
 * (#61). */
const peopleOf = (snapshot: VaultSnapshot) =>
  snapshot.profiles.filter(
    (profile) => profile.id !== snapshot.sharedProfileId,
  );
type NativeView = "list" | "grid";
type NativeSort = "newest" | "name";
const SORT_CHOICES: ReadonlyArray<[NativeSort, MessageKey]> = [
  ["newest", "interface.VaultLibrary.newestFirst"],
  ["name", "interface.VaultLibrary.nameAZ"],
];

/** Where the reader is: a section, a person and a folder. Search results and
 * focus are kept per place, and opening a place asks for its heading (#121). */
const placeKey = (
  section: NativeSection,
  person: string,
  folderId: string | null,
) => `${section}:${person}:${folderId ?? ""}`;

export function VaultLibrary({
  bridge,
  snapshot,
  busy,
  notice,
  setNotice,
  run,
  portalBusy = false,
  runPortal = run,
  pollApproval,
  approvalWaits,
  setPortalNotice = setNotice,
  onPhotoNoticePending,
  refresh,
  onLock,
  onRequestLock,
  autoLockMinutes,
  onAutoLockMinutes,
  openingRecoverySetup = null,
  onOpeningRecoverySetupShown,
  onOfferClosed,
  onUnfinishedRecoveryKey,
  onUnfinishedHandover,
  canPrint = false,
  keyboardHints = true,
  computer = true,
  iphonePdfReader = false,
  sizesIn1024s = false,
  covered = false,
  cameraPlatform = null,
  addVideo,
  androidPdfReader = false,
  cameraAsking,
  holdMedia,
  sharedNew = 0,
  onSharedSeen,
  onSecurityEntry,
  onSetUpNewVault,
}: {
  bridge: VaultBridge;
  snapshot: VaultSnapshot;
  busy: boolean;
  notice: string;
  setNotice: (value: UiText) => void;
  /** Runs a vault operation; `boxes` names what was typed for it. */
  run: (operation: () => Promise<void>, boxes?: BoxKey[]) => Promise<void>;
  portalBusy?: boolean;
  runPortal?: (operation: () => Promise<void>) => Promise<void>;
  /** The clinic view's automatic approval status check (#131). */
  pollApproval?: PollApproval;
  /** The session's per-portal waits for those checks (#131). */
  approvalWaits?: PortalWaits;
  setPortalNotice?: (value: UiText) => void;
  /** Clinic results wait until a saved photo's delayed result is settled. */
  onPhotoNoticePending?: (pending: boolean) => void;
  /** Reloads the snapshot and resolves to it, so a caller can report the
   * state it produced rather than the state it hoped for. */
  /** Shows the vault as it is now: `known` if a command just returned it,
   * or as the native side says. */
  refresh: (known?: VaultSnapshot) => Promise<VaultSnapshot>;
  onLock: () => Promise<void>;
  onRequestLock?: () => void;
  autoLockMinutes: number;
  onAutoLockMinutes: (value: unknown) => void;
  /** What the library opens on, when it opens on the recovery key setup: a
   * new vault's key, to set up first, or the offer of one at unlock. */
  openingRecoverySetup?: OpeningRecoverySetup | null;
  onOpeningRecoverySetupShown?: () => void;
  /** The recovery key offer the library opened on at unlock has closed. */
  onOfferClosed?: () => void;
  /** Whether a recovery key setup has shown a key and not ended: a lock then
   * ends it, and the patient is told after the next unlock. */
  onUnfinishedRecoveryKey?: (unfinished: UnfinishedRecoveryKey | null) => void;
  /** A handover's key is shown and unused (true), or the handover ended (false). */
  onUnfinishedHandover?: (unfinished: boolean) => void;
  /** Whether this platform can print the recovery kit. */
  canPrint?: boolean;
  /** Whether to show keyboard-only instructions (Tab, Escape): false on
   * phones and tablets. */
  keyboardHints?: boolean;
  /** On a computer, not a phone: shared files come by being opened with
   * myCarlos there, not from another app's Share. */
  computer?: boolean;
  /** iOS alone can present the native, bridge-free WebKit PDF reader. */
  iphonePdfReader?: boolean;
  /** Whether this platform's file app counts sizes in 1024s (Windows). */
  sizesIn1024s?: boolean;
  /** A dialog of the app's own is over the library (the warning before the
   * automatic lock, #68): the library and any dialog in it are inert. */
  covered?: boolean;
  /** The platform the camera dialog runs on (a computer, or since D97 a
   * phone), or null where photos cannot be taken. */
  cameraPlatform?: string | null;
  /** Adding a video: its state lives above the library (VaultApp), so leaving the library mid-import
   * keeps the progress, the Cancel and the answer. */
  addVideo?: AddVideoApi;
  /** Android alone has a native PdfRenderer reader for stored PDFs (#358). */
  androidPdfReader?: boolean;
  /** On a phone: holds the lock on a hidden app while the system asks
   * whether myCarlos may use the camera (see CameraDialog). */
  cameraAsking?: <T>(question: Promise<T>) => Promise<T>;
  /** Holds the automatic lock while video is recording or playing (#359) and
   * returns how to let go. The recording dialog holds it only while it is
   * recording, not while paused; the player only while it is playing. */
  holdMedia?: () => () => void;
  /** Files added to Shared with me since the vault was unlocked, until the
   * patient opens it (#61). */
  sharedNew?: number;
  /** The patient opened Shared with me: its new files have been seen. */
  onSharedSeen?: () => void;
  /** Security opened (Connected clinics lives there): a chance to show arrivals. */
  onSecurityEntry?: () => Promise<void>;
  /** Several vaults (#357): opens the screen that sets up another vault, from Security. */
  onSetUpNewVault?: () => void;
}) {
  const { t } = useI18n();
  // An evaluation build's banner, or a release build's plain line (#728).
  const evaluationBuild = useEvaluationBuild();
  const [profileId, setProfileId] = useState(
    () => peopleOf(snapshot)[0]?.id ?? "",
  );
  const [section, setSection] = useState<NativeSection>("records");
  const sectionRef = useRef(section);
  sectionRef.current = section;
  const markerRetryPendingRef = useRef(false);
  const [retryingNewMarker, setRetryingNewMarker] = useState(false);
  // Whether the app's build has the passphrase speed test (#579): its answer when it can be asked
  // (the Security row stays hidden until it says yes, and for a release build always), the build
  // flags of a browser run when there is no app to ask.
  const [speedTestInBuild, setSpeedTestInBuild] = useState<boolean>(() =>
    bridge.speedTestInBuild ? false : speedTestShownByBuild(),
  );
  useEffect(() => {
    if (!bridge.speedTestInBuild) return;
    let live = true;
    bridge
      .speedTestInBuild()
      .then((answer) => {
        if (live) setSpeedTestInBuild(answer ?? speedTestShownByBuild());
      })
      .catch(() => {
        // Not told: the row stays hidden.
      });
    return () => {
      live = false;
    };
  }, [bridge]);
  useEffect(() => {
    if (section === "security") void onSecurityEntry?.();
  }, [section, onSecurityEntry]);
  // Keep Security’s Hidden entry scoped to the location it was opened from,
  // including Shared; returning from Hidden must retain that location.
  const [hiddenProfileId, setHiddenProfileId] = useState<string | null>(null);
  const [returnFocusToHidden, setReturnFocusToHidden] = useState(false);
  const [returnFocusToHistory, setReturnFocusToHistory] = useState(false);
  // The steps for older backups after a key whose kit may have been lost or
  // seen was replaced: kept across locks, until the patient says done.
  const [oldBackupsGuide, setOldBackupsGuideState] =
    useState<OldBackupsGuide | null>(readOldBackupsGuide);
  const setOldBackupsGuide = (guide: OldBackupsGuide | null) => {
    rememberOldBackupsGuide(guide);
    setOldBackupsGuideState(guide);
  };
  // Gone once the vault locks: what a reply that comes later would show is
  // then not seen.
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);
  const [currentFolderId, setCurrentFolderId] = useState<string | null>(null);
  const [folderToHide, setFolderToHide] = useState<VaultFolder | null>(null);
  const [query, setQuery] = useState("");
  // Only a change made in the search box requests an announcement. Folder
  // and person changes also clear the query, but must not announce that reset.
  const [searchRequest, setSearchRequest] = useState<{
    query: string;
    location: string;
  } | null>(null);
  const [searchAnnouncement, setSearchAnnouncement] = useState("");
  const announcedSearchRef = useRef(searchRequest);
  const [view, setView] = useState<NativeView>("list");
  const [sort, setSort] = useState<NativeSort>("newest");
  // "Show them" on the New strip: the person's new documents only, wherever they are filed.
  const [showNewOnly, setShowNewOnly] = useState(false);
  // The clinic filter (#88): the id of one clinic ("" for all) and the place it was chosen in.
  const [clinicFilter, setClinicFilter] = useState({ place: "", id: "" });
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [moveFolderId, setMoveFolderId] = useState("");
  // Where the selected documents in Shared with me go: "<person>|<folder>".
  const [sharedTarget, setSharedTarget] = useState("");
  const [activeRecordId, setActiveRecordId] = useState<string | null>(null);
  const activeRecordIdRef = useRef(activeRecordId);
  activeRecordIdRef.current = activeRecordId;
  // The document open in the reader, if any.
  const [readerRecordId, setReaderRecordId] = useState<string | null>(null);
  const [readerCopyRecordId, setReaderCopyRecordId] = useState<string | null>(
    null,
  );
  useEffect(() => setReaderCopyRecordId(null), [readerRecordId]);
  // Whether the reader opens on the clinic's reading aid (under its notice) rather than the original.
  const [readerShowsAid, setReaderShowsAid] = useState(false);
  // The AI helper (#72): on a computer only, as the reader's text is.
  const localModel = useMemo(() => nativeLocalModel(bridge), [bridge]);
  const [aiStatus, setAiStatus] = useState<ModelStatus | null>(null);
  useEffect(() => {
    if (section !== "ai" || !computer) return;
    let current = true;
    localModel.status().then(
      (found) => current && setAiStatus(found),
      () => current && setAiStatus({ state: "notInstalled" }),
    );
    return () => {
      current = false;
    };
  }, [computer, localModel, section]);
  // The AI helper's preview (#72): open for one document at a time.
  const [anonymizeRecordId, setAnonymizeRecordId] = useState<string | null>(
    null,
  );
  // Each screen that reads a document's whole text names its reads, so that
  // closing one (the reader's Summary) never stops the other's (the
  // preview's): a new id each time the preview or the reader opens. While
  // neither is open the id is "", and nothing reads or cancels with it: both
  // uses below are inside the open preview or reader.
  const previewReadId = useMemo(
    () => (anonymizeRecordId ? crypto.randomUUID() : ""),
    [anonymizeRecordId],
  );
  const readerReadId = useMemo(
    () => (readerRecordId ? crypto.randomUUID() : ""),
    [readerRecordId],
  );
  // The notice about the AI helper: before the first export of this
  // unlocked session (then the preview opens for `before`), before the first
  // Summary or Explain with a model (then `then` opens it), or from Security.
  // `onThisDevice`: the model can run here, so the notice says what it does.
  const [aiNotice, setAiNotice] = useState<{
    before: string | null;
    then?: () => void;
    onThisDevice: boolean;
    wasSkippingLocalNotice?: boolean;
  } | null>(null);
  // Which notice was seen this session: "device" when it said what the AI
  // on this computer does, "share" when it gave only the export's text.
  const [aiNoticeSeen, setAiNoticeSeen] = useState<"share" | "device" | null>(
    null,
  );
  const [skipLocalAiNotice, setSkipLocalAiNotice] = useState(() => {
    try {
      return window.localStorage.getItem(AI_NOTICE_STORAGE_KEY) === "1";
    } catch {
      return false;
    }
  });
  const changeLocalAiNotice = (skip: boolean) => {
    setSkipLocalAiNotice(skip);
    try {
      if (skip) window.localStorage.setItem(AI_NOTICE_STORAGE_KEY, "1");
      else window.localStorage.removeItem(AI_NOTICE_STORAGE_KEY);
    } catch {
      // Storage can be unavailable. Apply the choice for this session.
    }
  };
  const openAiNotice = (next: { before: string | null; then?: () => void }) =>
    void localModel.status().then(
      (status) =>
        mountedRef.current &&
        setAiNotice({
          ...next,
          onThisDevice: modelRunsHere(status),
          wasSkippingLocalNotice: skipLocalAiNotice,
        }),
      () =>
        mountedRef.current &&
        setAiNotice({
          ...next,
          onThisDevice: false,
          wasSkippingLocalNotice: skipLocalAiNotice,
        }),
    );
  // Before the reader's Summary or Explain: the notice comes first, once a
  // session, when there is a model to use. With none, nothing can reach one:
  // the panel says so at once.
  const beforeFirstAiUse = (open: () => void) => {
    // The export's text alone (a status that could not be read then) does
    // not count: the device's text still comes first.
    if (skipLocalAiNotice || aiNoticeSeen === "device") {
      open();
      return;
    }
    void localModel.status().then(
      (status) => {
        if (!mountedRef.current) return;
        if (status.state === "installed")
          setAiNotice({ before: null, then: open, onThisDevice: true });
        else open();
      },
      () => mountedRef.current && open(),
    );
  };
  const [renameTarget, setRenameTarget] = useState<RenameTarget | null>(null);
  const [addFileOpen, setAddFileOpen] = useState(false);
  const [cameraOpen, setCameraOpen] = useState(false);
  // Video (#359): the recording dialog, the "Why?" help, the player, and the
  // recordings a crash or a lock left to ask about.
  const [recordOpen, setRecordOpen] = useState(false);
  const [whyNoVideoOpen, setWhyNoVideoOpen] = useState(false);
  const [videoRecordId, setVideoRecordId] = useState<string | null>(null);
  const [shownVideo, setShownVideo] = useState<{
    recordId: string;
    token: string;
    url: string;
  } | null>(null);
  const [pendingRecordings, setPendingRecordings] = useState<
    PendingRecording[]
  >([]);
  const videoUiOpen =
    recordOpen ||
    whyNoVideoOpen ||
    shownVideo !== null ||
    pendingRecordings.length > 0;
  const videoRecording = useMemo(() => videoRecordingAvailable(), []);
  const videoRequestRef = useRef<symbol | null>(null);
  const playingReleaseRef = useRef<(() => void) | null>(null);
  // Security's profile dialogs (Ben, 29 Oct): drawn in this host, beside the
  // other dialogs, and the page behind them is inert.
  const [profileDialogHost, setProfileDialogHost] =
    useState<HTMLElement | null>(null);
  const [profileDialogOpen, setProfileDialogOpen] = useState(false);
  // "Link another clinic" in Security (#145): its dialog is drawn in this
  // host, beside the other dialogs, and the page behind it is inert.
  const [clinicDialogHost, setClinicDialogHost] = useState<HTMLElement | null>(
    null,
  );
  const [clinicDialogOpen, setClinicDialogOpen] = useState(false);
  // The open document, when its file is a photo, and the photo while it is
  // shown: it is fetched for the photo view and dropped when that closes.
  const [photoRecordId, setPhotoRecordId] = useState<string | null>(null);
  const [shownPhoto, setShownPhoto] = useState<{
    recordId: string;
    url: string;
  } | null>(null);
  const photoRequestRef = useRef<symbol | null>(null);
  // The result of a dialog's action (a rename, a recovery key), given once the
  // dialog has closed (see the effect below), and the document whose details
  // it was started from, if any.
  const [dialogResult, setDialogResult] = useState<{
    message: UiText;
    recordId: string | null;
    photoProfileId?: string;
  } | null>(null);
  const photoNoticePendingRef = useRef(false);
  const photoNoticeCallbackRef = useRef(onPhotoNoticePending);
  photoNoticeCallbackRef.current = onPhotoNoticePending;
  const releasePhotoNotice = () => {
    if (!photoNoticePendingRef.current) return;
    photoNoticePendingRef.current = false;
    photoNoticeCallbackRef.current?.(false);
  };
  useEffect(
    () => () => {
      // An ended library cannot keep a clinic result reserved for its photo.
      if (photoNoticePendingRef.current) {
        photoNoticePendingRef.current = false;
        photoNoticeCallbackRef.current?.(false);
      }
    },
    [],
  );
  // Bound to one record so a stale prompt can never apply to a different document.
  const [confirmation, setConfirmation] = useState<{
    action: "export";
    recordId: string;
  } | null>(null);
  const [confirmHideDamaged, setConfirmHideDamaged] = useState(false);
  // The person the head's "…" menu is asking to hide (the same question Security asks), and the
  // help panel under the search (what the two instruction lines said, and the folder move that
  // needs no mouse).
  const [hidePersonAsk, setHidePersonAsk] = useState<PatientProfile | null>(
    null,
  );
  const [showHelp, setShowHelp] = useState(false);
  const helpPanelId = useId();
  // Setting up a recovery key. A vault just created starts with its key, which
  // must be set up before the library can be used. A vault unlocked without
  // one is offered a key, which can be left for later: the setup opens on the
  // step that asks, with no key made yet.
  const [recoverySetup, setRecoverySetup] = useState<{
    initialKey?: string;
    required: boolean;
    offered?: boolean;
    detailsNotSaved?: boolean;
  } | null>(() =>
    !openingRecoverySetup
      ? null
      : openingRecoverySetup.vault === "created"
        ? {
            initialKey: openingRecoverySetup.key,
            required: true,
            ...(openingRecoverySetup.detailsNotSaved && {
              detailsNotSaved: true,
            }),
          }
        : { required: false, offered: true },
  );
  useEffect(() => {
    if (openingRecoverySetup) onOpeningRecoverySetupShown?.();
    // Only the key the library opened with.
  }, []);
  const [showFolderForm, setShowFolderForm] = useState(false);
  const [folderName, setFolderName] = useState("");
  const [folderToMoveId, setFolderToMoveId] = useState("");
  const [folderDestinationId, setFolderDestinationId] = useState("");
  // "Move folder…" in the head's menu opens the help panel's keyboard move with this folder
  // chosen, then puts the focus on its destination (the next decision).
  const [focusFolderMove, setFocusFolderMove] = useState(false);
  const folderDestinationRef = useRef<HTMLSelectElement>(null);
  useEffect(() => {
    if (!focusFolderMove || !showHelp) return;
    folderDestinationRef.current?.focus();
    setFocusFolderMove(false);
  }, [focusFolderMove, showHelp]);
  // Shared with me is a reserved profile, shown as a folder (#61): with one
  // person, inside their records; with several, outside everyone's.
  const people = useMemo(() => peopleOf(snapshot), [snapshot]);
  // Handing a person's records over, or adding one from a file (#360).
  const [handover, setHandover] = useState<"export" | "import" | null>(null);
  // A clinic document being filed under a person the patient chooses (#340).
  const [fileUnderId, setFileUnderId] = useState<string | null>(null);
  // Documents that came in a handover file stand on what the file says until a link of this
  // vault to the same clinic holds its signing key (#360): say when that happens.
  const claimedIds = useRef<Set<string> | null>(null);
  useEffect(() => {
    const claimed = new Set(
      snapshot.records
        .filter((record) => record.fileSaysCheckedAtMs !== undefined)
        .map((record) => record.id),
    );
    const before = claimedIds.current;
    claimedIds.current = claimed;
    if (!before) return;
    const perClinic = new Map<string, number>();
    for (const record of snapshot.records)
      if (before.has(record.id) && record.verifiedClinicName)
        perClinic.set(
          record.verifiedClinicName,
          (perClinic.get(record.verifiedClinicName) ?? 0) + 1,
        );
    if (perClinic.size === 0) return;
    setNoticeRef.current(
      deferredText(() =>
        [...perClinic]
          .map(([clinic, count]) =>
            translateNow("handover.nowVerified", { clinic, count }),
          )
          .join(" "),
      ),
    );
  }, [snapshot.records]);
  // A hidden person whose records are being handed over: the dialog offers only them.
  const [handoverHidden, setHandoverHidden] = useState<PatientProfile | null>(
    null,
  );
  // Documents that arrived for a person while they were hidden, offered back once they are
  // restored (#360, section 8.6).
  const [arrivedFor, setArrivedFor] = useState<{
    profileId: string;
    name: string;
    arrived: ArrivedWhileHidden[];
  } | null>(null);
  const [detailsFor, setDetailsFor] = useState<{ profileId: string } | null>(
    null,
  );
  // The reminder's Edit details opens that person's dialog once. Security
  // mounts again on each visit, so leaving it forgets the request: a later
  // visit (Back from Audit history, say) does not open the dialog again.
  useEffect(() => {
    if (section !== "security") setDetailsFor(null);
  }, [section]);
  // People whose reminder was put off until the vault next opens.
  const [detailsNotNow, setDetailsNotNow] = useState<string[]>([]);
  // "Make an encrypted backup" on the backup reminder opens Security with the Save backup
  // button focused, once; leaving Security forgets the request.
  const [focusBackup, setFocusBackup] = useState(false);
  useEffect(() => {
    if (section !== "security") setFocusBackup(false);
  }, [section]);
  const sharedProfileId = snapshot.sharedProfileId;
  // Everything the people hold, for the sidebar's tree: not Shared with me's.
  const peopleFolders = useMemo(
    () =>
      snapshot.folders.filter((folder) => folder.profileId !== sharedProfileId),
    [snapshot.folders, sharedProfileId],
  );
  const peopleRecords = useMemo(
    () =>
      snapshot.records.filter(
        (record) => record.profileId !== sharedProfileId && !record.hidden,
      ),
    [snapshot.records, sharedProfileId],
  );
  const inShared = section === "shared";
  // #723: where the text is large for the width, Shared with me's search hint would be cut off
  // inside the box, so its words go above the box, where they can wrap. In em, so the reader's
  // text size counts.
  const narrowForHint = useMediaMatch("(max-width: 22em)");
  const profile =
    people.find((candidate) => candidate.id === profileId) ?? people[0];
  const folders = useMemo(
    () => snapshot.folders.filter((folder) => folder.profileId === profileId),
    [snapshot.folders, profileId],
  );
  // The documents where the patient is: a person's, or Shared with me's.
  const locationProfileId = inShared ? sharedProfileId : profileId;
  const hiddenLocationProfileId =
    section === "hidden" || section === "security"
      ? (hiddenProfileId ?? profileId)
      : locationProfileId;
  // Conceal immediately while the app confirms the native lock. A cancelled
  // history read can be the first sign that the native idle backstop ran.
  // The parent only claims the vault is locked after native confirmation.
  const lockAndConceal = async () => {
    if (onRequestLock) onRequestLock();
    else await onLock();
  };
  const openSecurity = () => {
    // A persistent navigation button keeps focus when it opens Security.
    setReturnFocusToHidden(false);
    setReturnFocusToHistory(false);
    if (
      section !== "security" &&
      section !== "hidden" &&
      section !== "history"
    ) {
      setHiddenProfileId(locationProfileId ?? profileId);
    }
    setSection("security");
  };
  const backToSecurity = () => {
    // The Back button disappears, so return to the Hidden entry it came from.
    setReturnFocusToHidden(true);
    setReturnFocusToHistory(false);
    setSection("security");
  };
  const backFromHistoryToSecurity = () => {
    setReturnFocusToHidden(false);
    setReturnFocusToHistory(true);
    setSection("security");
  };
  const hiddenScope = people.find(
    (person) => person.id === hiddenLocationProfileId,
  );
  const hiddenScopeName =
    hiddenLocationProfileId === sharedProfileId
      ? translateNow("interface.LibrarySidebar.sharedWithMe")
      : hiddenScope
        ? personFolderName(hiddenScope, people)
        : translateNow("sidebar.myRecords");
  const newMarkerUnavailable = snapshot.newMarkerAvailable === false;
  const records = useMemo(
    () =>
      snapshot.records
        .filter(
          (record) => record.profileId === locationProfileId && !record.hidden,
        )
        .map((record) =>
          newMarkerUnavailable && record.isNew === true
            ? { ...record, isNew: false }
            : record,
        ),
    [snapshot.records, locationProfileId, newMarkerUnavailable],
  );
  // Clinic documents the patient has not looked at yet on this device (the New marker). Counted
  // across every person they can see, never named.
  const newRecords = useMemo(
    () =>
      newMarkerUnavailable
        ? []
        : snapshot.records.filter(
            (record) => record.isNew === true && !record.hidden,
          ),
    [snapshot.records, newMarkerUnavailable],
  );
  const newCount = newRecords.length;
  const newClinics = useMemo(
    () =>
      new Set(
        newRecords.map((record) =>
          record.clinicId === undefined
            ? "document:" + record.id
            : "clinic:" + record.clinicId,
        ),
      ).size,
    [newRecords],
  );
  const hiddenRecords = useMemo(
    () =>
      snapshot.records.filter(
        (record) =>
          record.profileId === hiddenLocationProfileId && record.hidden,
      ),
    [snapshot.records, hiddenLocationProfileId],
  );
  // The folders hidden in the same place the Hidden screen is about (#574): listed with the hidden
  // documents, each with where it was.
  const hiddenFoldersHere = useMemo(
    () =>
      (snapshot.hiddenFolders ?? []).filter(
        (folder) => folder.profileId === hiddenLocationProfileId,
      ),
    [snapshot.hiddenFolders, hiddenLocationProfileId],
  );
  const hiddenFolderLocation = (folder: HiddenFolder) =>
    folderPath(
      new Map(snapshot.folders.map((visible) => [visible.id, visible])),
      folder.parentId,
      hiddenScopeName,
    );
  // Where a document can go: each person's records and folders.
  const moveTargets = useMemo(
    () =>
      people.map((person) => ({
        profileId: person.id,
        name: person.displayName,
        folders: snapshot.folders
          .filter((folder) => folder.profileId === person.id)
          .sort((left, right) => left.name.localeCompare(right.name)),
      })),
    [people, snapshot.folders],
  );
  const currentFolder =
    folders.find((folder) => folder.id === currentFolderId) ?? null;
  const folderById = useMemo(
    () => new Map(folders.map((folder) => [folder.id, folder])),
    [folders],
  );
  const folderNameById = useMemo(
    () => new Map(folders.map((folder) => [folder.id, folder.name])),
    [folders],
  );
  const normalizedQuery = searchKey(query.trim());
  // The clinics the documents in view came from, one entry per clinic id (#88). Two clinics with
  // the same name are told apart by a number, in id order.
  const clinicChoices = useMemo(() => clinicsOf(records), [records]);
  // The chosen clinic counts only where it was chosen (this person or Shared with me), and only
  // while it still has a document there: otherwise the list is shown whole, and coming back to
  // the place does not bring the choice back by itself.
  const clinicPlace = `${inShared ? "shared" : "person"}:${locationProfileId ?? ""}`;
  const activeClinicId =
    clinicFilter.place === clinicPlace &&
    clinicChoices.some((choice) => choice.id === clinicFilter.id)
      ? clinicFilter.id
      : "";
  useEffect(() => {
    setClinicFilter((current) =>
      current.place === clinicPlace ? current : { place: clinicPlace, id: "" },
    );
  }, [clinicPlace]);
  // A search, or a clinic chosen in the filter, covers the open folder and every folder beneath
  // it; from the top level (null), the whole profile. Without either, only what is directly in
  // the open folder is shown.
  const searchScope = useMemo(
    () =>
      !inShared && (normalizedQuery || activeClinicId) && currentFolderId
        ? folderSubtree(folders, currentFolderId)
        : null,
    [activeClinicId, currentFolderId, folders, inShared, normalizedQuery],
  );
  const visibleFolders = useMemo(
    () =>
      // No folder rows while a clinic is chosen without a search: the list is that clinic's
      // documents wherever they are filed.
      (inShared || showNewOnly || (activeClinicId && !normalizedQuery)
        ? []
        : folders
      )
        .filter((folder) =>
          normalizedQuery
            ? folder.id !== currentFolderId &&
              (!searchScope || searchScope.has(folder.id)) &&
              searchKey(folder.name).includes(normalizedQuery)
            : folder.parentId === currentFolderId,
        )
        .sort(
          (left, right) =>
            left.name.localeCompare(right.name) ||
            folderPath(folderById, left.parentId).localeCompare(
              folderPath(folderById, right.parentId),
            ),
        ),
    [
      activeClinicId,
      currentFolderId,
      folderById,
      folders,
      inShared,
      showNewOnly,
      normalizedQuery,
      searchScope,
    ],
  );
  // One entry per document, however many folders it is filed in.
  const visibleRecords = useMemo(() => {
    const matching = records.filter((record) => {
      if (activeClinicId && record.clinicId !== activeClinicId) return false;
      // "Show them": the person's new documents, wherever they are filed.
      if (showNewOnly)
        return (
          record.isNew === true &&
          (!normalizedQuery ||
            searchKey(record.displayName).includes(normalizedQuery))
        );
      const inScope =
        !searchScope || record.folderIds.some((id) => searchScope.has(id));
      if (normalizedQuery)
        return (
          inScope &&
          (searchKey(record.displayName).includes(normalizedQuery) ||
            (record.clinicName !== undefined &&
              searchKey(record.clinicName).includes(normalizedQuery)))
        );
      // A clinic chosen without a search shows all of that clinic's documents in this place,
      // whichever folder holds them.
      if (activeClinicId) return inScope;
      return currentFolderId
        ? record.folderIds.includes(currentFolderId)
        : record.folderIds.length === 0;
    });
    return matching.sort((left, right) =>
      sort === "name"
        ? left.displayName.localeCompare(right.displayName)
        : right.importedAtMs - left.importedAtMs,
    );
  }, [
    activeClinicId,
    currentFolderId,
    normalizedQuery,
    records,
    searchScope,
    showNewOnly,
    sort,
  ]);
  const visibleIds = useMemo(
    () => new Set(visibleRecords.map((record) => record.id)),
    [visibleRecords],
  );
  // Keep bulk actions and drag-and-drop scoped to the displayed documents,
  // including when a clinic filter or an updated snapshot hides selected rows.
  useLayoutEffect(() => {
    setSelectedIds((current) => {
      if (!current.length) return current;
      const remaining = current.filter((id) => visibleIds.has(id));
      return remaining.length === current.length ? current : remaining;
    });
  }, [visibleIds]);
  const selectedRecords = records.filter((record) =>
    selectedIds.includes(record.id),
  );
  const activeRecord =
    records.find((record) => record.id === activeRecordId) ?? null;
  const readerRecord =
    records.find((record) => record.id === readerRecordId) ?? null;
  useEffect(() => {
    if (readerRecordId && !readerRecord) setReaderRecordId(null);
  }, [readerRecordId, readerRecord]);
  const confirmationRecord = confirmation
    ? records.find(
        (record) => record.id === confirmation.recordId && record.available,
      )
    : undefined;
  useEffect(() => {
    if (confirmation && !confirmationRecord) setConfirmation(null);
  }, [confirmation, confirmationRecord]);
  const anonymizeRecord =
    records.find((record) => record.id === anonymizeRecordId) ?? null;
  const pendingAction =
    activeRecord && confirmation?.recordId === activeRecord.id
      ? confirmation.action
      : null;
  const readOnly = snapshot.recovery !== null;
  // A person whose full name and birth date wait to be added (#234): the open
  // person first. Not where details cannot be edited (recovery mode).
  const detailsReminder =
    readOnly || !bridge.updateProfileDetails
      ? undefined
      : (people.find(
          (person) =>
            person.id === profileId &&
            missingDetails(person) &&
            !detailsNotNow.includes(person.id),
        ) ??
        people.find(
          (person) =>
            missingDetails(person) && !detailsNotNow.includes(person.id),
        ));
  // What the backup reminder remembers comes with the snapshot, from the native side (days only),
  // so another vault or slot, a restore or a backup made anywhere changes it at once.
  const backupReminder = readOnly
    ? null
    : dueBackupReminder(
        snapshot.records.map((record) => record.importedAtMs),
        snapshot.backupReminder ?? {},
        Date.now(),
      );
  // A Mac's Time Machine choice (#696), asked only while a reminder is due on a computer: while
  // the vault is out of Time Machine (the choice is off, or on but including it failed), the
  // reminder says so more firmly.
  const timeMachine = useTimeMachineStatus(
    backupReminder !== null &&
      cameraPlatform !== "ios" &&
      cameraPlatform !== "android",
  );
  // The recovery key is one more thing that waits (the warning used to sit above the list).
  const recoveryKeyMissing = !readOnly && !snapshot.recoveryKeySetAtMs;
  // The number on the Notifications bell: the reminders plus the new clinic documents.
  const waitingCount = notificationCount({
    detailsReminder: detailsReminder !== undefined,
    backupReminder: backupReminder !== null,
    recoveryKeyMissing,
    newDocuments: newCount,
  });
  const backupDevice: BackupDevice =
    cameraPlatform === "ios"
      ? "ios"
      : cameraPlatform === "android"
        ? "android"
        : outOfTimeMachine(timeMachine)
          ? "mac"
          : "computer";
  const sharedRecords = useMemo(
    () =>
      snapshot.records.filter(
        (r) => r.profileId === sharedProfileId && !r.hidden,
      ),
    [snapshot.records, sharedProfileId],
  );
  const suggestions = usePersonSuggestions(
    bridge,
    sharedRecords,
    people,
    busy ||
      readOnly ||
      !inShared ||
      (view === "grid" && !activeRecordId) ||
      Boolean(readerRecordId),
  );
  const searchLocation = placeKey(section, profileId, currentFolderId);
  const searchBlocked = Boolean(
    covered ||
      busy ||
      activeRecord ||
      readerRecordId ||
      shownPhoto ||
      renameTarget ||
      addFileOpen ||
      cameraOpen ||
      videoUiOpen ||
      folderToHide ||
      confirmHideDamaged ||
      hidePersonAsk ||
      recoverySetup ||
      (section !== "records" && !inShared),
  );
  useEffect(() => {
    // Empty the existing live region while typing so even another search
    // with the same result count produces a fresh, atomic announcement.
    setSearchAnnouncement("");
    if (!searchRequest) return;
    if (
      searchBlocked ||
      searchRequest.location !== searchLocation ||
      searchRequest.query !== query
    ) {
      setSearchRequest(null);
      return;
    }
    // Once clearing has been announced, later imports must not repeat it.
    if (!normalizedQuery && announcedSearchRef.current === searchRequest)
      return;
    const timer = window.setTimeout(() => {
      announcedSearchRef.current = searchRequest;
      setSearchAnnouncement(
        normalizedQuery && !visibleFolders.length && !visibleRecords.length
          ? t("library.noMatch.title")
          : t(
              normalizedQuery
                ? "library.search.results"
                : "library.search.cleared",
              {
                folders: visibleFolders.length,
                documents: visibleRecords.length,
              },
            ),
      );
    }, 500);
    return () => window.clearTimeout(timer);
  }, [
    query,
    normalizedQuery,
    searchRequest,
    searchLocation,
    searchBlocked,
    visibleFolders.length,
    visibleRecords.length,
    t,
  ]);

  useEffect(() => {
    if (profile && profile.id !== profileId) setProfileId(profile.id);
  }, [profile, profileId]);

  // A document whose file is a JPEG can be viewed as a photo. The vault
  // decides from the file's first bytes, whatever its name, so it is asked
  // when the document's details open (it reads only those bytes); a PDF is
  // not asked about. The photo itself is fetched only for the photo view.
  const photoCandidate =
    activeRecord?.available && !namedAsPdf(activeRecord.displayName)
      ? activeRecord.id
      : null;
  useEffect(() => {
    // Closing/reopening details starts a new selection session, even for the
    // same record. An older native read no longer owns its photo view.
    photoRequestRef.current = null;
    setPhotoRecordId(null);
    setShownPhoto(null);
    if (!photoCandidate) return;
    let current = true;
    bridge.isPhoto(photoCandidate).then(
      (photo) => {
        if (current && photo) setPhotoRecordId(photoCandidate);
      },
      // No longer readable: the details say what they can.
      () => undefined,
    );
    return () => {
      current = false;
      photoRequestRef.current = null;
    };
  }, [bridge, photoCandidate]);
  // A document whose file is an MP4 can be played (#359). Asked like the photo:
  // the vault decides from the file's first bytes, whatever the name says.
  const videoCandidate =
    activeRecord?.available &&
    !namedAsPdf(activeRecord.displayName) &&
    typeof bridge.isVideo === "function"
      ? activeRecord.id
      : null;
  useEffect(() => {
    videoRequestRef.current = null;
    setVideoRecordId(null);
    if (!videoCandidate) return;
    let current = true;
    bridge.isVideo(videoCandidate).then(
      (video) => {
        if (current && video) setVideoRecordId(videoCandidate);
      },
      () => undefined,
    );
    return () => {
      current = false;
      videoRequestRef.current = null;
    };
  }, [bridge, videoCandidate]);
  // Recordings a crash or a lock left unfinished are asked about once the
  // library is up, each unlock. One a lock parked is saved, and the patient is
  // told; one a crash cut short is asked about: Keep (the default) or Delete.
  const keepParkedRef = useRef<(parked: PendingRecording[]) => Promise<void>>(
    async () => undefined,
  );
  useEffect(() => {
    if (typeof bridge.videoPending !== "function") return;
    let current = true;
    bridge.videoPending().then(
      (pending) => {
        if (!current) return;
        setPendingRecordings(pending.recordings.filter((r) => !r.parked));
        const parked = pending.recordings.filter((r) => r.parked);
        if (parked.length > 0) void keepParkedRef.current(parked);
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [bridge]);
  // The player lets go of the lock when it closes, and the vault's lock closes
  // it: whichever comes first.
  useEffect(
    () => () => {
      playingReleaseRef.current?.();
      playingReleaseRef.current = null;
    },
    [],
  );
  // A PDF that may be locked with a password can be unlocked from its details
  // (#54). The vault scans the file's PDF names only, when the details open.
  const lockedCandidate =
    activeRecord?.available && namedAsPdf(activeRecord.displayName)
      ? activeRecord.id
      : null;
  const [lockedPdfId, setLockedPdfId] = useState<string | null>(null);
  useEffect(() => {
    setLockedPdfId(null);
    if (!lockedCandidate) return;
    let current = true;
    bridge.isLockedPdf(lockedCandidate).then(
      (locked) => {
        if (current && locked) setLockedPdfId(lockedCandidate);
      },
      // No longer readable: the details say what they can.
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [bridge, lockedCandidate]);
  // The password dialog stays open after a wrong password, and says so.
  const [unlocking, setUnlocking] = useState<{
    recordId: string;
    name: string;
    wrongTries: number;
  } | null>(null);
  const unlockPdf = (password: string) => {
    if (!unlocking) return;
    const { recordId } = unlocking;
    void run(async () => {
      try {
        const unlocked = await bridge.unlockPdf(recordId, password);
        setUnlocking(null);
        await refresh();
        // The details show the copy, which opens without the password.
        setActiveRecordId(unlocked.recordId);
        setNotice(
          deferredText(() =>
            translateNow("interface.notice.pdfUnlocked", {
              name: unlocked.originalName,
            }),
          ),
        );
      } catch (failure) {
        if (isWrongPdfPassword(failure)) {
          setUnlocking(
            (current) =>
              current && { ...current, wrongTries: current.wrongTries + 1 },
          );
          return;
        }
        setUnlocking(null);
        throw failure;
      }
    });
  };
  const viewPhoto = (recordId: string) =>
    run(async () => {
      const request = Symbol();
      photoRequestRef.current = request;
      const current = () =>
        mountedRef.current &&
        photoRequestRef.current === request &&
        activeRecordIdRef.current === recordId;
      try {
        const url = await bridge.viewPhoto(recordId);
        if (current()) setShownPhoto({ recordId, url });
      } catch (failure) {
        // A dismissed view's ordinary read failure does not belong to the next
        // document. Native lock/session failures still reach the app's runner.
        if (
          current() ||
          isLockedError(failure) ||
          isCancelledError(failure) ||
          isMissingVaultError(failure)
        )
          throw failure;
      }
    });

  // A folder opened from another person's tree in the sidebar: the person
  // changes first, and this effect then opens that folder, not their top.
  const openingFolderRef = useRef<string | null>(null);
  useEffect(() => {
    setCurrentFolderId(openingFolderRef.current);
    openingFolderRef.current = null;
    setSelectedIds([]);
    setQuery("");
    // Folder ids belong to one profile. A kept id would no longer match any
    // option, so the select would show "My records" while sending the old id.
    setMoveFolderId("");
    setFolderToMoveId("");
    setFolderDestinationId("");
  }, [profileId]);
  /** Opens a person's top-level folder, or one of their folders. */
  const openPerson = (person: string, folderId: string | null = null) => {
    openedPlace(placeKey("records", person, folderId));
    setSection("records");
    if (person === profileId) {
      setCurrentFolderId(folderId);
      return;
    }
    openingFolderRef.current = folderId;
    setProfileId(person);
  };

  useEffect(() => {
    setSelectedIds([]);
    setQuery("");
  }, [currentFolderId]);

  // A search can hide selected documents, and "Move" acts on the whole
  // selection. Start it again so that it never includes a document out of view.
  useEffect(() => {
    setSelectedIds([]);
  }, [query]);

  // A status line reads out only text that changes while it is on the page.
  // The rename dialog makes the page inert, and replaces a document's details,
  // whose status line then comes back with it. Give the result once that line
  // is back and has had time to be seen, or it is shown but never read out.
  // A dialog returns focus to the button that opened it. When that button is
  // gone by then (the banner that offered the setup, the Create screen), focus
  // would be left on nothing: put it on the page's heading.
  const pageHeadingRef = useRef<HTMLHeadingElement | null>(null);
  // The element, not a ref object: the box is a new one each time the search row comes back.
  const [searchBox, setSearchBox] = useState<HTMLLabelElement | null>(null);
  // The list's scroll region and the search row that sticks to its top (styles.css, "fits the
  // window"): the region's scroll-padding is the row's height, so that a row focused from below
  // (Shift+Tab, an arrow) is not left under the sticky row (WCAG 2.2, 2.4.11), at any text size.
  // A callback ref on the search row: it measures when the row appears and stops when it goes, so
  // nothing here depends on which screens show it.
  const stickyObserver = useRef<ResizeObserver | null>(null);
  // The region is one element whichever person, folder or section it shows: opening another one
  // starts at its top, not at the old list's scroll position (before paint, so the old position is
  // never seen). A phone's page scrolls as a whole and is not touched here.
  const listRegionRef = useRef<HTMLDivElement | null>(null);
  useLayoutEffect(() => {
    if (listRegionRef.current) listRegionRef.current.scrollTop = 0;
  }, [profileId, currentFolderId, section]);
  const searchRowRef = useCallback((row: HTMLDivElement | null) => {
    stickyObserver.current?.disconnect();
    stickyObserver.current = null;
    const region = row?.closest<HTMLElement>(".library-list-scroll");
    if (!row || !region || typeof ResizeObserver === "undefined") return;
    const measure = () =>
      region.style.setProperty(
        "--library-sticky-height",
        `${row.offsetHeight}px`,
      );
    measure();
    stickyObserver.current = new ResizeObserver(measure);
    stickyObserver.current.observe(row);
  }, []);
  // There is one page heading at a time. The recovery-key dialog and page
  // actions must have a focus target on Notifications as well as Records.
  const notificationsHeadingRef = pageHeadingRef;
  useEffect(() => {
    if (!markerRetryPendingRef.current || newMarkerUnavailable) return;
    markerRetryPendingRef.current = false;
    if (section === "notifications") {
      setNotice("");
      window.requestAnimationFrame(() => {
        if (mountedRef.current && sectionRef.current === "notifications")
          notificationsHeadingRef.current?.focus();
      });
    }
  }, [newMarkerUnavailable, section, setNotice]);
  useEffect(() => {
    if (section !== "notifications") markerRetryPendingRef.current = false;
  }, [section]);
  const locationSummaryId = useId();
  const locationCountId = useId();
  // Rename keeps the whole page behind it from a screen reader: the parts
  // inert for every dialog, and the banner as well (#121).
  const renaming = Boolean(renameTarget);
  const clinicLabelId = useId();
  const libraryRef = useRef<HTMLDivElement | null>(null);
  // Library actions put focus back only after keyboard use. The recovery key
  // setup asks for it however it was closed, as its opener may be gone.
  const { recover: focusPageIfLost, openedPlace } = useLibraryFocus(
    libraryRef,
    pageHeadingRef,
    Boolean(
      busy ||
        covered ||
        activeRecord ||
        readerRecordId ||
        shownPhoto ||
        renameTarget ||
        addFileOpen ||
        cameraOpen ||
        videoUiOpen ||
        confirmation ||
        folderToHide ||
        confirmHideDamaged ||
        hidePersonAsk ||
        recoverySetup ||
        profileDialogOpen,
    ),
    searchLocation,
  );
  /** Opens Shared with me, from the sidebar or a phone's row of places. */
  const openShared = () => {
    openedPlace(placeKey("shared", profileId, null));
    setSection("shared");
    setCurrentFolderId(null);
  };
  const setNoticeRef = useRef(setNotice);
  setNoticeRef.current = setNotice;
  // The recovery key offer the library opened on has closed: the app is
  // told once that dialog's message is on the line, or was dropped for a
  // newer one, so that what it says next comes after it (#128).
  const offerClosingRef = useRef(false);
  const onOfferClosedRef = useRef(onOfferClosed);
  onOfferClosedRef.current = onOfferClosed;
  const offerSettled = () => {
    if (!offerClosingRef.current) return;
    offerClosingRef.current = false;
    onOfferClosedRef.current?.();
  };
  useEffect(() => {
    // Any dialog open, such as a confirmation opened straight away, hides the
    // status line too: wait until it closes.
    // The same goes while an operation runs: its own result comes next, and
    // a result written during a transfer would be taken for that transfer's.
    if (
      !dialogResult ||
      renameTarget ||
      addFileOpen ||
      cameraOpen ||
      videoUiOpen ||
      shownPhoto ||
      confirmation ||
      folderToHide ||
      confirmHideDamaged ||
      hidePersonAsk ||
      recoverySetup ||
      profileDialogOpen ||
      clinicDialogOpen ||
      busy
    )
      return;
    // A newer message replaces the result, and another document's details
    // opened meanwhile are not where it belongs.
    if (
      notice ||
      (dialogResult.photoProfileId !== undefined &&
        dialogResult.photoProfileId !== profileId) ||
      (activeRecordId !== null && activeRecordId !== dialogResult.recordId)
    ) {
      setDialogResult(null);
      releasePhotoNotice();
      offerSettled();
      return;
    }
    const timer = window.setTimeout(() => {
      setNoticeRef.current(dialogResult.message);
      setDialogResult(null);
      releasePhotoNotice();
      offerSettled();
    }, ANNOUNCE_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [
    activeRecordId,
    busy,
    confirmation,
    folderToHide,
    confirmHideDamaged,
    hidePersonAsk,
    notice,
    profileId,
    dialogResult,
    profileDialogOpen,
    clinicDialogOpen,
    recoverySetup,
    renameTarget,
    addFileOpen,
    cameraOpen,
    videoUiOpen,
    shownPhoto,
  ]);

  const renameFolder = (folder: VaultFolder) =>
    setRenameTarget({ kind: "folder", id: folder.id, name: folder.name });
  const saveName = async (name: string) => {
    if (!renameTarget) return;
    // The dialog closes when this resolves, so a refusal has to reject: a
    // silent return would look like a saved name.
    if (busy || readOnly)
      throw new UiError(
        deferredText(() =>
          readOnly
            ? translateNow("interface.VaultLibrary.theVaultIsReadonlySoTheName")
            : translateNow(
                "interface.VaultLibrary.anotherVaultOperationIsStillRunningTry",
              ),
        ),
      );
    if (renameTarget.kind === "profile") {
      await bridge.renameProfile(renameTarget.id, name);
    } else if (renameTarget.kind === "folder") {
      const folder = folders.find(
        (candidate) => candidate.id === renameTarget.id,
      );
      if (!folder)
        throw new UiError(
          deferredText(() =>
            translateNow(
              "interface.VaultLibrary.thatFolderIsNoLongerAvailable",
            ),
          ),
        );
      await bridge.updateFolder(folder.id, folder.parentId, name);
    } else {
      await bridge.renameRecord(renameTarget.id, name);
    }
    if (!mountedRef.current) return;
    await refresh();
    if (!mountedRef.current) return;
    // Cleared now, so that the result is a change even when it repeats.
    setNotice("");
    setDialogResult({
      message:
        renameTarget.kind === "profile"
          ? message("rename.profile.saved", { name })
          : message(
              renameTarget.kind === "folder"
                ? "interface.notice.renamedFolder"
                : "interface.notice.renamedDocument",
              { name },
            ),
      recordId: activeRecordId,
    });
  };

  // A shared file an add refused as not a PDF, marked in the list.
  // Said politely when files are added to Shared with me (#61).
  const [sharedAnnouncement, setSharedAnnouncement] = useTextState();
  // News for the polite line waits while Rename is open, and a moment after
  // it closes: until then the line is outside the dialog's modal tree, and
  // then focus returning is read out first (see announce.ts). What the line
  // said as Rename opened is kept, so it is not read out again (#121).
  const [holdingNews, setHoldingNews] = useState(false);
  useEffect(() => {
    if (renaming) {
      setHoldingNews(true);
      return;
    }
    if (!holdingNews) return;
    const timer = window.setTimeout(
      () => setHoldingNews(false),
      ANNOUNCE_DELAY_MS,
    );
    return () => window.clearTimeout(timer);
  }, [renaming, holdingNews]);
  const holdNews = renaming || holdingNews;
  const announcedBeforeRename = useRef(sharedAnnouncement);
  if (!holdNews) announcedBeforeRename.current = sharedAnnouncement;
  const sharedSeen = useRef(0);
  useEffect(() => {
    const added = sharedNew - sharedSeen.current;
    if (added > 0)
      setSharedAnnouncement(deferredText(() => sharedAddedText(added)));
    sharedSeen.current = sharedNew;
  }, [sharedNew]);
  // Seen as soon as Shared with me is open.
  useEffect(() => {
    if (inShared && sharedNew > 0) onSharedSeen?.();
  }, [inShared, onSharedSeen, sharedNew]);

  // The New strip. A rise in the count while the vault is open is said politely, once, through the
  // same line as Shared with me's news (so it waits while Rename is open); the count at unlock,
  // and a fall, are not said.
  const clinicNewSeen = useRef(newCount);
  useEffect(() => {
    const before = clinicNewSeen.current;
    clinicNewSeen.current = newCount;
    if (newCount > before)
      setSharedAnnouncement(
        deferredText(() =>
          translateNow(
            newClinics > 1
              ? "interface.clinicNew.fromClinics"
              : "interface.clinicNew.fromClinic",
            { count: newCount },
          ),
        ),
      );
  }, [newCount, newClinics]);
  // Nothing new left: back to the whole list.
  useEffect(() => {
    if (newCount === 0) setShowNewOnly(false);
  }, [newCount]);
  // The patient opened a document: it stops being new on this device. Not done by looking at the
  // list, scrolling or unlocking.
  const markedSeenInThisViewRef = useRef(new Set<string>());
  const seenRefreshPendingRef = useRef(new Set<string>());
  const seenRefreshInFlightRef = useRef(new Set<string>());
  const seenRefreshCompletedRef = useRef(new Set<string>());
  const [seenRefreshAttempt, setSeenRefreshAttempt] = useState(0);
  const seenMarkerEpochRef = useRef(snapshot.capture.epoch);
  if (seenMarkerEpochRef.current !== snapshot.capture.epoch) {
    seenMarkerEpochRef.current = snapshot.capture.epoch;
    markedSeenInThisViewRef.current.clear();
    seenRefreshPendingRef.current.clear();
    seenRefreshInFlightRef.current.clear();
    seenRefreshCompletedRef.current.clear();
  }
  useEffect(() => {
    if (newMarkerUnavailable) return;
    const prefix = `${snapshot.capture.epoch}:`;
    let resultChanged = false;
    for (const key of seenRefreshPendingRef.current) {
      if (!key.startsWith(prefix)) continue;
      const record = snapshot.records.find(
        (candidate) => candidate.id === key.slice(prefix.length),
      );
      if (!record || record.isNew !== true) {
        seenRefreshPendingRef.current.delete(key);
        seenRefreshCompletedRef.current.delete(key);
        resultChanged = true;
      } else if (seenRefreshCompletedRef.current.delete(key)) {
        // A fulfilled refresh can still be stale and discarded by VaultApp's capture arbiter.
        // The applied prop is authoritative: keep the pending refresh and tell the patient the
        // visible New label may not yet reflect the saved marker.
        resultChanged = true;
        setNotice(
          deferredText(() =>
            translateNow("notificationsPage.seenRefreshFailed"),
          ),
        );
      }
    }
    if (
      resultChanged &&
      seenRefreshPendingRef.current.size === 0 &&
      notice === translateNow("notificationsPage.seenRefreshFailed")
    )
      setNotice("");
  }, [
    newMarkerUnavailable,
    notice,
    setNotice,
    seenRefreshAttempt,
    snapshot.capture.epoch,
    snapshot.records,
  ]);
  const refreshSeenStatus = (recordId: string, epoch: string) => {
    const key = `${epoch}:${recordId}`;
    if (
      !seenRefreshPendingRef.current.has(key) ||
      seenRefreshInFlightRef.current.has(key)
    )
      return;
    seenRefreshInFlightRef.current.add(key);
    const completed = () => {
      seenRefreshInFlightRef.current.delete(key);
      if (!mountedRef.current || seenMarkerEpochRef.current !== epoch) return;
      seenRefreshCompletedRef.current.add(key);
      setSeenRefreshAttempt((attempt) => attempt + 1);
    };
    void Promise.resolve()
      .then(() => refresh())
      .then(completed, completed)
      .finally(() => seenRefreshInFlightRef.current.delete(key));
  };
  const markOpened = (recordId: string) => {
    if (!bridge.markSeen) return;
    const epoch = snapshot.capture.epoch;
    const key = `${epoch}:${recordId}`;
    const record = snapshot.records.find(
      (candidate) => candidate.id === recordId,
    );
    if (newMarkerUnavailable || !record || record.isNew !== true) return;
    if (markedSeenInThisViewRef.current.has(key)) {
      refreshSeenStatus(recordId, epoch);
      return;
    }
    // Details and the reader are both deliberate opens. Do not send the same id twice when the
    // person continues from Details to Read before the refreshed snapshot arrives.
    markedSeenInThisViewRef.current.add(key);
    void bridge
      .markSeen([recordId])
      .then(() => {
        if (!mountedRef.current || seenMarkerEpochRef.current !== epoch) return;
        seenRefreshPendingRef.current.add(key);
        refreshSeenStatus(recordId, epoch);
      })
      .catch((error: unknown) => {
        if (seenMarkerEpochRef.current === epoch) {
          markedSeenInThisViewRef.current.delete(key);
          seenRefreshPendingRef.current.delete(key);
          if (mountedRef.current)
            setNotice(deferredText(() => vaultErrorMessage(error)));
        }
      });
  };
  useEffect(() => {
    if (readerRecordId) markOpened(readerRecordId);
    // Once per document opened.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [readerRecordId]);
  // "Show them": the person with new documents who is on screen, or else the first who has some.
  const showNewDocuments = () => {
    const target = newRecords.some((record) => record.profileId === profileId)
      ? profileId
      : (newRecords.find((record) =>
          people.some((person) => person.id === record.profileId),
        )?.profileId ?? profileId);
    setQuery("");
    setSearchRequest(null);
    setClinicFilter({ place: clinicPlace, id: "" });
    if (target !== profileId || section !== "records") openPerson(target);
    setShowNewOnly(true);
  };
  const retryNewMarker = async () => {
    if (busy || retryingNewMarker) return;
    markerRetryPendingRef.current = true;
    setRetryingNewMarker(true);
    try {
      // The owner can discard a stale capture even though `refresh` returns it.
      // Wait for the applied snapshot prop to report that the marker is available.
      await refresh();
    } catch (error) {
      markerRetryPendingRef.current = false;
      if (mountedRef.current && sectionRef.current === "notifications")
        setNotice(deferredText(() => vaultErrorMessage(error)));
    } finally {
      if (mountedRef.current) setRetryingNewMarker(false);
    }
  };
  const markAllSeen = () =>
    run(async () => {
      await bridge.markAllSeen?.();
      setShowNewOnly(false);
      await refresh();
      // The strip leaves the page: the focus goes to the heading of the page it was on (the list's,
      // or the Notifications page's).
      window.requestAnimationFrame(() =>
        (pageHeadingRef.current ?? notificationsHeadingRef.current)?.focus(),
      );
    });

  // A clinic document as the Notifications page lists it.
  const notificationDocument = (record: VaultRecord) => ({
    id: record.id,
    name: record.displayName,
    filedAtMs: record.importedAtMs,
  });
  // Open on the Notifications page does what opening the document from the list does: its details,
  // and it stops being new on this device.
  // The details dialog finds a document only among the records of the place on show, so the
  // document's own place opens first: the person it is filed under (and its first folder), or
  // Shared with me. A document of another person would otherwise open nothing.
  const openFromNotifications = (recordId: string) => {
    const record = snapshot.records.find(
      (candidate) => candidate.id === recordId,
    );
    if (!record) return;
    if (record.profileId === sharedProfileId) openShared();
    else openPerson(record.profileId, record.folderIds[0] ?? null);
    setNotice("");
    setActiveRecordId(recordId);
    markOpened(recordId);
  };

  // `late` is a pick the page had already settled as unanswered (#706, src/unansweredPick.ts) that
  // brought files after all: they are added as if the picker had answered in time, to the person
  // and folder it was opened for, and no picker opens again.
  const importFiles = (
    inFolder?: string | null,
    late?: { folderIds: string[]; picked: ImportPick },
  ) =>
    run(async () => {
      // From another section (the Add menu is always there), the files go to the person's top
      // level, which is then shown.
      const folderId = inFolder === undefined ? currentFolderId : inFolder;
      const folderIds = late?.folderIds ?? (folderId ? [folderId] : []);
      const lateImport = (picked: ImportPick) => {
        if (mountedRef.current)
          void importFiles(inFolder, { folderIds, picked });
      };
      // Where a video can be added, one picker takes documents, pictures and videos; a video that
      // is the whole pick goes to the video import (its progress and Cancel are that import's
      // own), anything else keeps the document path.
      let pickId: string | null;
      if (
        late ||
        (addVideo &&
          bridge.pickImportAny &&
          importCanTakeVideo(cameraPlatform, addVideo, bridge) &&
          // A video is being added: a second video could not be taken (one at a time), so the
          // picker that may hand one over is not opened. Documents and pictures can still be added.
          !addVideo.working)
      ) {
        const picked =
          late?.picked ??
          (await bridge.pickImportAny!(profileId, folderIds, lateImport));
        if (picked?.kind === "videoAlone") {
          setNotice(message("interface.AddVideo.videoAlone"));
          return;
        }
        if (picked?.kind === "video") {
          // A late video (#706) that arrives while another video is being added is let go by the
          // video import's one-at-a-time guard, with no notice: nothing is added twice. Rare, as
          // the picker that can hand over a video is not opened while one is being added.
          void addVideo?.addPicked(picked.pickId, profileId, folderIds);
          return;
        }
        pickId = picked?.pickId ?? null;
      } else {
        pickId = await bridge.pickImportFiles(profileId, folderIds, (late) =>
          lateImport({ kind: "documents", pickId: late }),
        );
      }
      if (!pickId) {
        setNotice(
          deferredText(() =>
            translateNow(
              "interface.VaultLibrary.noFilesSelectedNothingChanged",
            ),
          ),
        );
        return;
      }
      const outcome = await bridge.importPickedFiles(
        pickId,
        profileId,
        folderIds,
      );
      if (!outcome.imported.length && !outcome.skippedDuplicates.length) {
        setNotice(
          deferredText(() =>
            translateNow(
              "interface.VaultLibrary.noFilesSelectedNothingChanged",
            ),
          ),
        );
        return;
      }
      await refresh();
      const skipped = () =>
        outcome.skippedDuplicates.length
          ? translateNow("interface.notice.duplicates", {
              count: outcome.skippedDuplicates.length,
            })
          : "";
      setNotice(
        deferredText(
          () =>
            translateNow("interface.notice.imported", {
              count: outcome.imported.length,
            }) + (skipped() ? " " + skipped() : ""),
        ),
      );
    });

  // Saved into the folder that is open, as an import is. The details of the
  // new document open, so that it can be renamed at once.
  const playVideo = (recordId: string) =>
    run(async () => {
      const request = Symbol();
      videoRequestRef.current = request;
      const opened = await bridge.videoOpen(recordId);
      if (
        mountedRef.current &&
        videoRequestRef.current === request &&
        activeRecordIdRef.current === recordId
      )
        setShownVideo({
          recordId,
          token: opened.token,
          url: opened.url,
        });
      else void bridge.videoClose(opened.token).catch(() => undefined);
    });
  const closeVideo = () => {
    const shown = shownVideo;
    setShownVideo(null);
    if (shown) void bridge.videoClose(shown.token).catch(() => undefined);
  };
  // The recording ended: the library shows what there is, and says how it ended.
  const recordSaved = (recordId: string | null, endedBy: RecordEnd) =>
    run(async () => {
      setRecordOpen(false);
      const next = await refresh();
      if (endedBy === "unfinished") {
        // Kept, not lost: it is finished at the next unlock, when there is room.
        setNotice(message("interface.RecordDialog.videoKeptUnfinished"));
        return;
      }
      const saved = recordId
        ? next.records.find((record) => record.id === recordId)
        : undefined;
      if (!saved) {
        setNotice(message("interface.RecordDialog.nothingWasRecorded"));
        return;
      }
      setActiveRecordId(saved.id);
      setNotice("");
      setDialogResult({
        message: message(
          endedBy === "asked"
            ? "interface.RecordDialog.videoSaved"
            : endedBy === "hidden"
              ? "interface.RecordDialog.videoSavedHidden"
              : endedBy === "slow"
                ? "interface.RecordDialog.videoSavedSlow"
                : endedBy === "space"
                  ? "interface.RecordDialog.videoSavedNoRoom"
                  : endedBy === "failed"
                    ? "interface.RecordDialog.videoSavedFailed"
                    : "interface.RecordDialog.videoSavedStopped",
          { name: saved.displayName },
        ),
        recordId: saved.id,
      });
    });
  const keepParked = (parked: PendingRecording[]) =>
    run(async () => {
      const kept: PendingRecording[] = [];
      const waiting: PendingRecording[] = [];
      for (const recording of parked) {
        try {
          const saved = await bridge.videoRecover(recording.id, true);
          if (saved.recordId) kept.push(recording);
        } catch (error) {
          // Not enough room to finish it yet: it stays as it is, the others
          // are still tried, and the notice says so (not a generic failure).
          if (!isNoSpace(error)) throw error;
          waiting.push(recording);
        }
      }
      await refresh();
      const told = [
        ...kept.map((recording) =>
          message(
            recording.stopped
              ? "interface.RecordingRecovery.finishedWithRoom"
              : recording.paused
                ? "interface.RecordingRecovery.savedLockedPaused"
                : "interface.RecordingRecovery.savedLocked",
            { name: recording.displayName },
          ),
        ),
        ...waiting.map((recording) =>
          message("interface.RecordingRecovery.stillNoRoom", {
            name: recording.displayName,
          }),
        ),
      ];
      setNotice(
        told.length === 0
          ? message("interface.RecordingRecovery.nothingToKeep")
          : joinText(...told),
      );
    });
  keepParkedRef.current = keepParked;
  const answerRecording = (keep: boolean) =>
    run(async () => {
      const [first, ...rest] = pendingRecordings;
      if (!first) return;
      const saved = await bridge.videoRecover(first.id, keep);
      setPendingRecordings(rest);
      if (keep && saved.recordId) {
        const next = await refresh();
        const record = next.records.find((r) => r.id === saved.recordId);
        setNotice(
          message("interface.RecordingRecovery.kept", {
            name: record?.displayName ?? first.displayName,
          }),
        );
      } else {
        setNotice(
          message(
            keep
              ? "interface.RecordingRecovery.nothingToKeep"
              : "interface.RecordingRecovery.deleted",
          ),
        );
      }
    });

  const savePhoto = (jpeg: Uint8Array) =>
    run(async () => {
      const folderIds = currentFolderId ? [currentFolderId] : [];
      const outcome = await bridge.savePhoto(
        profileId,
        folderIds,
        photoName(new Date()),
        jpeg,
      );
      const next = await refresh();
      setCameraOpen(false);
      const saved = next.records.find(
        (record) => record.id === outcome.imported[0],
      );
      if (!saved) {
        setNotice(
          deferredText(() =>
            translateNow("interface.VaultLibrary.thisPhotoIsAlreadyInTheVault"),
          ),
        );
        return;
      }
      setActiveRecordId(saved.id);
      // Cleared now, so that the result is a change even when it repeats.
      setNotice("");
      if (mountedRef.current) {
        // Reserve synchronously, before run() ends. Clinic work may finish
        // during the save or during the announcement's following delay.
        photoNoticePendingRef.current = true;
        photoNoticeCallbackRef.current?.(true);
      }
      setDialogResult({
        message: message("interface.notice.photoSaved", {
          name: saved.displayName,
        }),
        recordId: saved.id,
        photoProfileId: saved.profileId,
      });
    });

  const toggleSelected = (id: string) =>
    setSelectedIds((current) =>
      current.includes(id)
        ? current.filter((candidate) => candidate !== id)
        : [...current, id],
    );

  const moveSelected = () =>
    run(async () => {
      await bridge.assignFoldersBatch(
        selectedRecords.map((record) => record.id),
        moveFolderId ? [moveFolderId] : [],
      );
      await refresh();
      setSelectedIds([]);
      setNotice(
        deferredText(() =>
          translateNow("interface.notice.moved", {
            count: selectedRecords.length,
          }),
        ),
      );
    });

  // The whole pane is a drop target for the open folder, so letting go of a drag
  // where it started is the usual way to abandon it. That must not rewrite the
  // manifest, clear the selection, or claim something moved.
  const alreadyIn = (item: DragItem, folderId: string | null) => {
    if (item.kind === "folder")
      return (
        (folders.find((folder) => folder.id === item.id)?.parentId ?? null) ===
        folderId
      );
    return item.ids.every((id) => {
      const current = records.find((record) => record.id === id)?.folderIds;
      return (
        current !== undefined &&
        (folderId
          ? current.length === 1 && current[0] === folderId
          : current.length === 0)
      );
    });
  };

  const moveItem = (
    item: DragItem,
    folderId: string | null,
    toProfileId = profileId,
  ) => {
    // A refresh or navigation can hide documents after the drag has started.
    if (item.kind === "records" && item.ids.some((id) => !visibleIds.has(id)))
      return;
    if (item.kind === "records" && (inShared || toProfileId !== profileId)) {
      moveToPerson(item.ids, toProfileId, folderId);
      return;
    }
    // Folders stay with their person; documents can move between people.
    if (toProfileId !== profileId) {
      setNotice(
        deferredText(() =>
          translateNow(
            "interface.VaultLibrary.foldersStayWithTheirPersonMoveIndividual",
          ),
        ),
      );
      return;
    }
    if (alreadyIn(item, folderId)) return;
    void run(async () => {
      if (item.kind === "records") {
        await bridge.assignFoldersBatch(item.ids, folderId ? [folderId] : []);
        setSelectedIds([]);
        setNotice(
          deferredText(() =>
            translateNow("interface.notice.movedMany", {
              count: item.ids.length,
              where: folderId
                ? (folderNameById.get(folderId) ?? "")
                : topLevelName(profileId, people),
            }),
          ),
        );
      } else {
        const folder = folders.find((candidate) => candidate.id === item.id);
        if (!folder) {
          setNotice(
            deferredText(() =>
              translateNow(
                "interface.VaultLibrary.thatFolderIsNoLongerAvailable",
              ),
            ),
          );
          return;
        }
        // The sidebar lists every folder, so a folder can be dropped on one
        // of its own subfolders. The vault refuses that as a cycle.
        if (folderId && folderSubtree(folders, folder.id).has(folderId)) {
          setNotice(
            deferredText(() => translateNow("interface.notice.folderCycle")),
          );
          return;
        }
        await bridge.updateFolder(folder.id, folderId, folder.name);
        setNotice(
          deferredText(() =>
            translateNow("interface.notice.movedNamed", {
              name: folder.name,
              where: folderId
                ? (folderNameById.get(folderId) ?? "")
                : topLevelName(profileId, people),
            }),
          ),
        );
      }
      await refresh();
    });
  };
  const drag = useVaultDragDrop({
    disabled: busy || readOnly,
    onMove: moveItem,
  });
  const { dragOver, dropInto, dropClass } = drag;

  const recordDragItem = (recordId: string): DragItem => ({
    kind: "records",
    ids: selectedIds.includes(recordId)
      ? selectedRecords.map((record) => record.id)
      : [recordId],
  });

  // Which hidden records a backup was made without the file of, asked when the
  // Hidden list opens (from the history, so that nothing more is stored).
  const [leftOutIds, setLeftOutIds] = useState<ReadonlySet<string>>(new Set());
  useEffect(() => {
    if (section !== "hidden" || typeof bridge.leftOutRecords !== "function") {
      return;
    }
    let current = true;
    bridge.leftOutRecords().then(
      (ids) => {
        if (current) setLeftOutIds(new Set(ids));
      },
      () => {
        if (current) setLeftOutIds(new Set());
      },
    );
    return () => {
      current = false;
    };
  }, [bridge, section, hiddenRecords.length]);
  // Asked for the screen that offers a backup: how big it would be.
  // Told once for each set of documents, not each time Security opens or the box
  // is ticked: working it out reads the start of the recorded videos. A failed
  // answer is not kept.
  const sizeAnswer = useRef<{
    key: string;
    answer: Promise<BackupSize>;
  } | null>(null);
  const documentsKey = records
    .map(
      (record) =>
        `${record.id}${record.available ? "" : "-"}${record.hidden ? "h" : ""}`,
    )
    .join(",");
  const backupSize = useCallback(() => {
    if (sizeAnswer.current?.key === documentsKey) {
      return sizeAnswer.current.answer;
    }
    const answer =
      typeof bridge.backupSize === "function"
        ? bridge.backupSize()
        : Promise.reject(new Error("no backup size"));
    sizeAnswer.current = { key: documentsKey, answer };
    answer.catch(() => {
      if (sizeAnswer.current?.answer === answer) sizeAnswer.current = null;
    });
    return answer;
  }, [bridge, documentsKey]);
  const saveBackup = (leaveVideosOut = false) =>
    run(async () => {
      // Named by the patient's own date, not the UTC one.
      const pickId = await bridge.pickBackupDestination(
        localDateText(new Date()),
      );
      if (!pickId) {
        setNotice(
          deferredText(() =>
            translateNow(
              "interface.VaultLibrary.noLocationChosenNothingChanged",
            ),
          ),
        );
        return;
      }
      let saved: SavedBackup | undefined;
      try {
        saved = await bridge.saveBackupToPicked(pickId, leaveVideosOut);
      } catch (error) {
        // On Android the steps may name no file, and this save may have been
        // over the one they say to keep, now emptied: a new backup comes
        // first again. (A save to a path leaves nothing when it fails.)
        if (oldBackupsGuide?.step === "delete" && oldBackupsGuide.keep === null)
          setOldBackupsGuide({ step: "save" });
        throw namedDamage(error, snapshot);
      }
      // The backup reminder is kept natively and comes with the snapshot: read it again, so the
      // note goes (or says what is left out) now. The backup itself is saved either way.
      await refresh().catch(() => undefined);
      // After a key replacement, the file written last is the one to keep,
      // named, or when the platform gives no name, by when it was saved.
      // Its size tells it from an empty or partial file.
      if (oldBackupsGuide) {
        setOldBackupsGuide({
          step: "delete",
          keep: saved?.name ?? null,
          savedAtMs: Date.now(),
          bytes: saved?.bytes ?? null,
        });
        setNotice(
          deferredText(() =>
            translateNow(
              "interface.VaultLibrary.encryptedBackupSavedThisIsYourNew",
            ),
          ),
        );
        return;
      }
      setNotice(
        deferredText(() =>
          translateNow(
            "interface.VaultLibrary.encryptedBackupSavedKeepItSomewhereOther",
          ),
        ),
      );
    });

  const exportRecord = (record: VaultRecord) => {
    setConfirmation(null);
    void run(async () => {
      const pickId = await bridge.pickExportDestination(record.id);
      if (!pickId) {
        setNotice(
          deferredText(() =>
            translateNow("interface.VaultLibrary.saveCancelledNothingChanged"),
          ),
        );
        return;
      }
      await bridge.exportToPicked(pickId, record.id);
      setNotice(deferredText(() => translateNow("interface.notice.copySaved")));
    });
  };

  // The confirmation names damaged documents the patient can see. The native
  // snapshot supplies separate counts for hidden people and hidden folders.
  const damaged = snapshot.records.filter(
    (record) => !record.available && record.hidden?.reason !== "damaged",
  );
  const damagedIds = damaged.map((record) => record.id);
  const hiddenPeopleDamaged = snapshot.hiddenPeopleDamaged ?? 0;
  const hiddenFoldersDamaged = snapshot.hiddenFoldersDamaged ?? 0;
  const damagedCount =
    damagedIds.length + hiddenPeopleDamaged + hiddenFoldersDamaged;
  const profileName = (id: string) =>
    id === sharedProfileId
      ? translateNow("interface.LibrarySidebar.sharedWithMe")
      : (snapshot.profiles.find((candidate) => candidate.id === id)
          ?.displayName ?? "");
  const hideDamaged = () => {
    setConfirmHideDamaged(false);
    void run(async () => {
      let removed: string[];
      try {
        // The vault removes only what this screen showed as damaged.
        removed = await bridge.hideUnavailableRecords(
          damagedIds,
          hiddenPeopleDamaged,
          hiddenFoldersDamaged,
        );
      } catch (error) {
        // A refusal can change what the vault reports (more documents
        // damaged, or files that cannot be read): show that, then the reason.
        await refresh().catch(() => undefined);
        throw error;
      }
      setActiveRecordId(null);
      setSelectedIds((current) =>
        current.filter((id) => !removed.includes(id)),
      );
      const next = await refresh();
      const outcome = () =>
        removed.length === 0
          ? translateNow("interface.VaultLibrary.everyFileIsBackOnThisDevice")
          : translateNow("interface.notice.damagedHidden", {
              count: removed.length,
            });
      // The removal can commit and still leave the vault read-only, when its
      // redundant write fails. The banner then says why; only claim the vault
      // is writable when it is.
      setNotice(
        deferredText(() =>
          next.recovery === null
            ? translateNow("interface.notice.changesResumed", {
                outcome: outcome(),
              })
            : outcome(),
        ),
      );
    });
  };

  // Nothing is ever deleted (#71): a document is hidden, and can be
  // restored from Hidden. Taking it out of view needs no confirmation.
  const hideRecord = (record: VaultRecord) => {
    void run(async () => {
      await bridge.hideRecord(record.id);
      setActiveRecordId(null);
      setSelectedIds((current) => current.filter((id) => id !== record.id));
      await refresh();
      setNotice(
        deferredText(() =>
          translateNow("interface.notice.hidden", { name: record.displayName }),
        ),
      );
    });
  };
  // A whole person is hidden or restored in one step (#360): nothing is deleted, and the
  // person's documents, folders and AI answers leave or rejoin the library together.
  // Moved on when a hide that came from the handover dialog has finished: Security's Hand records
  // over button takes the focus then (it is disabled while the hide runs).
  const [handoverFocus, setHandoverFocus] = useState(0);
  const hidePerson = (id: string, afterHide?: () => void) => {
    const name = profileName(id);
    void run(async () => {
      await bridge.hideProfile!(id);
      setSelectedIds([]);
      setActiveRecordId(null);
      await refresh();
      afterHide?.();
      // Said to a screen reader (the polite line the library keeps for news), with no line on the
      // screen: the person leaving the lists is what shows.
      setSharedAnnouncement(
        deferredText(() => translateNow("hiddenPeople.hidden", { name })),
      );
    });
  };
  const restorePerson = (id: string) => {
    const name =
      snapshot.hiddenProfiles?.find((person) => person.id === id)
        ?.displayName ?? "";
    void run(async () => {
      const arrived = await bridge.restoreProfile!(id);
      await refresh();
      setSharedAnnouncement(
        deferredText(() => translateNow("hiddenPeople.restored", { name })),
      );
      if (arrived.length > 0) setArrivedFor({ profileId: id, name, arrived });
    });
  };
  const unhideRecord = (record: VaultRecord) => {
    void run(async () => {
      await bridge.unhideRecord(record.id);
      await refresh();
      setNotice(
        deferredText(() =>
          translateNow("interface.notice.restored", {
            name: record.displayName,
          }),
        ),
      );
    });
  };

  const hideFolder = (folder: VaultFolder) => {
    setFolderToHide(null);
    void run(async () => {
      await bridge.hideFolder!(folder.id);
      setActiveRecordId(null);
      await refresh();
      // The folder's row is gone, and so is the button that opened the question: the focus goes
      // to the heading of the place the folder was in.
      requestAnimationFrame(() => pageHeadingRef.current?.focus());
      setSharedAnnouncement(
        deferredText(() =>
          translateNow("interface.history.event.folderHidden"),
        ),
      );
    });
  };
  const restoreFolder = (folderId: string) => {
    void run(async () => {
      await bridge.restoreFolder!(folderId);
      await refresh();
      setNotice(
        deferredText(() =>
          translateNow("interface.history.event.folderRestored"),
        ),
      );
    });
  };

  const changePassphrase = (current: string, replacement: string) =>
    run(async () => {
      await bridge.changePassphrase(current, replacement);
      await refresh();
      setNotice(
        deferredText(() =>
          translateNow("interface.VaultLibrary.passphraseChanged"),
        ),
      );
    }, ["box.currentPassphrase", "box.newPassphrase"]);
  const createProfile = async (name: string, details?: PersonDetails) => {
    let created = false;
    await run(async () => {
      await (details
        ? bridge.createProfile(name, details)
        : bridge.createProfile(name));
      created = true;
      await refresh();
      // Said once the Add profile dialog has closed and the status line is
      // live again (see dialogResult above): set now, it is never read out.
      setNotice("");
      setDialogResult({
        message: deferredText(() =>
          translateNow("interface.notice.personAdded", { name }),
        ),
        recordId: null,
      });
    }, ["box.profileName"]);
    return created;
  };
  const renderSuggestion = (record: VaultRecord) => {
    if (
      record.profileId !== sharedProfileId ||
      readOnly ||
      !record.available ||
      record.hidden
    )
      return null;
    const suggestion = suggestions.suggestionFor(record.id);
    return suggestion ? (
      <PersonSuggestion
        person={suggestion.person}
        matchedBy={suggestion.by}
        documentName={record.displayName}
        busy={busy || readOnly}
        onMove={() => moveToPerson([record.id], suggestion.person.id, null)}
        onDismiss={() => suggestions.dismiss(record.id)}
      />
    ) : null;
  };
  const updateProfileDetails = async (id: string, details: PersonDetails) => {
    let saved = false;
    await run(async () => {
      await bridge.updateProfileDetails!(id, details);
      saved = true;
      await refresh();
      // After the Edit details dialog closes, as Add profile's.
      setNotice("");
      setDialogResult({
        message: message("personDetails.saved", {
          name: people.find((p) => p.id === id)?.displayName ?? "",
        }),
        recordId: null,
      });
    });
    return saved;
  };
  /** Moves documents to another person, into one of their folders or none.
   * One the person already has stays where it is. */
  const moveToPerson = (
    ids: string[],
    toProfileId: string,
    folderId: string | null,
    /** Run once the move has happened, before the library is read again. */
    afterMove?: () => Promise<void>,
  ) =>
    void run(async () => {
      const names = new Map(
        records.map((record) => [record.id, record.displayName]),
      );
      const outcome = await bridge.moveToPerson(
        ids,
        toProfileId,
        folderId ? [folderId] : [],
      );
      const folder = snapshot.folders.find(
        (candidate) => candidate.id === folderId,
      );
      if (outcome.moved.includes(activeRecordId ?? "")) setActiveRecordId(null);
      setSelectedIds((current) =>
        current.filter((id) => !outcome.moved.includes(id)),
      );
      if (afterMove && outcome.moved.length > 0) await afterMove();
      await refresh();
      const said = () => {
        // Each person's top level by the sidebar's name for it (#713).
        const theirs = topLevelName(toProfileId, people);
        const where = folder
          ? translateNow("interface.notice.whereFolder", {
              person: theirs,
              folder: folder.name,
            })
          : theirs;
        const source = inShared
          ? translateNow("interface.LibrarySidebar.sharedWithMe")
          : topLevelName(profileId, people);
        return [
          outcome.moved.length === 1
            ? translateNow("interface.notice.movedNamed", {
                name:
                  names.get(outcome.moved[0]) ??
                  translateNow("interface.RecordDetails.encryptedDocument"),
                where,
              })
            : outcome.moved.length > 1
              ? translateNow("interface.notice.movedMany", {
                  count: outcome.moved.length,
                  where,
                })
              : "",
          ...outcome.alreadyThere.map((name) =>
            translateNow("interface.notice.alreadyFiled", {
              name,
              person: theirs,
              source,
            }),
          ),
        ];
      };
      setNotice(deferredText(() => said().filter(Boolean).join(" ")));
    });

  const moveRecord = (recordId: string, folderId: string | null) =>
    run(async () => {
      await bridge.assignFolders(recordId, folderId ? [folderId] : []);
      await refresh();
      setNotice(
        deferredText(() =>
          translateNow("interface.VaultLibrary.documentMoved"),
        ),
      );
    });

  const submitFolder = (event: FormEvent) => {
    event.preventDefault();
    const name = folderName;
    void run(async () => {
      await bridge.createFolder(profileId, currentFolderId, name);
      // Cleared only once the folder exists, so a refused name can be corrected.
      setFolderName((current) => (current === name ? "" : current));
      await refresh();
      setShowFolderForm(false);
      setNotice(
        deferredText(() =>
          translateNow("interface.notice.folderCreated", { name }),
        ),
      );
    }, ["box.folderName"]);
  };
  const moveFolder = () =>
    run(async () => {
      const folder = folders.find(
        (candidate) => candidate.id === folderToMoveId,
      );
      if (!folder) return;
      await bridge.updateFolder(
        folder.id,
        folderDestinationId || null,
        folder.name,
      );
      await refresh();
      setNotice(
        deferredText(() =>
          translateNow("interface.notice.folderMovedNamed", {
            name: folder.name,
          }),
        ),
      );
    });

  // A folder cannot move into itself or anything beneath it, so those are not
  // offered as destinations.
  const folderDestinations = useMemo(() => {
    const excluded = folderSubtree(folders, folderToMoveId);
    return folders.filter((folder) => !excluded.has(folder.id));
  }, [folders, folderToMoveId]);

  // Asked once per folder by both the sidebar and the item list, so count in
  // one pass instead of filtering every record for every folder on each render.
  const folderCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const record of records)
      for (const id of record.folderIds)
        counts.set(id, (counts.get(id) ?? 0) + 1);
    return counts;
  }, [records]);
  const folderCount = (id: string) => folderCounts.get(id) ?? 0;
  const rootLocationTitle = inShared
    ? translateNow("interface.LibrarySidebar.sharedWithMe")
    : profile
      ? personFolderName(profile, people)
      : translateNow("sidebar.myRecords");
  // An import of a video ends: its Cancel button, which held the focus, leaves the page, and the
  // focus would drop to the page (WCAG 2.4.3). Give it to the visible Add file button (the
  // sidebar's, or the one beside the heading on a phone), unless the person has already moved on.
  const addingVideo = Boolean(addVideo?.working);
  const wasAddingVideo = useRef(false);
  useEffect(() => {
    const ended = wasAddingVideo.current && !addingVideo;
    wasAddingVideo.current = addingVideo;
    if (!ended) return;
    const active = document.activeElement;
    const lost =
      !active ||
      active === document.body ||
      Boolean(active.closest(".add-video-status"));
    if (!lost) return;
    Array.from(
      document.querySelectorAll<HTMLButtonElement>(".add-file-trigger"),
    )
      .find((button) => !button.disabled && button.getClientRects().length > 0)
      ?.focus();
  }, [addingVideo]);
  // The Add file chooser: what can be put in here. It is always on the screen, so from
  // any other section a choice first shows the open person's top level, where the result lands.
  const addHere = (action: () => void) => () => {
    if (section !== "records") openPerson(profileId, null);
    action();
  };
  // The import item uses the same label with either picker (see `importFiles`).
  const addChoices: AddFileChoice[] = [
    {
      id: "import",
      label: translateNow("interface.AddMenu.importFile"),
      icon: "folder",
      disabled: busy || readOnly || !profileId,
      onChoose: () => {
        if (section !== "records") openPerson(profileId, null);
        void importFiles(section === "records" ? undefined : null);
      },
    },
    ...(cameraPlatform
      ? [
          {
            id: "photo",
            label: translateNow("interface.AddMenu.takePhoto"),
            icon: "camera" as const,
            disabled: busy || readOnly || !profileId,
            onChoose: addHere(() => {
              // The camera window shows the library's notice for a save's result: the one
              // before it is not about the photo.
              setNotice("");
              setCameraOpen(true);
            }),
          },
        ]
      : []),
    ...(cameraPlatform &&
    typeof bridge.videoStart === "function" &&
    videoRecording
      ? [
          {
            id: "video",
            label: translateNow("interface.AddMenu.recordVideo"),
            icon: "video" as const,
            disabled: busy || readOnly || !profileId,
            onChoose: addHere(() => {
              setNotice("");
              setRecordOpen(true);
            }),
          },
        ]
      : []),
  ];
  const addActions = (
    <LibraryAddActions
      disabled={readOnly}
      working={busy}
      onOpen={() => setAddFileOpen(true)}
      onNewFolder={addHere(() => setShowFolderForm(true))}
    />
  );
  const locationTitle = inShared
    ? rootLocationTitle
    : (currentFolder?.name ?? rootLocationTitle);

  // The head's "…" menu (next to the heading): what can be done to this person or folder.
  const headItems: MenuItem[] = [];
  if (!inShared && currentFolder)
    headItems.push({
      id: "rename",
      label: translateNow("rename.title.folder"),
      disabled: busy || readOnly,
      onChoose: () => renameFolder(currentFolder),
    });
  // The labelled way into the keyboard folder move (WCAG 2.5.7's alternative to dragging a
  // folder): it opens the same controls as the Help panel, with this folder already chosen.
  if (!inShared && currentFolder)
    headItems.push({
      id: "moveFolder",
      label: translateNow("interface.VaultLibrary.moveFolderItem"),
      disabled: busy || readOnly,
      onChoose: () => {
        setFolderToMoveId(currentFolder.id);
        setFolderDestinationId("");
        setShowHelp(true);
        setFocusFolderMove(true);
      },
    });
  if (!inShared && !currentFolder && profile) {
    headItems.push({
      id: "rename",
      label: t("rename.profile.action", { name: profile.displayName }),
      disabled: busy || readOnly,
      onChoose: () =>
        setRenameTarget({
          kind: "profile",
          id: profile.id,
          name: profile.displayName,
        }),
    });
    if (bridge.updateProfileDetails)
      headItems.push({
        id: "details",
        label: translateNow("personDetails.edit"),
        disabled: busy,
        onChoose: () => {
          setDetailsFor({ profileId: profile.id });
          openSecurity();
        },
      });
    if (bridge.hideProfile)
      headItems.push({
        id: "hide",
        label: t("hiddenPeople.hideFor", { name: profile.displayName }),
        // The last person shown cannot be hidden, as in Security.
        disabled: busy || readOnly || people.length <= 1,
        onChoose: () => setHidePersonAsk(profile),
      });
  }
  const headMenu =
    headItems.length > 0 ? (
      <MenuButton
        label={t("interface.VaultLibrary.moreFor", { name: locationTitle })}
        items={headItems}
        variant="icon"
      >
        <Icon name="more" />
      </MenuButton>
    ) : null;
  // The help panel the "?" opens under the search: the line that says how to move things, why
  // there is no video button where there is none, and moving a folder with the keyboard.
  const helpPanel = (
    <section
      id={helpPanelId}
      className="help-panel"
      aria-label={translateNow("interface.VaultLibrary.helpWithThisScreen")}
    >
      <p>
        {translateNow("interface.VaultLibrary.holdAndDragADocumentOrFolder")}
      </p>
      {cameraPlatform &&
        typeof bridge.videoStart === "function" &&
        !videoRecording && (
          <p className="video-unavailable">
            <span>{translateNow("interface.RecordDialog.unavailable")}</span>
            <button
              className="link-action"
              type="button"
              onClick={() => setWhyNoVideoOpen(true)}
            >
              {translateNow("interface.RecordDialog.why")}
            </button>
          </p>
        )}
      {folders.length > 0 && !inShared && (
        <section
          className="native-folder-move"
          aria-labelledby={`${helpPanelId}-move`}
        >
          <h3 id={`${helpPanelId}-move`}>
            {translateNow("interface.VaultLibrary.moveAFolderWithTheKeyboard")}
          </h3>
          <div>
            <label>
              {translateNow("interface.RecordDetails.folder")}
              <select
                value={folderToMoveId}
                onChange={(event) => {
                  setFolderToMoveId(event.target.value);
                  // The destination list excludes the chosen folder.
                  setFolderDestinationId("");
                }}
              >
                <option value="">
                  {translateNow("interface.VaultLibrary.chooseAFolder")}
                </option>
                {folders.map((folder) => (
                  <option value={folder.id} key={folder.id}>
                    {folder.name}
                  </option>
                ))}
              </select>
            </label>
            <label>
              {translateNow("interface.VaultLibrary.destination")}
              <select
                ref={folderDestinationRef}
                value={folderDestinationId}
                onChange={(event) => setFolderDestinationId(event.target.value)}
              >
                <option value="">{topLevelName(profileId, people)}</option>
                {folderDestinations.map((folder) => (
                  <option value={folder.id} key={folder.id}>
                    {folder.name}
                  </option>
                ))}
              </select>
            </label>
            <button
              className="button"
              type="button"
              disabled={busy || readOnly || !folderToMoveId}
              onClick={() => void moveFolder()}
            >
              {translateNow("interface.VaultLibrary.moveFolder")}
            </button>
          </div>
        </section>
      )}
    </section>
  );
  // Read with the heading when it takes focus: where the reader is, with what
  // the place holds, in words a screen reader says plainly (#121).
  const documentCount = translateNow("interface.count.documents", {
    count: visibleRecords.length,
  });
  const locationSummary = inShared
    ? translateNow("library.location.documents", {
        place: rootLocationTitle,
        documents: documentCount,
      })
    : translateNow("library.location.summary", {
        place: folderPath(
          folderById,
          currentFolder?.id ?? null,
          rootLocationTitle,
        ),
        folders: translateNow("interface.count.folders", {
          count: visibleFolders.length,
        }),
        documents: documentCount,
      });
  // The page behind a dialog (the title bar, the section tabs and the body) is inert while any of
  // these is open: one list for the three, so that a new dialog is added once.
  const behindDialog = Boolean(
    activeRecord ||
      readerRecordId ||
      confirmation ||
      renameTarget ||
      addFileOpen ||
      cameraOpen ||
      videoUiOpen ||
      profileDialogOpen ||
      clinicDialogOpen ||
      folderToHide ||
      confirmHideDamaged ||
      hidePersonAsk ||
      recoverySetup,
  );
  const searchLabel = inShared
    ? translateNow("interface.VaultLibrary.searchSharedWithMe")
    : currentFolder
      ? translateNow("interface.VaultLibrary.searchThisFolderAndItsSubfolders")
      : translateNow("interface.search.all", { location: rootLocationTitle });
  // #732: where the box is too narrow for the hint (large text, App zoom, a long name), its words
  // go above the box, where they can wrap, instead of being cut off inside it. Shared with me on a
  // narrow window keeps #723's rule as well.
  const hintCut = useSearchHintCut(searchBox, searchLabel);
  const hintAbove = hintCut || (inShared && narrowForHint);

  return (
    <div
      ref={libraryRef}
      className={`evaluation-page native-vault-page ${section === "notifications" ? "native-notifications-open" : "native-library-page"}`}
      inert={covered}
    >
      {/* Polite, but not a second status line: the library has one. While
          Rename is open it keeps what it said: news is not about the dialog,
          and is read out a moment after Rename closes (#121). */}
      <p className="sr-only" aria-live="polite">
        {holdNews ? announcedBeforeRename.current : sharedAnnouncement}
      </p>
      {evaluationBuild ? (
        <div
          className="evaluation-banner"
          role="note"
          inert={renaming}
          aria-hidden={renaming || undefined}
        >
          <strong>{translateNow("frame.banner.title")}</strong>
          <span>
            {translateNow(
              "interface.VaultLibrary.filesAndRecordDetailsAreEncryptedAnd",
            )}
          </span>
        </div>
      ) : (
        // A release build keeps where the files are as a plain line: no title, no warning colours.
        <p
          className="library-device-note"
          inert={renaming}
          aria-hidden={renaming || undefined}
        >
          {translateNow(
            "interface.VaultLibrary.filesAndRecordDetailsAreEncryptedAnd",
          )}
        </p>
      )}
      <div className="page-wrap">
        <section
          className="app-window"
          aria-label={translateNow(
            "interface.VaultLibrary.myCarlosEncryptedRecordLibrary",
          )}
        >
          <header
            className="titlebar"
            aria-hidden={renaming || undefined}
            inert={behindDialog}
          >
            <span className="window-title">
              {/* The logo is decoration: the name beside it says what it is. */}
              <span className="titlebar-logo">
                <img src={carlosLogo} alt="" width="24" height="24" />
              </span>
              <span className="window-title-word">myCarlos</span>
            </span>
            {/* The pill shows the vault's state, then the button. The button
                shows exactly the words it is named by, "Lock now", so voice
                control's "click Lock now" works in every language and the
                visible label is the whole name (WCAG 2.5.3); the state is
                plain text beside it, not part of the button (#121, #149). */}
            {/* The Notifications button: a bell, the word and what waits for the patient, one
                number. Light green like the lock pill when nothing waits, dark green when something
                does. Its name starts with the visible word ("Notifications, 3 waiting", WCAG 2.5.3);
                the badge is hidden from readers, the name already carries it. */}
            <button
              className={
                waitingCount > 0
                  ? "native-bell-button waiting"
                  : "native-bell-button"
              }
              type="button"
              aria-current={section === "notifications" ? "page" : undefined}
              aria-label={
                waitingCount > 0
                  ? translateNow("notificationsPage.bellWaiting", {
                      count: waitingCount,
                    })
                  : translateNow("notificationsPage.bell")
              }
              onClick={() => {
                setSection("notifications");
              }}
            >
              <Icon name="bell" />
              <span className="native-bell-word">
                {translateNow("notificationsPage.bell")}
              </span>
              {waitingCount > 0 && (
                <span className="native-bell-count" aria-hidden="true">
                  {bellCountText(waitingCount)}
                </span>
              )}
            </button>
            <span className="unlock-pill native-lock-pill">
              <Icon name="lock-open" />
              <span className="native-lock-state">
                {translateNow("library.lock.unlocked")}
                {/* The trailing space keeps the pill's text "Unlocked · Lock
                    now" for anything that reads it whole; the flex gap
                    draws the visible space. */}
                <span aria-hidden="true">{" · "}</span>
              </span>
              <button
                className="native-lock-button"
                type="button"
                onClick={() => void lockAndConceal()}
              >
                {translateNow("security.lockNow")}
              </button>
            </span>
          </header>

          {/* On narrow windows, where the sidebar is hidden: a row of
              tabs instead of a dropdown (#67). */}
          <nav
            className="mobile-section-picker native-section-tabs"
            aria-label={translateNow("interface.VaultLibrary.section")}
            aria-hidden={renaming || undefined}
            inert={behindDialog}
          >
            {(computer ? [...PHONE_TABS, AI_TAB] : PHONE_TABS).map(
              ([value, label]) => (
                <button
                  key={value}
                  type="button"
                  aria-current={
                    section === value ||
                    (value === "records" && inShared) ||
                    (value === "security" &&
                      (section === "hidden" || section === "history")) ||
                    (value === "preferences" && section === "notices")
                      ? "page"
                      : undefined
                  }
                  onClick={() => {
                    if (value === "security") return openSecurity();
                    // The records are a place: their heading takes focus (#121).
                    if (value === "records")
                      openedPlace(
                        placeKey("records", profileId, currentFolderId),
                      );
                    setSection(value);
                  }}
                >
                  {value === "records" && sharedNew
                    ? translateNow("interface.tab.withNew", {
                        section: translateNow(label),
                        new: translateNow("interface.count.new", {
                          count: sharedNew,
                        }),
                      })
                    : translateNow(label)}
                </button>
              ),
            )}
          </nav>

          <div
            className="app-body"
            aria-hidden={renaming || undefined}
            inert={behindDialog}
          >
            <LibrarySidebar
              people={people}
              profileId={profileId}
              section={section}
              currentFolderId={currentFolderId}
              folders={peopleFolders}
              records={peopleRecords}
              disabled={busy || readOnly}
              drag={drag}
              hiddenFromShared={
                section === "hidden" &&
                hiddenLocationProfileId === sharedProfileId
              }
              onOpenPerson={openPerson}
              onOpenFolder={(person, folderId) => openPerson(person, folderId)}
              sharedNew={sharedNew}
              vaultTotals={{
                documents: snapshot.records.filter((record) => !record.hidden)
                  .length,
                folders: snapshot.folders.length,
              }}
              addActions={addActions}
              onOpenShared={openShared}
              onOpenSecurity={openSecurity}
              onOpenPreferences={() => setSection("preferences")}
              onOpenAi={computer ? () => setSection("ai") : undefined}
            />

            {(section === "records" || inShared) && (
              <main
                className={dropClass(
                  `library-main${!inShared && profile && !currentFolder ? " native-person-location" : ""}`,
                  `pane:${currentFolderId ?? "root"}`,
                )}
                // Shared with me and recursive search results take no pane
                // drops: dropping where a drag began must not move the file.
                onDragOver={
                  inShared || normalizedQuery
                    ? undefined
                    : (event) =>
                        dragOver(event, `pane:${currentFolderId ?? "root"}`)
                }
                onDrop={
                  inShared || normalizedQuery
                    ? undefined
                    : (event) => dropInto(event, currentFolderId)
                }
              >
                <p
                  className="sr-only"
                  aria-live="polite"
                  aria-atomic="true"
                  data-search-status
                >
                  {searchAnnouncement}
                </p>
                <div className="native-profile-row">
                  {/* Shared with me is no one's: no person's path above it. */}
                  {inShared ? (
                    <strong>
                      {translateNow("interface.LibrarySidebar.sharedWithMe")}
                    </strong>
                  ) : (
                    <>
                      <button
                        className={dropClass(
                          "breadcrumb native-breadcrumb",
                          "breadcrumb:root",
                        )}
                        type="button"
                        onDragOver={(event) =>
                          dragOver(event, "breadcrumb:root")
                        }
                        onDrop={(event) => dropInto(event, null)}
                        onClick={() => openPerson(profileId, null)}
                      >
                        {profile ? personFolderName(profile, people) : ""}
                      </button>
                      {currentFolder && (
                        <>
                          <span aria-hidden="true">›</span>
                          <strong>{currentFolder.name}</strong>
                        </>
                      )}
                    </>
                  )}
                  {/* On a phone, where the sidebar is hidden: the same
                      top-level folders, the people and Shared with me. */}
                  <nav
                    className="native-top-level-narrow"
                    aria-label={translateNow("sidebar.label")}
                  >
                    {people.map((person) => (
                      <button
                        key={person.id}
                        className="button"
                        type="button"
                        aria-current={
                          !inShared && person.id === profileId
                            ? "page"
                            : undefined
                        }
                        onClick={() => openPerson(person.id)}
                      >
                        <Icon name="folder" />{" "}
                        {personFolderName(person, people)}
                      </button>
                    ))}
                    <button
                      className="button"
                      type="button"
                      aria-current={inShared ? "page" : undefined}
                      onClick={openShared}
                    >
                      <Icon name="letter" />
                      {translateNow("interface.LibrarySidebar.sharedWithMe")}
                      {sharedNew > 0 &&
                        " (" +
                          translateNow("interface.count.new", {
                            count: sharedNew,
                          }) +
                          ")"}
                    </button>
                  </nav>
                </div>
                <div className="main-head">
                  <div>
                    <div className="head-title-row">
                      <h1
                        ref={pageHeadingRef}
                        tabIndex={-1}
                        // While a search is on, the line under it, which counts
                        // what was found, not what the place holds.
                        aria-describedby={
                          normalizedQuery ? locationCountId : locationSummaryId
                        }
                      >
                        {locationTitle}
                      </h1>
                      {headMenu}
                      <div className="phone-add">{addActions}</div>
                    </div>
                    {/* Only the heading's description: the line under it
                        shows the same counts. */}
                    <p
                      className="sr-only"
                      id={locationSummaryId}
                      aria-hidden="true"
                    >
                      {locationSummary}
                    </p>
                    <p id={locationCountId}>
                      {inShared
                        ? normalizedQuery
                          ? translateNow("interface.count.found", {
                              items: translateNow("interface.count.documents", {
                                count: visibleRecords.length,
                              }),
                            })
                          : translateNow("interface.count.documents", {
                              count: visibleRecords.length,
                            })
                        : translateNow(
                            normalizedQuery
                              ? "interface.count.foundInLocation"
                              : "interface.count.inLocation",
                            {
                              folders: translateNow("interface.count.folders", {
                                count: visibleFolders.length,
                              }),
                              documents: translateNow(
                                "interface.count.documents",
                                { count: visibleRecords.length },
                              ),
                            },
                          )}
                    </p>
                    {/* Where this is: the top of the person's records, or inside a folder. */}
                    <span className="native-location-chip">
                      {currentFolder
                        ? translateNow("interface.VaultLibrary.insideFolder")
                        : translateNow("interface.VaultLibrary.topLevel")}
                    </span>
                  </div>
                </div>
                {/* On a wide window everything below the head scrolls in this region: the notices
                    (including the add-video status), the search (it sticks
                    to the top of the region) and the list, while the title bar, the sidebar, the
                    path and the head with its actions stay in view (styles.css, "fits the
                    window"). A phone's page scrolls as a whole. */}
                <div className="library-list-scroll" ref={listRegionRef}>
                  {cameraPlatform !== "ios" && addVideo?.canAdd && (
                    <AddVideoStatus add={addVideo} />
                  )}

                  {inShared && (
                    <p className="purpose-note native-shared-intro">
                      <Icon name="info" />
                      <span>
                        {computer
                          ? translateNow(
                              "interface.VaultLibrary.filesYouOpenWithMyCarlosArriveHere",
                            )
                          : translateNow(
                              "interface.VaultLibrary.filesYouShareToMyCarlosFromAnother",
                            )}{" "}
                        {people.length > 1
                          ? translateNow(
                              "interface.VaultLibrary.theyAreInNoOnesRecordsUntil",
                            )
                          : translateNow(
                              "interface.VaultLibrary.moveThemIntoYourFoldersWheneverYou",
                            )}
                      </span>
                    </p>
                  )}

                  {showFolderForm && !inShared && (
                    <form
                      className="native-inline-form"
                      onSubmit={submitFolder}
                    >
                      <label>
                        {translateNow("rename.label.folder")}
                        <input
                          autoFocus
                          required
                          maxLength={NAME_INPUT_MAX_LENGTH}
                          value={folderName}
                          onChange={(event) =>
                            setFolderName(event.target.value)
                          }
                        />
                      </label>
                      {nameTooLong(folderName) && (
                        <p role="alert">
                          {translateNow("create.profile.tooLong")}
                        </p>
                      )}
                      <button
                        className="button primary"
                        disabled={
                          busy ||
                          readOnly ||
                          !folderName.trim() ||
                          nameTooLong(folderName)
                        }
                      >
                        {translateNow("interface.VaultLibrary.create")}
                      </button>
                      <button
                        className="button"
                        type="button"
                        onClick={() => setShowFolderForm(false)}
                      >
                        {translateNow("common.cancel")}
                      </button>
                    </form>
                  )}

                  {snapshot.recovery === "lostObjects" && (
                    <div className="purpose-note warning" role="alert">
                      <Icon name="info" />
                      <span>
                        <strong>
                          {translateNow(
                            "interface.VaultLibrary.changesArePaused",
                          )}
                        </strong>{" "}
                        {translateNow(
                          "interface.VaultLibrary.someEncryptedFilesAreMissingFromThis",
                        )}
                      </span>
                      <button
                        className="button"
                        type="button"
                        disabled={busy}
                        onClick={() => setConfirmHideDamaged(true)}
                      >
                        {translateNow(
                          "interface.VaultLibrary.hideDamagedDocuments",
                        )}
                      </button>
                    </div>
                  )}
                  {snapshot.recovery === "unreadableSlot" && (
                    <div className="purpose-note warning" role="alert">
                      <Icon name="info" />
                      <span>
                        <strong>
                          {translateNow(
                            "interface.VaultLibrary.changesArePaused",
                          )}
                        </strong>{" "}
                        {translateNow(
                          "interface.VaultLibrary.someOfTheVaultsFilesCouldNot",
                        )}
                      </span>
                    </div>
                  )}
                  {snapshot.recovery === "writeFailed" && (
                    <div className="purpose-note warning" role="alert">
                      <Icon name="info" />
                      <span>
                        <strong>
                          {translateNow(
                            "interface.VaultLibrary.changesArePaused",
                          )}
                        </strong>{" "}
                        {translateNow(
                          "interface.VaultLibrary.myCarlosCouldNotSaveAChangeTo",
                        )}
                      </span>
                    </div>
                  )}
                  {/* Check for new documents sits to the right of the search box when the row
                    has room; otherwise it goes under the box (#84 large text). */}
                  <div className="library-search-row" ref={searchRowRef}>
                    <label
                      ref={setSearchBox}
                      className={
                        hintAbove ? "search search-words-above" : "search"
                      }
                    >
                      <Icon name="search" />
                      <span className={hintAbove ? "search-words" : "sr-only"}>
                        {searchLabel}
                      </span>
                      <input
                        type="search"
                        value={query}
                        onChange={(event) => {
                          const value = event.target.value;
                          setQuery(value);
                          setSearchRequest(
                            value.trim() || query.trim()
                              ? { query: value, location: searchLocation }
                              : null,
                          );
                        }}
                        placeholder={hintAbove ? undefined : searchLabel}
                      />
                    </label>
                    <MenuButton
                      label={translateNow("interface.VaultLibrary.sortBy")}
                      buttonName={`${translateNow("interface.VaultLibrary.sortBy")}: ${translateNow(SORT_CHOICES.find(([value]) => value === sort)?.[1] ?? SORT_CHOICES[0][1])}`}
                      items={SORT_CHOICES.map(([value, label]) => ({
                        id: value,
                        label: translateNow(label),
                        checked: sort === value,
                        onChoose: () => setSort(value),
                      }))}
                      align="end"
                    >
                      <span>
                        {translateNow("interface.VaultLibrary.sortBy")}:{" "}
                        {translateNow(
                          SORT_CHOICES.find(([value]) => value === sort)?.[1] ??
                            SORT_CHOICES[0][1],
                        )}
                      </span>
                      <span aria-hidden="true">▾</span>
                    </MenuButton>
                    <MenuButton
                      label={translateNow(
                        "interface.VaultLibrary.chooseRecordView",
                      )}
                      buttonName={`${translateNow("interface.VaultLibrary.view")}: ${translateNow(view === "list" ? "interface.VaultLibrary.list" : "interface.VaultLibrary.grid")}`}
                      items={[
                        {
                          id: "list",
                          label: translateNow("interface.VaultLibrary.list"),
                          icon: "list",
                          checked: view === "list",
                          onChoose: () => setView("list"),
                        },
                        {
                          id: "grid",
                          label: translateNow("interface.VaultLibrary.grid"),
                          icon: "grid",
                          checked: view === "grid",
                          onChoose: () => setView("grid"),
                        },
                      ]}
                      align="end"
                    >
                      <span>
                        {translateNow("interface.VaultLibrary.view")}:{" "}
                        {translateNow(
                          view === "list"
                            ? "interface.VaultLibrary.list"
                            : "interface.VaultLibrary.grid",
                        )}
                      </span>
                      <span aria-hidden="true">▾</span>
                    </MenuButton>
                    {clinicChoices.length > 0 && (
                      <div className="native-clinic-filter">
                        <span className="native-sort-label" id={clinicLabelId}>
                          {translateNow("library.filter.clinicLabel")}
                        </span>
                        <select
                          aria-labelledby={clinicLabelId}
                          value={activeClinicId}
                          onChange={(event) =>
                            setClinicFilter({
                              place: clinicPlace,
                              id: event.target.value,
                            })
                          }
                        >
                          <option value="">
                            {translateNow("library.filter.allClinics")}
                          </option>
                          {clinicChoices.map((choice) => (
                            <option value={choice.id} key={choice.id}>
                              {choice.label}
                            </option>
                          ))}
                        </select>
                      </div>
                    )}
                    {/* Not in Shared with me: the row needs the room for the search box's hint,
                        and the panel's folder move is not offered there. */}
                    {!inShared && (
                      <button
                        className="button help-button"
                        type="button"
                        // The name starts with the word the button shows (WCAG 2.5.3).
                        aria-label={translateNow(
                          "interface.VaultLibrary.helpButtonName",
                        )}
                        aria-expanded={showHelp}
                        aria-controls={showHelp ? helpPanelId : undefined}
                        onClick={() => setShowHelp((now) => !now)}
                      >
                        {translateNow("interface.VaultLibrary.help")}
                      </button>
                    )}
                    {inShared && (
                      <PortalDocuments
                        compact
                        bridge={bridge}
                        snapshot={snapshot}
                        busy={busy || portalBusy}
                        working={portalBusy}
                        readOnly={readOnly}
                        run={runPortal}
                        waits={approvalWaits}
                        refresh={refresh}
                        setNotice={setPortalNotice}
                      />
                    )}
                  </div>
                  {showHelp && !inShared && helpPanel}

                  {showNewOnly && (
                    <ClinicNewStrip
                      count={newCount}
                      clinics={newClinics}
                      showing
                      onShowAll={() => {
                        setShowNewOnly(false);
                        window.requestAnimationFrame(() =>
                          pageHeadingRef.current?.focus(),
                        );
                      }}
                      onMarkAllSeen={() => void markAllSeen()}
                    />
                  )}

                  {/* Requests from a clinic (#282): shows nothing until a linked clinic offers
                      sending or something was sent. */}
                  {inShared && (
                    <ClinicRequests
                      bridge={bridge}
                      linked={(snapshot.portalLinks ?? []).some(
                        (link) => link.clinicApproved && !link.incomplete,
                      )}
                      readOnly={readOnly}
                      busy={busy}
                    />
                  )}

                  {selectedIds.length > 0 && (
                    <div className="bulkbar" role="status">
                      <strong>
                        {translateNow("interface.count.selected", {
                          count: selectedIds.length,
                        })}
                      </strong>
                      <span>
                        {translateNow(
                          "interface.VaultLibrary.moveTheSelectedDocuments",
                        )}
                      </span>
                      <div className="bulk-actions native-move-actions">
                        {inShared ? (
                          <MoveTargetSelect
                            label={translateNow(
                              "interface.VaultLibrary.moveSelectedTo",
                            )}
                            targets={moveTargets}
                            value={sharedTarget || `${profile?.id ?? ""}|`}
                            onChange={setSharedTarget}
                          />
                        ) : (
                          <select
                            aria-label={translateNow(
                              "interface.VaultLibrary.moveSelectedTo",
                            )}
                            value={moveFolderId}
                            onChange={(event) =>
                              setMoveFolderId(event.target.value)
                            }
                          >
                            <option value="">
                              {topLevelName(profileId, people)}
                            </option>
                            {folders.map((folder) => (
                              <option value={folder.id} key={folder.id}>
                                {folder.name}
                              </option>
                            ))}
                          </select>
                        )}
                        <button
                          type="button"
                          disabled={busy || readOnly}
                          onClick={() => {
                            if (!inShared) return void moveSelected();
                            const { profileId: to, folderId } = parseMoveTarget(
                              sharedTarget || `${profile?.id ?? ""}|`,
                            );
                            moveToPerson(selectedIds, to, folderId);
                          }}
                        >
                          {translateNow("interface.RecordDetails.move")}
                        </button>
                        <button
                          type="button"
                          onClick={() => setSelectedIds([])}
                        >
                          {translateNow("interface.VaultLibrary.clear")}
                        </button>
                      </div>
                    </div>
                  )}
                  <p className="status-line" role="status" aria-live="polite">
                    {notice}
                  </p>

                  <LibraryItems
                    view={view}
                    suggestionFor={renderSuggestion}
                    folders={visibleFolders}
                    records={visibleRecords}
                    selectedIds={selectedIds}
                    disabled={busy || readOnly}
                    searching={Boolean(query)}
                    folderLocation={
                      normalizedQuery
                        ? (folder) =>
                            folderPath(
                              folderById,
                              folder.parentId,
                              rootLocationTitle,
                            )
                        : undefined
                    }
                    recordLocation={
                      normalizedQuery
                        ? (record) =>
                            recordPath(folderById, record, rootLocationTitle)
                        : undefined
                    }
                    unavailableLabel={
                      snapshot.recovery === "unreadableSlot"
                        ? translateNow("interface.VaultLibrary.fileUnavailable")
                        : translateNow(
                            "interface.VaultLibrary.damagedFileMissing",
                          )
                    }
                    drag={drag}
                    recordDragItem={recordDragItem}
                    folderCount={folderCount}
                    onOpenFolder={(folderId) => openPerson(profileId, folderId)}
                    onOpenRecord={(recordId) => {
                      // The details dialog repeats the notice. One left over from
                      // an earlier operation would read as being about this record.
                      setNotice("");
                      setActiveRecordId(recordId);
                      markOpened(recordId);
                    }}
                    onRenameFolder={renameFolder}
                    onHideFolder={
                      bridge.hideFolder ? setFolderToHide : undefined
                    }
                    onToggleSelected={toggleSelected}
                  />
                </div>
              </main>
            )}

            {section === "hidden" && (
              <HiddenDocuments
                leftOutIds={leftOutIds}
                records={hiddenRecords}
                rootName={hiddenScopeName}
                onBack={backToSecurity}
                focusOnOpen
                folderNameById={folderNameById}
                busy={busy}
                readOnly={readOnly}
                notice={notice}
                onRestore={unhideRecord}
                hiddenFolders={hiddenFoldersHere}
                folderLocation={hiddenFolderLocation}
                onRestoreFolder={
                  bridge.restoreFolder ? restoreFolder : undefined
                }
              />
            )}

            {section === "history" && (
              <AuditHistory
                bridge={bridge}
                onBack={backFromHistoryToSecurity}
                onLock={lockAndConceal}
              />
            )}

            {section === "preferences" && (
              <PreferencesSettings
                onOpenNotices={() => setSection("notices")}
              />
            )}

            {section === "notices" && (
              <OpenSourceNotices onBack={() => setSection("preferences")} />
            )}

            {section === "notifications" && (
              <NotificationsPage
                headingRef={notificationsHeadingRef}
                notice={notice}
                newMarkerUnavailable={newMarkerUnavailable}
                onRetryNewMarker={() => void retryNewMarker()}
                retryingNewMarker={retryingNewMarker || busy}
                onBack={() => {
                  openedPlace(placeKey("records", profileId, currentFolderId));
                  setSection("records");
                }}
                needsYou={[
                  ...(detailsReminder
                    ? [
                        <div
                          key="details"
                          className="native-details-reminder"
                          role="note"
                          aria-label={translateNow("personDetails.setup")}
                        >
                          <p>
                            {translateNow("personDetails.reminder", {
                              name: detailsReminder.displayName,
                            })}
                          </p>
                          <button
                            className="button primary"
                            type="button"
                            disabled={busy}
                            onClick={() => {
                              setDetailsFor({ profileId: detailsReminder.id });
                              openSecurity();
                            }}
                          >
                            {translateNow("personDetails.edit")}
                          </button>
                          <button
                            className="button quiet"
                            type="button"
                            onClick={() =>
                              setDetailsNotNow((ids) => [
                                ...ids,
                                detailsReminder.id,
                              ])
                            }
                          >
                            {translateNow("personDetails.notNow")}
                          </button>
                        </div>,
                      ]
                    : []),
                  ...(backupReminder
                    ? [
                        <BackupReminderNote
                          key="backup"
                          reminder={backupReminder}
                          device={backupDevice}
                          busy={busy}
                          onMake={() => {
                            setFocusBackup(true);
                            openSecurity();
                          }}
                          onNotNow={() =>
                            void run(async () => {
                              await bridge.snoozeBackupReminder?.();
                              await refresh();
                              // The note is gone: say so, and keep the place.
                              setNotice(
                                deferredText(() =>
                                  translateNow("backupReminder.postponed", {
                                    days: SNOOZE_DAYS,
                                  }),
                                ),
                              );
                              notificationsHeadingRef.current?.focus();
                            })
                          }
                        />,
                      ]
                    : []),
                  ...(recoveryKeyMissing
                    ? [
                        <div key="recovery" className="purpose-note warning">
                          <Icon name="info" />
                          <span>
                            <strong>
                              {translateNow(
                                "interface.VaultLibrary.noRecoveryKeyYet",
                              )}
                            </strong>{" "}
                            {translateNow(
                              "interface.VaultLibrary.ifYouForgetYourPassphraseWithoutOne",
                            )}
                          </span>
                          <button
                            className="button primary"
                            type="button"
                            disabled={busy}
                            onClick={() =>
                              setRecoverySetup({ required: false })
                            }
                          >
                            {translateNow("security.recoveryKey.setUp")}
                          </button>
                        </div>,
                      ]
                    : []),
                ]}
                newDocuments={{
                  documents: newRecords.map(notificationDocument),
                  busy,
                  onOpen: openFromNotifications,
                  onClear: (recordId) =>
                    void run(async () => {
                      await bridge.markSeen?.([recordId]);
                      await refresh();
                      // The row is gone: keep the place at the page's heading.
                      window.requestAnimationFrame(() =>
                        notificationsHeadingRef.current?.focus(),
                      );
                    }),
                  onClearAll: () => void markAllSeen(),
                  onShowInList: showNewDocuments,
                }}
                cleared={{
                  // Delivered by a clinic and no longer new: derived, nothing new is stored.
                  documents: snapshot.records
                    .filter(
                      (record) =>
                        !newMarkerUnavailable &&
                        record.newMarkerEligible === true &&
                        record.isNew !== true &&
                        !record.hidden,
                    )
                    .map(notificationDocument),
                  onOpen: openFromNotifications,
                }}
                putOff={[
                  ...(backupReminder === null &&
                  !readOnly &&
                  snapshot.backupReminder?.snoozedUntilDay !== undefined &&
                  snapshot.backupReminder.snoozedUntilDay > dayOf(Date.now())
                    ? [
                        translateNow("notificationsPage.backupReturns", {
                          date: new Date(
                            dayStartMs(snapshot.backupReminder.snoozedUntilDay),
                          ).toLocaleDateString(undefined, { timeZone: "UTC" }),
                        }),
                      ]
                    : []),
                  ...people
                    .filter((person) => detailsNotNow.includes(person.id))
                    .map((person) =>
                      translateNow("notificationsPage.detailsLater", {
                        name: person.displayName,
                      }),
                    ),
                ]}
              />
            )}

            {section === "ai" && computer && (
              <AiSettings
                aiStatus={aiStatus}
                onAiStatus={setAiStatus}
                cloudAi={cloudAiBuild() ? cloudAiNativeBridge : null}
                onOpenAiHelperNotice={() => openAiNotice({ before: null })}
              />
            )}

            {section === "security" && (
              <SecuritySettings
                clinicDocuments={
                  <PortalDocuments
                    showCheck={false}
                    bridge={bridge}
                    snapshot={snapshot}
                    busy={busy || portalBusy}
                    working={portalBusy}
                    readOnly={readOnly}
                    run={runPortal}
                    poll={pollApproval}
                    waits={approvalWaits}
                    refresh={refresh}
                    setNotice={setPortalNotice}
                    dialogHost={clinicDialogHost}
                    onDialogChange={setClinicDialogOpen}
                  />
                }
                busy={busy}
                readOnly={readOnly}
                notice={notice}
                autoLockMinutes={autoLockMinutes}
                onAutoLockMinutes={onAutoLockMinutes}
                onLock={lockAndConceal}
                onChangePassphrase={changePassphrase}
                onCreateProfile={createProfile}
                dialogHost={profileDialogHost}
                onDialogChange={setProfileDialogOpen}
                hiddenCount={hiddenRecords.length + hiddenFoldersHere.length}
                focusHiddenEntry={returnFocusToHidden}
                focusAuditEntry={returnFocusToHistory}
                hiddenScopeName={hiddenScopeName}
                onOpenHidden={() => setSection("hidden")}
                onOpenAuditHistory={() => {
                  setReturnFocusToHistory(false);
                  setSection("history");
                }}
                people={people}
                onUpdateProfileDetails={
                  bridge.updateProfileDetails ? updateProfileDetails : undefined
                }
                detailsFor={detailsFor}
                focusBackup={focusBackup}
                recoveryKeySetAtMs={snapshot.recoveryKeySetAtMs ?? null}
                recoveryKeyLabel={snapshot.recoveryKeyLabel ?? null}
                oldBackupsGuide={oldBackupsGuide}
                sizesIn1024s={sizesIn1024s}
                onOldBackupsGuideDone={() => setOldBackupsGuide(null)}
                onSaveBackup={saveBackup}
                onHandOver={() => setHandover("export")}
                focusHandover={handoverFocus}
                onAddFromFile={() => setHandover("import")}
                onSetUpNewVault={onSetUpNewVault}
                hiddenPeople={snapshot.hiddenProfiles}
                onHidePerson={bridge.hideProfile ? hidePerson : undefined}
                onRestorePerson={
                  bridge.restoreProfile ? restorePerson : undefined
                }
                onHandOverHidden={(person) => {
                  setHandoverHidden({
                    id: person.id,
                    displayName: person.displayName,
                    createdAtMs: 0,
                  });
                  setHandover("export");
                }}
                onBackupSize={backupSize}
                onSpeedTest={() => bridge.benchmarkKdf()}
                showSpeedTest={speedTestInBuild}
                onSetUpRecoveryKey={() => setRecoverySetup({ required: false })}
              />
            )}
          </div>

          {recoverySetup && (
            <RecoveryKeySetup
              bridge={bridge}
              initialKey={recoverySetup.initialKey}
              replacing={Boolean(snapshot.recoveryKeySetAtMs)}
              required={recoverySetup.required}
              offered={recoverySetup.offered}
              canPrint={canPrint}
              keyboardHints={keyboardHints}
              onKeyShown={({ exposed }) =>
                onUnfinishedRecoveryKey?.({
                  setAtMs: snapshot.recoveryKeySetAtMs ?? null,
                  ...(exposed && { exposed }),
                })
              }
              onDone={(stored, { exposed }) => {
                const replaced = Boolean(snapshot.recoveryKeySetAtMs);
                // Older backups still open with the old key. Only a kit that
                // may have been lost or seen makes them worth replacing, and
                // a vault that could not finish writing the key cannot save
                // a backup: the old ones are then kept until it can.
                const backups = !exposed
                  ? OLD_BACKUPS_ROUTINE
                  : stored.recovery
                    ? OLD_BACKUPS_KEEP
                    : OLD_BACKUPS_EXPOSED;
                if (replaced && exposed) setOldBackupsGuide({ step: "save" });
                const saved = replaced
                  ? message("interface.recovery.replaced", () => ({
                      backups: translateNow(backups),
                    }))
                  : message(
                      "interface.VaultLibrary.recoveryKeySavedKeepYourKitSomewhere",
                    );
                if (recoverySetup.offered) offerClosingRef.current = true;
                setRecoverySetup(null);
                setNotice("");
                // The setup is finished once the patient is told so. Until
                // then a lock leaves it unfinished, and the next unlock says
                // the key was saved.
                const tell = (message: UiText) => {
                  if (!mountedRef.current) return;
                  onUnfinishedRecoveryKey?.(null);
                  setDialogResult({ message, recordId: activeRecordId });
                };
                // Details typed at setup but not saved are said with it: the
                // dialog hid the vault's own notice.
                const said = recoverySetup.detailsNotSaved
                  ? joinText(saved, message("personDetails.notSaved"))
                  : saved;
                // As the confirmation returned it: so that what this screen
                // shows, and the next setup's record of the key it would
                // replace, is the vault with this key.
                void refresh(stored).then(() => tell(said));
                focusPageIfLost();
              }}
              onClose={(keyShown) => {
                onUnfinishedRecoveryKey?.(null);
                const offered = recoverySetup.offered;
                if (offered) offerClosingRef.current = true;
                setRecoverySetup(null);
                // An offer that was left before any key was shown: the
                // unlock's own result, which waited for the dialog.
                if (offered && !keyShown)
                  setDialogResult({
                    message: deferredText(() =>
                      translateNow("notice.unlocked"),
                    ),
                    recordId: activeRecordId,
                  });
                if (keyShown) {
                  setNotice("");
                  setDialogResult({
                    message: deferredText(() =>
                      snapshot.recoveryKeySetAtMs
                        ? translateNow(
                            "interface.VaultLibrary.recoveryKeySetupWasNotFinishedThe",
                          )
                        : translateNow(
                            "interface.VaultLibrary.recoveryKeySetupWasNotFinishedTheAlternative",
                          ),
                    ),
                    recordId: activeRecordId,
                  });
                }
                focusPageIfLost();
              }}
              onLocked={() => void lockAndConceal()}
              onLockAndLeave={onRequestLock ?? (() => void onLock())}
            />
          )}
          {fileUnderId &&
            (() => {
              const record = snapshot.records.find(
                (candidate) => candidate.id === fileUnderId,
              );
              const clinic = record?.clinicPatient;
              if (!record || !clinic) return null;
              return (
                <FileUnderDialog
                  documentName={record.displayName}
                  clinic={clinic}
                  people={people}
                  busy={busy}
                  onCancel={() => setFileUnderId(null)}
                  onConfirm={(to, saveDetails) => {
                    setFileUnderId(null);
                    const person = people.find((p) => p.id === to);
                    const fill =
                      saveDetails && person
                        ? fileUnderPlan(person, clinic).fill
                        : {};
                    moveToPerson(
                      [record.id],
                      to,
                      null,
                      Object.keys(fill).length > 0 && person
                        ? async () => {
                            // Only what the person had none of, and the rest as it was.
                            await bridge.updateProfileDetails!(to, {
                              fullName: fill.fullName ?? person.fullName,
                              birthDate: fill.birthDate ?? person.birthDate,
                              previousFullNames: person.previousFullNames,
                            });
                          }
                        : undefined,
                    );
                  }}
                />
              );
            })()}
          {arrivedFor && (
            <ArrivedWhileHiddenDialog
              name={arrivedFor.name}
              arrived={arrivedFor.arrived}
              onLeave={() => setArrivedFor(null)}
              onMove={() => {
                const { profileId: to, arrived } = arrivedFor;
                setArrivedFor(null);
                moveToPerson(
                  arrived.map((document) => document.recordId),
                  to,
                  null,
                );
              }}
            />
          )}
          {handover === "export" && (
            <ProfileExportDialog
              bridge={bridge}
              people={handoverHidden ? [handoverHidden] : people}
              sizesIn1024s={sizesIn1024s}
              // On a phone, leaving myCarlos to paste the key elsewhere locks the
              // vault and ends the key: no Copy there.
              canCopy={keyboardHints}
              onUnfinished={onUnfinishedHandover}
              // A person already hidden cannot be hidden again; otherwise the saved file offers it.
              onHidePerson={
                handoverHidden || !bridge.hideProfile
                  ? undefined
                  : (id) =>
                      hidePerson(id, () =>
                        setHandoverFocus((count) => count + 1),
                      )
              }
              onClose={() => {
                setHandover(null);
                setHandoverHidden(null);
              }}
              onLocked={() => {
                setHandover(null);
                setHandoverHidden(null);
                void lockAndConceal();
              }}
            />
          )}
          {handover === "import" && (
            <ProfileImportDialog
              bridge={bridge}
              sizesIn1024s={sizesIn1024s}
              onClose={() => setHandover(null)}
              onLocked={() => {
                setHandover(null);
                void lockAndConceal();
              }}
              onImported={() => void refresh()}
            />
          )}
          {renameTarget && (
            <RenameDialog
              target={renameTarget}
              readOnly={busy || readOnly}
              onSave={(name) =>
                saveName(name).catch((error: unknown) => {
                  if (mountedRef.current && isLockedError(error))
                    void lockAndConceal();
                  throw error;
                })
              }
              onClose={() => setRenameTarget(null)}
            />
          )}
          {addFileOpen && (
            <AddFileDialog
              choices={addChoices}
              onClose={() => setAddFileOpen(false)}
            />
          )}
          {cameraOpen && cameraPlatform && (
            <CameraDialog
              platform={cameraPlatform}
              whileAsking={cameraAsking}
              notice={notice}
              saving={busy}
              onUse={savePhoto}
              onClose={() => setCameraOpen(false)}
            />
          )}
          {recordOpen &&
            cameraPlatform &&
            typeof bridge.videoStart === "function" && (
              <RecordDialog
                platform={cameraPlatform}
                bridge={bridge}
                profileId={profileId}
                profileName={profile?.displayName}
                folderIds={currentFolderId ? [currentFolderId] : []}
                whileAsking={cameraAsking}
                holdLock={holdMedia}
                notice={notice}
                onSaved={recordSaved}
                onClose={() => setRecordOpen(false)}
              />
            )}
          {whyNoVideoOpen && (
            <VideoHelp onClose={() => setWhyNoVideoOpen(false)} />
          )}
          {activeRecord && shownVideo?.recordId === activeRecord.id && (
            <VideoViewer
              name={activeRecord.displayName}
              url={shownVideo.url}
              onPlaying={(playing) => {
                playingReleaseRef.current?.();
                playingReleaseRef.current = playing
                  ? (holdMedia?.() ?? null)
                  : null;
              }}
              onClose={closeVideo}
            />
          )}
          {pendingRecordings[0] && !recordOpen && (
            <RecordingRecovery
              recording={pendingRecordings[0]}
              busy={busy}
              onAnswer={(keep) => void answerRecording(keep)}
              onLater={() => setPendingRecordings([])}
            />
          )}
          {activeRecord && shownPhoto?.recordId === activeRecord.id && (
            <PhotoViewer
              name={activeRecord.displayName}
              url={shownPhoto.url}
              onClose={() => setShownPhoto(null)}
            />
          )}
          {activeRecord && unlocking?.recordId === activeRecord.id && (
            <UnlockPdfDialog
              name={unlocking.name}
              wrongTries={unlocking.wrongTries}
              busy={busy}
              onUnlock={unlockPdf}
              onCancel={() => setUnlocking(null)}
            />
          )}
          {activeRecord &&
            !renameTarget &&
            !fileUnderId &&
            !pendingAction &&
            !shownPhoto &&
            // The details dialog is later in the page than the player, so left up it would sit
            // over it: like a photo, a playing video replaces the details, which come back when
            // the player closes.
            shownVideo?.recordId !== activeRecord.id &&
            unlocking?.recordId !== activeRecord.id && (
              <RecordDetails
                record={activeRecord}
                suggestion={renderSuggestion(activeRecord)}
                folders={folders}
                topLevelLabel={topLevelName(activeRecord.profileId, people)}
                moveTargets={
                  inShared || people.length > 1 ? moveTargets : undefined
                }
                onFileUnder={
                  inShared &&
                  activeRecord.clinicPatient &&
                  people.length > 0 &&
                  bridge.updateProfileDetails
                    ? () => setFileUnderId(activeRecord.id)
                    : undefined
                }
                onMoveTo={(to, folderId) =>
                  to === activeRecord.profileId
                    ? void moveRecord(activeRecord.id, folderId)
                    : moveToPerson([activeRecord.id], to, folderId)
                }
                busy={busy}
                readOnly={readOnly}
                unreadable={snapshot.recovery === "unreadableSlot"}
                notice={notice}
                onClose={() => setActiveRecordId(null)}
                onRename={() =>
                  void run(async () => {
                    const photo =
                      !namedAsPdf(activeRecord.displayName) &&
                      (await bridge
                        .isPhoto(activeRecord.id)
                        .catch(() => false));
                    if (activeRecordIdRef.current !== activeRecord.id) return;
                    setRenameTarget({
                      kind: "document",
                      id: activeRecord.id,
                      name: activeRecord.displayName,
                      photo,
                    });
                  })
                }
                onMove={(folderId) => moveRecord(activeRecord.id, folderId)}
                onHide={() => hideRecord(activeRecord)}
                onExport={() =>
                  setConfirmation({
                    action: "export",
                    recordId: activeRecord.id,
                  })
                }
                onViewPhoto={
                  photoRecordId === activeRecord.id
                    ? () => void viewPhoto(activeRecord.id)
                    : undefined
                }
                onPlayVideo={
                  videoRecordId === activeRecord.id
                    ? () => void playVideo(activeRecord.id)
                    : undefined
                }
                locked={lockedPdfId === activeRecord.id}
                // Desktop only: phones cannot start the PDF helper yet.
                onUnlock={
                  lockedPdfId === activeRecord.id && computer
                    ? () =>
                        setUnlocking({
                          recordId: activeRecord.id,
                          name: activeRecord.displayName,
                          wrongTries: 0,
                        })
                    : undefined
                }
                onRead={
                  namedAsPdf(activeRecord.displayName)
                    ? () => {
                        setReaderShowsAid(false);
                        setReaderRecordId(activeRecord.id);
                        setActiveRecordId(null);
                      }
                    : undefined
                }
                onReadAid={
                  activeRecord.readingAid &&
                  namedAsPdf(activeRecord.displayName)
                    ? () => {
                        setReaderShowsAid(true);
                        setReaderRecordId(activeRecord.id);
                        setActiveRecordId(null);
                      }
                    : undefined
                }
                // Computers only: the text comes from the PDF helper.
                onAnonymize={
                  namedAsPdf(activeRecord.displayName) && computer
                    ? () => {
                        if (aiNoticeSeen) setAnonymizeRecordId(activeRecord.id);
                        else openAiNotice({ before: activeRecord.id });
                        setActiveRecordId(null);
                      }
                    : undefined
                }
              />
            )}
          {anonymizeRecord && !aiNotice && (
            <AnonymizePreview
              cloudAi={cloudAiBuild() ? cloudAiNativeBridge : null}
              record={anonymizeRecord}
              people={people}
              clinicNames={[
                ...(anonymizeRecord.verifiedClinicName
                  ? [anonymizeRecord.verifiedClinicName]
                  : []),
                ...(snapshot.portalLinks ?? []).flatMap((link) =>
                  link.clinicName ? [link.clinicName] : [],
                ),
              ]}
              readText={(password) =>
                bridge.documentText(anonymizeRecord.id, previewReadId, password)
              }
              cancelRead={() =>
                void bridge
                  .cancelDocumentText(previewReadId)
                  .catch(() => undefined)
              }
              knownDetails={() => bridge.recordKnownDetails(anonymizeRecord.id)}
              pickDestination={(ticket) =>
                bridge.pickTextExportDestination(anonymizeRecord.id, ticket)
              }
              saveText={(pickId, ticket, text, kept) =>
                bridge.exportTextToPicked(
                  pickId,
                  anonymizeRecord.id,
                  ticket,
                  text,
                  kept,
                )
              }
              copyText={(ticket, text, kept) =>
                bridge.copyTextExport(anonymizeRecord.id, ticket, text, kept)
              }
              exportHeader={translateNow("aiHelper.exportHeader")}
              onClose={() => setAnonymizeRecordId(null)}
            />
          )}
          {readerRecord &&
            androidPdfReader &&
            bridge.readAndroidPdf &&
            !readerShowsAid && (
              <AndroidDocumentReader
                record={readerRecord}
                read={(id, labels) =>
                  bridge.readAndroidPdf!(id, labels).catch((error: unknown) => {
                    if (mountedRef.current && isLockedError(error))
                      void lockAndConceal();
                    throw error;
                  })
                }
                cancel={() => bridge.cancelView()}
                onClose={() => setReaderRecordId(null)}
              />
            )}
          {readerRecord && iphonePdfReader && !readerShowsAid && (
            <IphoneDocumentReader
              record={readerRecord}
              read={(id, closeLabel) =>
                bridge.readNativePdf(id, closeLabel).catch((error: unknown) => {
                  if (mountedRef.current && isLockedError(error))
                    void lockAndConceal();
                  throw error;
                })
              }
              cancel={() => bridge.cancelView()}
              onClose={() => setReaderRecordId(null)}
            />
          )}
          {readerRecord &&
            ((!androidPdfReader && !iphonePdfReader) || readerShowsAid) && (
              <DocumentReader
                record={readerRecord}
                startWithAid={readerShowsAid}
                placeLabel={
                  readerRecord.folderIds
                    .map(
                      (id) => folders.find((folder) => folder.id === id)?.name,
                    )
                    .filter(Boolean)
                    .join(", ") ||
                  (people.some((person) => person.id === readerRecord.profileId)
                    ? topLevelName(readerRecord.profileId, people)
                    : translateNow("interface.LibrarySidebar.sharedWithMe"))
                }
                onSaveCopy={() => {
                  if (busy) return;
                  setNotice("");
                  setReaderCopyRecordId(readerRecord.id);
                  setConfirmation({
                    action: "export",
                    recordId: readerRecord.id,
                  });
                }}
                saveCopyBusy={busy}
                covered={confirmation?.recordId === readerRecord.id}
                notice={readerCopyRecordId === readerRecord.id ? notice : ""}
                onOpenOriginal={
                  androidPdfReader || iphonePdfReader
                    ? () => setReaderShowsAid(false)
                    : undefined
                }
                viewPage={(page, width, password) =>
                  bridge
                    .viewPage(readerRecord.id, page, width, password)
                    .catch((error: unknown) => {
                      if (mountedRef.current && isLockedError(error))
                        void lockAndConceal();
                      throw error;
                    })
                }
                cancelView={() =>
                  void bridge.cancelView().catch(() => undefined)
                }
                pageBoxes={
                  computer && bridge.pageBoxes
                    ? (page, span, password) =>
                        bridge.pageBoxes!(readerRecord.id, page, span, password)
                    : undefined
                }
                onClose={() => setReaderRecordId(null)}
                ai={
                  computer
                    ? {
                        model: localModel,
                        // Part B's whole-document text (#171). A locked PDF
                        // is refused there, which the panel says as a failure;
                        // passing the reader's document password is the model
                        // step's work.
                        loadText: () =>
                          bridge.documentText(readerRecord.id, readerReadId),
                        cancelText: () =>
                          void bridge
                            .cancelDocumentText(readerReadId)
                            .catch(() => undefined),
                        kept: {
                          recordId: readerRecord.id,
                          list: () => bridge.aiResults(readerRecord.id),
                          read: (resultId) =>
                            bridge.readAiResult(readerRecord.id, resultId),
                          save: (keptId, sources) =>
                            bridge.saveAiResult(
                              readerRecord.id,
                              keptId,
                              sources,
                            ),
                        },
                        // The model is added on the AI helper's own page.
                        onOpenPreferences: () => {
                          setReaderRecordId(null);
                          setSection("ai");
                        },
                        // The reader's Summary offers the notice (#355).
                        onOpenAiNotice: () => openAiNotice({ before: null }),
                        beforeFirstUse: beforeFirstAiUse,
                      }
                    : undefined
                }
              />
            )}
          {/* After the reader, so that it opens over it. */}
          {aiNotice && (
            <AiHelperNotice
              action={aiNotice.before || aiNotice.then ? "continue" : "close"}
              onThisDevice={aiNotice.onThisDevice}
              cloudSendAvailable={cloudAiBuild()}
              automaticNotice={
                aiNotice.before === null &&
                (aiNotice.onThisDevice || aiNotice.wasSkippingLocalNotice)
                  ? { skip: skipLocalAiNotice, onChange: changeLocalAiNotice }
                  : undefined
              }
              // Answers are kept with the document, in the vault (#212).
              answersKept
              onClose={() => {
                setAiNoticeSeen((seen) =>
                  aiNotice.onThisDevice ? "device" : (seen ?? "share"),
                );
                if (aiNotice.before) setAnonymizeRecordId(aiNotice.before);
                aiNotice.then?.();
                setAiNotice(null);
              }}
            />
          )}
          {hidePersonAsk && (
            <ConfirmDialog
              title={t("hiddenPeople.confirm.title", {
                name: hidePersonAsk.displayName,
              })}
              confirmLabel={t("hiddenPeople.confirm.hide", {
                name: hidePersonAsk.displayName,
              })}
              onConfirm={() => {
                const asked = hidePersonAsk;
                setHidePersonAsk(null);
                hidePerson(asked.id);
              }}
              onCancel={() => setHidePersonAsk(null)}
            >
              {t("hiddenPeople.confirm.body", {
                name: hidePersonAsk.displayName,
              })}
            </ConfirmDialog>
          )}
          {folderToHide && (
            <ConfirmDialog
              title={t("hiddenFolders.confirm", { name: folderToHide.name })}
              confirmLabel={t("hiddenFolders.hide")}
              onConfirm={() => hideFolder(folderToHide)}
              onCancel={() => setFolderToHide(null)}
            >
              <p>{t("hiddenFolders.confirmBody")}</p>
            </ConfirmDialog>
          )}
          {confirmHideDamaged && (
            <ConfirmDialog
              title={translateNow("interface.hideDamaged.title", {
                count: damagedCount,
              })}
              confirmLabel={translateNow("interface.RecordDetails.hide")}
              onConfirm={hideDamaged}
              onCancel={() => setConfirmHideDamaged(false)}
              details={
                damaged.length > 0 && (
                  // It scrolls when it is long, so it takes focus, to be
                  // scrolled with the keyboard. It is not read out with the
                  // dialog: the title counts the documents.
                  <ul
                    className="native-confirm-list"
                    aria-label={translateNow(
                      "interface.VaultLibrary.documentsToHide",
                    )}
                    tabIndex={0}
                  >
                    {damaged.map((record) => (
                      <li key={record.id}>
                        {record.displayName}
                        {snapshot.profiles.length > 1 &&
                          ` (${profileName(record.profileId)})`}
                      </li>
                    ))}
                  </ul>
                )
              }
            >
              {hiddenPeopleDamaged > 0 && (
                <p>
                  {translateNow("hiddenPeople.damagedToo", {
                    count: hiddenPeopleDamaged,
                  })}
                </p>
              )}
              {hiddenFoldersDamaged > 0 && (
                <p>
                  {t("hiddenFolders.damagedToo", {
                    count: hiddenFoldersDamaged,
                  })}
                </p>
              )}
              <p>
                {translateNow(
                  "interface.VaultLibrary.theirEncryptedFilesAreMissingFromThis",
                )}
              </p>
              <p>
                {translateNow(
                  "interface.VaultLibrary.firstCheckThatTheFilesAreNot",
                )}
              </p>
            </ConfirmDialog>
          )}
          {confirmationRecord && confirmation?.action === "export" && (
            <ConfirmDialog
              title={translateNow("interface.VaultLibrary.saveAReadableCopy")}
              confirmLabel={translateNow("interface.VaultLibrary.saveACopy")}
              onConfirm={() => exportRecord(confirmationRecord)}
              onCancel={() => setConfirmation(null)}
            >
              <p>
                {translateNow(
                  "interface.VaultLibrary.savingCreatesAReadableFileOutsideThe",
                )}
              </p>
            </ConfirmDialog>
          )}
          <div ref={setProfileDialogHost} />
          <div ref={setClinicDialogHost} />
        </section>
      </div>
    </div>
  );
}
