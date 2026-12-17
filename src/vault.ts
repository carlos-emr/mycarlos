import type { SummaryProgressEvent } from "./ai/summaryProgress";
import type { BuildType } from "./buildTypeRule";
import { getLocale, t, hasMessageKey, UiError, type MessageKey } from "./i18n";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AiTool,
  ModelExplanation,
  ModelStatus,
  ModelSummary,
} from "./ai/types";
import type {
  DocumentPageText,
  DocumentText,
  SourceSpan,
} from "./documentText";

export type VaultStatus = "absent" | "locked" | "unlocked";

/** What the vault reports after a piece of a recording (#359). */
export interface RecordingProgress {
  storedBytes: number;
  fragments: number;
  hasVideo: boolean | null;
  hasAudio: boolean | null;
  /** The sequence number the next piece must carry. */
  nextSequence: number;
  /** How much room there was when last looked at (about every 8 MiB). */
  space: SpaceLevel;
  freeBytes: number | null;
}

/** Plenty, low (under 512 MiB: warn), stop (under 256 MiB: end and save), or
 * unknown (the volume could not be asked: nothing is refused on a guess). */
export type SpaceLevel = "ok" | "low" | "stop" | "unknown";

export interface RecordingSpace {
  freeBytes: number | null;
  level: SpaceLevel;
  /** At least 1 GiB, or not known. */
  canRecord: boolean;
}

/** One recording a crash or a lock left unfinished. */
export interface PendingRecording {
  id: string;
  displayName: string;
  startedAtMs: number;
  /** It was paused when it ended. */
  paused: boolean;
  /** A lock parked it (not a crash). */
  parked: boolean;
  /** The patient ended it and it could not be finished for want of room: it is
   * finished when there is room again. */
  stopped: boolean;
}

export interface PendingRecordings {
  recordings: PendingRecording[];
  unreadable: number;
}

/** How a recording ended: the new record, or null when nothing complete had
 * been recorded. */
export interface VideoSaved {
  recordId: string | null;
}

/** Why a picked video was not added (named for the page to put words to). */
export type VideoRefusal =
  | "notVideo"
  | "hevc"
  | "videoCodec"
  | "audioCodec"
  | "noVideo"
  | "tooManyTracks"
  | "external"
  | "fragmented"
  | "tooBig"
  | "tooLarge"
  | "damaged";

/**
 * What the Add menu's "Import file" picked: documents and pictures, one video (each kept natively under its `pickId`), or
 * a choice no import takes (a video chosen with other files). A refusal is an answer, not an error.
 */
export type ImportPick =
  | { kind: "documents" | "video"; pickId: string }
  | { kind: "videoAlone" };

/** How adding a picked video ended: a refusal is an answer, not an error. */
export type VideoImportResult =
  | { result: "imported"; recordId: string }
  | { result: "duplicate" }
  | { result: "refused"; reason: VideoRefusal }
  | { result: "cancelled" };

/** Where the import of a picked video is. `totalBytes` is known from the
 * `storing` stage on (0 before). */
export interface VideoImportProgress {
  stage: "idle" | "checking" | "storing";
  doneBytes: number;
  totalBytes: number;
}

/** A video open for playback. */
export interface VideoPlayback {
  /** Ends this playback. */
  token: string;
  /** The address for a `<video>`. */
  url: string;
  totalBytes: number;
}

export interface PatientProfile {
  id: string;
  displayName: string;
  createdAtMs: number;
  fullName?: string;
  birthDate?: string;
  previousFullNames?: string[];
}

export interface PersonDetails {
  fullName?: string;
  birthDate?: string;
  previousFullNames?: string[];
}
export interface FoundIdentity {
  name: string;
  birthDate?: string;
}

export interface VaultFolder {
  id: string;
  profileId: string;
  parentId: string | null;
  name: string;
  createdAtMs: number;
}

/** The patient name and birth date a clinic wrote on a document (#340), as its signed delivery
 * says them. */
export interface ClinicPatient {
  name: string;
  birthDate: string;
  /** The visible person the clinic link is tied to, if any (it files only under them). */
  linkPerson?: string;
  /** The link is tied to a hidden person: it files only under them, so under no one listed. */
  linkedToHidden?: boolean;
  /** Everyone (by opaque id) who matches these words today; never a hidden person. */
  matchingPeople?: string[];
}

export interface VaultRecord {
  id: string;
  profileId: string;
  folderIds: string[];
  displayName: string;
  sourceLabel: string;
  mediaType: string;
  plaintextSize: number;
  importedAtMs: number;
  /** A clinic document the patient has not looked at yet on this device (the New marker); absent
   * or false for any other document. */
  isNew?: boolean;
  /** Whether this document can participate in the New marker on this device. False for carried,
   * hidden, out-of-reach and Shared with me deliveries, including documents already seen. */
  newMarkerEligible?: boolean;
  /** False when the encrypted file was missing at unlock and cannot be saved. */
  available: boolean;
  /** Set while the document is hidden (#71): out of every view but Hidden,
   * with its encrypted file kept. Nothing is ever deleted. */
  hidden?: HiddenRecord | null;
  /** The separate exact incoming PDF, retained independently of display bytes. */
  originalPdfAvailable?: boolean;
  verifiedClinicName?: string;
  /** The clinic this document came from, by the id and name of the link of this vault that checked
   * it (#88). Present whether or not the document is Verified now; absent for a manual import. */
  clinicId?: string;
  clinicName?: string;
  /** The host of the portal this document came through, from the link of this vault that checked
   * it (#707): ASCII, so a look-alike shows as `xn--…`, with `:port` when not 443. Absent for a
   * manual import and for a document from a handover. */
  portalHost?: string;
  /** True when the clinic has revoked the key that signed this document. It then is not shown as
   * Verified. A revoked key is not proof that the document is false. */
  signatureKeyRevoked?: boolean;
  /** What the clinic wrote as the patient, on a clinic document waiting in Shared with me, so
   * that the patient sees why it did not file itself (#340). Never a hidden person's. */
  clinicPatient?: ClinicPatient;
  /** When a handover file SAYS this document's delivery was checked, on the device it came
   * from (#360). The file's claim, never fact: this vault has not checked it. Present only
   * while no link of this vault to the same clinic holds the clinic's signing key. */
  fileSaysCheckedAtMs?: number;
  /** Exact clinic date; empty means not recorded. Never inferred from Date added. */
  clinicServiceDate?: string;
  /** The clinician-approved reading aid filed with this delivery (vault format 10). Reached from
   * this document only; never a document of its own. */
  readingAid?: ReadingAidRecord;
}

/** A filed reading aid as the reader shows it (the native receiver verified it). */
export interface ReadingAidRecord {
  deliveryId: string;
  language: string;
  /** When the clinician's review was recorded: the signed approval's time. */
  reviewedAtMs: number;
  notice: { version: string; heading: string; body: string };
  overview: string;
  points: { text: string; evidence: string[] }[];
}

/** When, and why, a document was hidden (#71). */
export interface HiddenRecord {
  atMs: number;
  /** "damaged": hidden because its encrypted file was missing. */
  reason: "patient" | "damaged";
}

/** Why the vault refuses changes: some encrypted files are missing, a copy of
 * the vault's metadata could not be read, or a write failed. */
export type RecoveryReason = "lostObjects" | "unreadableSlot" | "writeFailed";

export interface SnapshotCapture {
  /** Opaque native-store runtime identity; epochs are never ordered. */
  epoch: string;
  /** Native capture order, bounded to JavaScript's positive safe integers. */
  sequence: number;
}

/** A person who is hidden (#360): Security's Hidden people list shows them and nothing
 * else does. */
export interface HiddenProfile {
  id: string;
  displayName: string;
  hiddenAtMs: number;
  /** All the person's documents, those hidden one by one included. */
  documents: number;
}

/** A hidden folder as Security's Hidden folders list shows it (#574): the topmost hidden folder of
 * a person who is shown, with how much it holds. */
export interface HiddenFolder {
  id: string;
  /** The person the folder belongs to. */
  profileId: string;
  /** The parent is visible if this folder has one. */
  parentId: string | null;
  name: string;
  hiddenAtMs: number;
  /** Every document filed in it or in any folder below it, those hidden one by one included. */
  documents: number;
  /** The folders below it, those hidden on their own included. */
  subfolders: number;
}

/** A document that arrived for a person while they were hidden and waits in Shared with
 * me (#360). */
export interface ArrivedWhileHidden {
  recordId: string;
  displayName: string;
}

export interface VaultSnapshot {
  capture: SnapshotCapture;
  /** False when the New marker cannot safely verify which clinic documents are new. */
  newMarkerAvailable?: boolean;
  /** The people the library shows: a hidden person is not among them. */
  profiles: PatientProfile[];
  /** The people who are hidden (#360); absent in a fake that has none. */
  hiddenProfiles?: HiddenProfile[];
  /** Documents of hidden people whose file is missing (#360): counted, never named. The vault
   * is read-only until they are dealt with, so the confirmation to hide the damaged
   * documents says so. */
  hiddenPeopleDamaged?: number;
  /** The hidden folders of the people shown (#574); absent in a fake that has none. */
  hiddenFolders?: HiddenFolder[];
  /** Documents inside a hidden folder whose file is missing (#574): counted, never named, and a
   * separate figure from the hidden people's. */
  hiddenFoldersDamaged?: number;
  folders: VaultFolder[];
  records: VaultRecord[];
  /** Native compile capability; absent/false keeps the linking flow hidden. */
  portalLinkingEnabled?: boolean;
  automaticDocumentChecksSupported?: boolean;
  portalLinks?: PortalLinkSummary[];
  recovery: RecoveryReason | null;
  /** When the vault's recovery key was set up, if it has one. */
  recoveryKeySetAtMs?: number | null;
  /** Its short label, which its kit shows (not secret), if it has one. */
  recoveryKeyLabel?: string | null;
  /** What the backup reminder remembers: days only, kept natively beside the vault. */
  backupReminder?: {
    savedDay?: number;
    partialDay?: number;
    snoozedUntilDay?: number;
  };
  /** The reserved profile that files shared to myCarlos wait in (#61): shown
   * as the "Shared with me" folder, never as a person. In `profiles` once the
   * first file has arrived. */
  sharedProfileId?: string;
}

/** The words of the scan window, in the language in use: its title, the line saying what the camera looks
 * for, and the button that closes it. */
export interface ScanLabels {
  title: string;
  hint: string;
  cancel: string;
}

/** What the camera gave back: the text of a QR code (not yet checked), a refused permission, or nothing. */
export type LinkQrScan =
  | { status: "text"; text: string }
  | { status: "denied" }
  | { status: "cancelled" };

/** What a valid link QR fills into the Connect form: the canonical address and the code as the portal
 * shows it (`FAKE0001-FAKE7-Q2M4K`). */
export interface ScannedLink {
  portalUrl: string;
  code: string;
}

/** Why sending is not offered, or a send did not happen (#282, portal_send.rs `SendProblem`). */
export type SendProblem =
  | "notOffered"
  | "notAccepting"
  | "keyUnverified"
  | "unreachable"
  | "deviceRemoved"
  | "requestClosed"
  | "fileTooLarge"
  | "notPdf"
  | "busy"
  | "refused"
  | "windowClosed"
  | "interrupted";

/** Where a sent message is: the contract's states (#282). */
export type SendStatus =
  | "queued"
  | "sending"
  | "received"
  | "collected"
  | "filed"
  | "refused"
  | "expired"
  | "recalled"
  | "cancelled";

/** One clinic-signed upload request, verified on this device. The words are the clinic's. */
export interface RequestCard {
  requestRef: string;
  provider: string;
  need: string;
  why: string;
  createdAtMs: number;
  expiresAtMs: number;
  maxFiles: number;
  maxBytes: number;
  /** False: the request is closed (used, withdrawn, expired or declined). */
  open: boolean;
}

export interface ClinicSend {
  linkId: string;
  clinicName: string;
  /** Null when sending is offered. */
  problem: SendProblem | null;
  requests: RequestCard[];
  /** Requests that did not open or verify: never shown, only counted. */
  unreadable: number;
}

export interface SendablePdf {
  recordId: string;
  profileId: string;
  name: string;
  size: number;
  importedAtMs: number;
}

export interface SendReply {
  messageId: string | null;
  status: SendStatus | null;
  problem: SendProblem | null;
}

export interface SentSummary {
  messageId: string;
  linkId: string;
  profileId: string;
  clinicName: string | null;
  status: SendStatus;
  statusAtMs: number;
  queuedAtMs: number;
  expiresAtMs: number;
  /** For refused, the clinic's reason; for cancelled, the app's. */
  reason: string | null;
  files: { name: string; mediaType: string; size: number }[];
  /** An acknowledgement was seen that did not verify: never shown as success. */
  unverifiedAck: boolean;
  /** After the clinic collected it, what the portal alone claims. */
  portalSays: SendStatus | null;
}

export interface SentList {
  messages: SentSummary[];
  pruned: number;
}

export interface PortalLinkSummary {
  id: string;
  portalBase: string;
  deviceName: string;
  /** When the link was started, in milliseconds: the card shows the day, so that two cards for
   * the same address differ (#160). Always sent by the app; optional only for older fixtures. */
  linkedAtMs?: number;
  profileId: string | null;
  clinicName: string | null;
  fingerprints: string[];
  incomplete: boolean;
  deviceKeyId: string;
  deviceFingerprint: string;
  approvalRequested: boolean;
  clinicApproved: boolean;
  approvalStatus?:
    | "pending"
    | "challenge_ready"
    | "accepted"
    | "refused"
    | "expired"
    | "cancelled"
    | null;
  approvalReason?:
    | "invalid_proof"
    | "candidate_changed"
    | "binding_changed"
    | "predecessor_not_accepted"
    | "predecessor_removed"
    | "stale_predecessor"
    | "challenge_expired"
    | "challenge_cancelled"
    | "staff_required"
    | "no_accepted_approver"
    | "code_attempts"
    | null;
  approvalCanRestart?: boolean;
  /** A document or reading aid from this clinic is saved in the vault: its custody
   * proof needs this link's keys, so the link cannot be removed (#160). */
  hasDocuments?: boolean;
  /** When the patient stopped checking this clinic (#160): no more checks, notices or polling.
   * Absent for a link that was never stopped. Builds before #675 sent null instead, so read it
   * with `stoppedAt()` (PortalDocuments), never `!== undefined`. */
  stoppedAtMs?: number | null;
  /** A check found this device removed by its clinic, and saved it (#160). */
  clinicRemoved?: boolean;
  /** Document notices are on for this clinic: the link cannot be removed until they are off (#160). */
  noticesEnrolled?: boolean;
  approvalRequestLimitReached?: boolean;
  /** The clinic asked for the code it emailed (#141): the request that
   * approved this device, when one did, else the current one. */
  approvalByCode?: boolean;
  /** A code was sent for the current request; the clinic has yet to answer. */
  approvalCodeSubmitted?: boolean;
  /** No more codes are taken for the current request. */
  approvalCodeLocked?: boolean;
  /** How many of this clinic's documents failed their checks and are not
   * downloaded again until they expire or the patient tries again (#143). */
  refusedDeliveries?: number;
}

/** What a read-only status check of a linked device's approval found (#131).
 * It never sends, re-sends or starts a request. */
export interface PortalApprovalCheck {
  /** Native capture order for this partial device result. */
  capture: SnapshotCapture;
  /** The device's saved state after the check. */
  link: PortalLinkSummary;
  /** For a request still open: the time the portal leaves it, by the
   * portal's own clock when it replied, so a wrong clock on this device does
   * not change it. Absent when the portal did not say what time it was. */
  expiresInMs?: number | null;
  /** Why the check could not finish. `portal_link_incomplete`: the portal
   * could not be reached; `portal_refused`: it answered, but not with the
   * request's state; `portal_rate_limited`: it asked to wait
   * (`retryAfterMs`); `approval_missing`: it does not have the saved
   * request; `approval_reply_invalid`: its reply did not verify;
   * `portal_device_removed`: this device was removed from the portal
   * account; or any other vault error. What the check read before it is
   * still saved; the failure itself saves nothing. */
  issue?: PublicError | null;
  /** The vault went into read-only recovery during the check: read the
   * vault again. */
  recovery?: boolean;
}

export interface PortalLinkInput {
  portalBase: string;
  code: string;
  deviceName: string;
  profileId: string | null;
}

/** One group of the recovery key as the patient typed it back, by position. */
export interface RecoveryKeyGroup {
  index: number;
  value: string;
}

/** A backup saved: the name of the file written, where the platform says it
 * (not an Android document provider), and how many bytes it holds. */
export interface SavedBackup {
  name: string | null;
  /** Unknown where the size could not be read. */
  bytes: number | null;
}

/** What a person's export holds, in counts; it names no document (#360). */
export interface ProfileExportSummary {
  documents: number;
  /** Of the documents, hidden by the patient: they arrive hidden. */
  hidden: number;
  folders: number;
  aiAnswers: number;
  withClinicEvidence: number;
  /** Hidden as damaged: their file cannot be read, so they are not in it. */
  leftOutDamaged: number;
  /** Of the folders, those the patient hid: they arrive hidden, with their documents (#574).
   * Absent in a fake that has none. */
  hiddenFolders?: number;
  /** Clinic evidence that would not stand up alone: the document goes without it. */
  evidenceLeftOut: number;
  historyEntries: number;
  plaintextBytes: number;
}

/** A prepared export: the key it will be made under is shown once. */
export interface ProfileExportPrepared {
  exportId: string;
  /** The generated key, 7 groups of 4; null when the patient typed a passphrase. */
  generatedKey: string | null;
  summary: ProfileExportSummary;
}

/** A saved handover file: its name where the platform says it, its size, and what it holds. */
export interface SavedProfileExport {
  name: string | null;
  bytes: number | null;
  summary: ProfileExportSummary;
}

/** A person this vault already holds, from the same handover file or the same documents. */
export interface ProfileAlreadyHere {
  profileId: string;
  /** "package": the same file. "content": the same original PDFs, whatever the file. */
  by: "package" | "content";
  matchingDocuments: number;
}

/** What a handover file holds, from its header, manifest and end: no document is read. */
export interface ProfileImportPreview {
  exportedAtMs: number;
  displayName: string;
  fullName: string | null;
  birthDate: string | null;
  /** The names the person had before: once imported they count when a clinic document is
   * filed (#340). */
  previousFullNames?: string[];
  /** Importing another copy would discard distinct aliases beyond this vault's limit. */
  previousNamesTooMany: boolean;
  documents: number;
  hidden: number;
  folders: number;
  aiAnswers: number;
  withClinicEvidence: number;
  historyEntries: number;
  plaintextBytes: number;
  alreadyHere: ProfileAlreadyHere | null;
}

/** What an import did, in counts; "alreadyHere" means nothing was written. */
export interface ProfileImportOutcome {
  status: "imported" | "alreadyHere";
  profileId: string | null;
  documents: number;
  folders: number;
  hidden: number;
  aiAnswers: number;
  aiAnswersDropped: number;
  evidenceKept: number;
  evidenceDropped: number;
  historyEntries: number;
  /** The short code the source can recompute from the file and its key. */
  receiptCode: string | null;
  alreadyHere: ProfileAlreadyHere | null;
}

/** Today on the patient's own calendar, as `YYYY-MM-DD`. */
export function localDateText(now: Date): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

/** What restoring a backup would replace on this device: "unreadable" is a
 * vault that could not be read to tell whether it is the backup's. */
export type RestoreReplaces =
  | "nothing"
  | "sameVault"
  | "otherVault"
  | "unreadable";

export interface RestorePreview {
  replaces: RestoreReplaces;
  /** The vault on this device is the backup's, and its documents,
   * passphrase or recovery key have changed since (or it could not be read
   * to tell). Restoring loses those changes. */
  differsFromThisDevice: boolean;
  /** How many documents the backup holds. */
  documentCount: number;
  /** How many records the backup leaves out: it was made without videos
   * (#359), and restoring it brings back everything else but not those. Zero
   * for an ordinary backup. */
  leftOut: number;
  /** The backup has cloud AI turned on (#72): a restore brings it back on, as it was when the
   * backup was made. Absent from an older build's answer, which means off. */
  cloudAiConsent?: boolean;
}

/** How big a backup would be, before it is saved. */
export interface BackupSize {
  /** The file, about, with its videos. */
  totalBytes: number;
  /** The file, about, with the videos left out: both are given at once, so
   * ticking the box needs no second question. */
  withoutVideosBytes: number;
  /** How much of what the vault holds is video that can be left out. */
  videoBytes: number;
  videoCount: number;
}

/** What opens a backup: the passphrase it was made with, or its recovery key. */
export type RestoreCredential =
  | { passphrase: string }
  | { recoveryKey: string };

export interface RecoverOutcome {
  /** False when the vault could only open read-only, leaving the passphrase
   * unchanged. */
  passphraseReplaced: boolean;
  snapshot: VaultSnapshot;
}

/** What unlocking a PDF did (#54): the unlocked copy's id, and the name the
 * locked original now has. */
export interface UnlockedPdf {
  recordId: string;
  originalName: string;
}

export interface ImportOutcome {
  imported: string[];
  skippedDuplicates: string[];
  /** Native-only analysis diagnostics. No authenticated clinic links exist
   * yet; this is never a Verified claim or a durable trust decision. */
  unverifiedSignatures?: { recordId: string; reason: unknown }[];
}

/** What adding the waiting files to Shared with me did (#61). */
export interface ReceivedAcceptOutcome extends ImportOutcome {
  /** Names of files that are not PDF documents: not added, and forgotten. */
  notPdf: string[];
  /** Names of files that could not be opened or read (moved or deleted while
   * the vault was locked, a permission or connection that ended, a read that
   * failed part-way): not added, and forgotten, so the person shares them
   * again. One such file never holds back the others. */
  unreadable: string[];
}

/** What a move out of Shared with me did (#61). */
export interface MoveOutcome {
  moved: string[];
  /** Names of files the person already had, which stay in Shared with me. */
  alreadyThere: string[];
}

/** A file another app shared with myCarlos, waiting for the patient to add or
 * decline it. Where it came from stays native; the page has an id and a name. */
export interface ReceivedFile {
  id: string;
  name: string;
  /** The label the document will carry once added. */
  sourceLabel: string;
  /** Named by a program started with its path (Open with, a second launch): the patient is asked
   * before it is added. A file shared from another app is added as it arrives. */
  needsConfirm?: boolean;
  /** Shared while the vault was locked and kept, encrypted, until now (#49): the patient may
   * Remove it, which deletes it, where Not now keeps it for the next unlock. */
  sealed?: boolean;
}

/** What could not be received since the page last asked. Counts only. */
export interface ReceiveNotice {
  /** Shared items that were not files myCarlos accepts, such as text or links. */
  dropped: number;
  /** Shares refused whole: too many files would have been waiting. */
  refusedShares: number;
  /** Files sealed into the inbox while the vault was locked (#49): kept encrypted for up to 7
   * days and offered for adding when the vault is unlocked. */
  sealed?: number;
  /** Files the inbox could not keep: it is full, the disk is, or the file could not be read. */
  notKept?: number;
  /** Sealed files this unlock removed (past their age, or unreadable). */
  inboxRemoved?: number;
  /** The inbox key file was changed by something else and has been put right (#49). */
  inboxKeyChanged?: boolean;
}

export interface ReceivedState {
  files: ReceivedFile[];
  notice: ReceiveNotice;
}

/** How long this device took to derive a key from a passphrase. */
export interface SpeedTestReport {
  memoryKib: number;
  iterations: number;
  lanes: number;
  samplesMs: number[];
  medianMs: number;
  maxMs: number;
  /** False for an evaluation build, in which the key derivation is
   * optimized and the rest is not. Always false since #579: a release build has no speed test;
   * the field stays so the report keeps its shape. */
  release: boolean;
  /** An iOS Simulator build: its timings are not a device's. */
  simulator: boolean;
  platform: string;
  architecture: string;
  appVersion: string;
}

/** Security's audit history (D129 and D146, mycarlos#120). `entries` are those native code
 * authenticated from the start of the encrypted chain, in order; `complete` says whether they are
 * all of it. When not, `laterEntries` are those after the damaged part that the vault's pinned end
 * proves, in order, and `checkedUntilMs` / `checkedFromMs` date the gap (the last entry from the
 * start, the first later entry; null when there is none). The screen's notice follows these
 * native fields only; it is never worked out here. */
export interface AuditHistoryView {
  entries: AuditHistoryEntry[];
  laterEntries: AuditHistoryEntry[];
  complete: boolean;
  checkedUntilMs: number | null;
  checkedFromMs: number | null;
  /** Every event the manifest pins is shown, even when part of its storage is
   * damaged (only padding, say): no event is missing and there is no gap.
   * Native code always sends it; it is optional so that a view without it is
   * read the safe way, with the damage notice and the gap. */
  everyEventShown?: boolean;
  /** Entries left out for being about a hidden person (#360): counted, never named, and
   * shown again once the person is restored. */
  aboutHiddenPeople?: number;
}

/** An audit event that native code authenticated from the start of the history chain. */
export interface AuditHistoryEntry {
  seq: number;
  atMs: number;
  app: string;
  event:
    | "created"
    | "historyStarted"
    | "unlocked"
    | "deliveryRefused"
    | "deliveryRefusalsCleared"
    | "imported"
    | "renamed"
    | "moved"
    | "hidden"
    | "restored"
    | "copySaved"
    | "recoveryKeySet"
    | "backupSaved"
    | "backupRestored"
    | "passphraseChanged"
    | "profileCreated"
    | "folderCreated"
    | "folderRenamed"
    | "folderMoved"
    | "setAside"
    | "profileDetailsChanged"
    | "portalLinkStarted"
    | "portalLinked"
    | "portalLinkRemoved"
    | "portalLinkStopped"
    | "portalLinkClinicRemoved"
    | "deviceApprovalRequested"
    | "deviceApprovalVerified"
    | "deviceApprovalStatusChanged"
    | "deviceApprovalRequestRestarted"
    | "deliveryFiled"
    | "deliveryReceiptSettled"
    | "readingAidFiled"
    | "aiResultSaved"
    | "profileExported"
    | "profileHidden"
    | "profileRestored"
    | "profileImported"
    | "cloudKeyAdded"
    | "cloudKeyRemoved"
    | "cloudAiOn"
    | "cloudAiOff"
    | "aiCloudSent"
    | "aiCloudAnswered"
    | "folderHidden"
    | "folderRestored"
    | "sendQueued"
    | "sendStateChanged";
  name: string | null;
  oldName: string | null;
  from: string[] | null;
  fromTotal: number | null;
  to: string[] | null;
  toTotal: number | null;
  how: string | null;
  place: string | null;
  previousSession: string | null;
}

/** An AI answer as the vault lists it: everything but its text. */
export interface AiResultInfo {
  id: string;
  tool: AiTool;
  lang: string;
  term?: string;
  modelName: string;
  modelSha256: string;
  createdAtMs: number;
  size: number;
  /** From a handover file, not this computer's model (#360): the screens say so. */
  imported?: boolean;
}

/** Which rules a new passphrase meets, as the vault judges it (#69). */
export interface PassphraseRules {
  longEnough: boolean;
  notAName: boolean;
  hardToGuess: boolean;
}

/** Genuine input in the separate native reader; no document data is carried. */
export const NATIVE_READER_ACTIVITY_EVENT = "mycarlos-native-reader-activity";

/** The words the Android native reader shows and speaks (#358). */
export interface AndroidReaderLabels {
  close: string;
  previous: string;
  next: string;
  zoomIn: string;
  zoomOut: string;
  page: string;
  pageStatus: string;
  pageFailed: string;
}

/** One sound output as the native speaker list gives it: `id` is opaque, to be handed back. */
export interface AudioOutput {
  id: string;
  name: string;
}

/** What the tray check last found (#230): whether something waits at a clinic, and the date to
 * unlock by (`YYYY-MM-DD`, the patient's own day; #726), null when no Portal named an expiry. */
export interface TrayWaiting {
  waiting: boolean;
  unlockBy: string | null;
}

/** The native answer, read strictly: anything unexpected is "nothing waiting" or "no date". */
export const trayWaitingOf = (value: unknown): TrayWaiting => {
  const found = (value ?? {}) as Partial<Record<keyof TrayWaiting, unknown>>;
  const waiting = found.waiting === true;
  const by = found.unlockBy;
  return {
    waiting,
    unlockBy:
      waiting && typeof by === "string" && /^\d{4}-\d{2}-\d{2}$/.test(by)
        ? by
        : null,
  };
};

export interface VaultBridge {
  readonly native: boolean;
  status(): Promise<VaultStatus>;
  /** First setup's checklist: refused once a vault exists. */
  passphraseRules(
    passphrase: string,
    initialProfileName: string,
  ): Promise<PassphraseRules>;
  /** `vaultName` is the vault username the person chose (#489), given where
   * the device opens vaults by username (`unlockNamed`). */
  create(
    passphrase: string,
    initialProfileName: string,
    vaultName?: string,
  ): Promise<VaultSnapshot>;
  unlock(passphrase: string): Promise<VaultSnapshot>;
  /** Several vaults on one device (#357). Opens the vault of that name with
   * its passphrase; an empty name is the device's own vault. A wrong name and
   * a wrong passphrase are one and the same refusal. */
  unlockNamed?(name: string, passphrase: string): Promise<VaultSnapshot>;
  /** Makes another vault on this device, and opens it. The device asks for a
   * confirmation of its own first, in a window the page cannot draw or click
   * (#562); refused, nothing is made (`cancelled`). The screen's vault may be
   * locked (a new person setting up from the lock screen) or open, in which
   * case it is locked first. */
  addVault?(
    name: string,
    passphrase: string,
    initialProfileName: string,
  ): Promise<VaultSnapshot>;
  lock(): Promise<void>;
  /** Reports user input to the native idle deadline, which cannot see it. */
  touch(): Promise<void>;
  /** Gives the native idle deadline the auto-lock delay (1-15 minutes). */
  setAutoLock(minutes: number): Promise<void>;
  /** The operating system, such as "windows", "macos", "android" or "ios". */
  platform(): Promise<string>;
  /** Whether this build of the app has the passphrase speed test (#579): only a development or
   * evaluation build does, a release build has no such command. `null`: the app did not say. A
   * bridge without this method is a browser run, which decides by its build flags instead. */
  speedTestInBuild?(): Promise<boolean | null>;
  /** What the app was built as (#728): "evaluation" or "release". `null`: the app did not say.
   * A bridge without this method is a browser run, which goes by its own build. */
  buildType?(): Promise<BuildType | null>;
  /** The computer's sound outputs, for the microphone test's speaker list where the web view cannot
   * route sound itself (a Mac's: WKWebView has no `AudioContext.setSinkId`, #636). Empty on any
   * platform without a native backend. */
  audioOutputs?(): Promise<AudioOutput[]>;
  /** Plays the microphone test's clip once on that output (`outputId` as `audioOutputs` gave it),
   * returning when it ended, was stopped or failed. The clip is 16-bit little-endian PCM, interleaved,
   * in base64; the native side keeps it in memory only. */
  playTestClip?(clip: {
    outputId: string;
    sampleRate: number;
    channels: number;
    pcm: string;
  }): Promise<void>;
  /** Ends the clip that is playing now, if any. */
  stopTestClip?(): Promise<void>;
  snapshot(): Promise<VaultSnapshot>;
  /** Reads the audit history as far as its encrypted chain checks out. */
  history(): Promise<AuditHistoryView>;
  linkPortal?(request: PortalLinkInput): Promise<PortalLinkSummary>;
  /** Reads what a camera scan returned (#639). Native validates it (the five-member link QR, an https
   * address, the link-code alphabet) and gives back only the two form fields; anything else is one
   * refusal. Nothing is sent, opened or saved: the patient still taps Connect. */
  parseLinkQr?(payload: string): Promise<ScannedLink>;
  /** Opens the camera, on a phone or tablet only, and gives back the text of the first QR code it
   * reads (#639). The camera opens from this call alone, so only from the patient's tap. `denied` is a
   * refused camera permission (typing the address and code still works); `cancelled` is a closed
   * camera. Absent on a computer, and in a build with no scanner. */
  scanLinkQr?(labels: ScanLabels): Promise<LinkQrScan>;
  /** One explicit action, under one native session ticket; a failed approval
   * step returns the durable original link rather than creating another one. */
  connectPortal?(request: PortalLinkInput): Promise<{
    link: PortalLinkSummary;
    approvalError: PublicError | null;
  }>;
  checkDocuments?(): Promise<{
    added: number;
    /** The clinic of each new document that was for a person who is hidden and waits in
     * Shared with me (#360); names no person. */
    forHidden?: string[];
    refused: number;
    receiptsPending: number;
    issues?: { linkId: string; clinicName: string; code: string }[];
  }>;
  requestDeviceApproval?(linkId: string): Promise<void>;
  /** Checks the code a clinic emailed natively, and sends it only if it
   * matches this clinic (#141). */
  submitApprovalCode?(linkId: string, code: string): Promise<void>;
  restartDeviceApproval?(linkId: string): Promise<void>;
  /** Try again (#143): forgets a clinic's documents that failed their
   * checks, so the next check downloads and checks them again. */
  forgetRefusedDeliveries?(linkId: string): Promise<void>;
  /** Removes a link that has delivered nothing (#160); refused when documents are saved. */
  removePortalLink?(linkId: string): Promise<void>;
  /** Stops checking a clinic whose documents stay saved (#160); its link and keys stay. */
  stopCheckingPortalLink?(linkId: string): Promise<void>;
  /** Removes every incomplete attempt (#160); resolves with how many. */
  removeIncompletePortalLinks?(): Promise<number>;
  /** Each working clinic link: whether it offers sending, and its clinic-signed requests
   * (#282). Asks the portals. */
  sendClinics?(): Promise<ClinicSend[]>;
  /** The PDFs the patient added themselves: what a request may be answered with (#282). */
  sendablePdfs?(): Promise<SendablePdf[]>;
  /** Answers a request with one of those PDFs (#282): sealed and kept, then sent. */
  sendToClinic?(
    linkId: string,
    requestRef: string,
    recordId: string,
  ): Promise<SendReply>;
  /** Resumes a send whose connection dropped, in the same session (#282). */
  resumeSend?(messageId: string): Promise<SendReply>;
  /** The sent record, brought up to date where the portals answer (#282). */
  sentMessages?(): Promise<SentList>;
  /** Reads one linked device's approval status from its portal and saves the
   * clinic's answer (#131). It only reads: no request is sent or started. */
  refreshDeviceApproval?(linkId: string): Promise<PortalApprovalCheck>;
  changePassphrase(
    currentPassphrase: string,
    newPassphrase: string,
  ): Promise<void>;
  /** Makes a recovery key, authorized by the current passphrase, and returns
   * it once for the patient to write down. Nothing is stored yet. */
  beginRecoveryKey(passphrase: string): Promise<string>;
  /** Stores the key once groups of it are typed back correctly. Replacing a
   * key the vault already has is confirmed in a native dialog first;
   * resolves to null if the patient cancelled there, with nothing changed. */
  confirmRecoveryKey(groups: RecoveryKeyGroup[]): Promise<VaultSnapshot | null>;
  /** Saves the kit for the key being set up; false if the picker was
   * cancelled. */
  saveRecoveryKit(): Promise<boolean>;
  /** Times the passphrase key derivation on this device, with a made-up
   * passphrase. Reads no vault and changes nothing. */
  benchmarkKdf(): Promise<SpeedTestReport>;
  /** The short label of the key being set up, which its kits show. Not
   * secret. */
  recoveryKeyLabel(): Promise<string>;
  cancelRecoveryKey(): Promise<void>;
  /** Opens a locked vault with its recovery key and a new passphrase. `vaultName` is the
   * vault's username as typed on the unlock screen (#489); without one, the default vault. */
  recover(
    recoveryKey: string,
    newPassphrase: string,
    vaultName?: string,
  ): Promise<RecoverOutcome>;
  /** Asks where to save an encrypted backup; null if the picker was
   * cancelled. */
  /** `localDate`: today on the patient's calendar, `YYYY-MM-DD`, for the
   * name suggested. */
  pickBackupDestination(localDate?: string): Promise<string | null>;
  /** Saves the backup, and says what was written. */
  saveBackupToPicked(
    pickId: string,
    leaveVideosOut?: boolean,
  ): Promise<SavedBackup>;
  /** How big a backup would be, with or without the videos (#359). */
  backupSize(): Promise<BackupSize>;
  /** "Not now" on the backup reminder: it stays away for 14 days. */
  snoozeBackupReminder?(): Promise<void>;
  /** The records a backup was made without the file of (ids). */
  leftOutRecords(): Promise<string[]>;
  /** Prepares one person's export (#360): says what it holds and makes the key. Nothing is
   * written. A typed passphrase is checked at once. */
  prepareProfileExport(request: {
    profileId: string;
    includeHistory: boolean;
    passphrase?: string;
  }): Promise<ProfileExportPrepared>;
  /** Asks where to save a prepared export; null if the picker was cancelled. */
  pickProfileExportDestination(
    exportId: string,
    localDate?: string,
  ): Promise<string | null>;
  /** Writes the export to the chosen place, read back and checked before it replaces anything. */
  saveProfileExportToPicked(pickId: string): Promise<SavedProfileExport>;
  /** Asks which handover file to read (#360); null if the picker was cancelled. */
  pickProfileImportSource(): Promise<string | null>;
  /** Whether the file opens with a generated key or a typed passphrase, from its header. */
  profileImportKeyKind(pickId: string): Promise<"key" | "passphrase">;
  /** Opens the file with its key (or passphrase) and says what it holds. Nothing is written. */
  inspectProfileImport(request: {
    pickId: string;
    key?: string;
    passphrase?: string;
  }): Promise<ProfileImportPreview>;
  /** Makes a person from the file, or says nothing was written (already here). */
  importProfile(request: {
    pickId: string;
    key?: string;
    passphrase?: string;
    displayName?: string;
    allowDuplicate?: boolean;
  }): Promise<ProfileImportOutcome>;
  /** Asks which backup to restore, while no vault is open. */
  pickRestoreSource(): Promise<string | null>;
  /** Opens the chosen backup and says what restoring it would replace. `vaultName` (#489): the
   * vault username typed with it; the backup goes into that vault, or, on a device with no
   * vault yet, becomes its first vault under that username. Without one, the screen's vault. */
  inspectRestore(
    pickId: string,
    credential: RestoreCredential,
    vaultName?: string,
  ): Promise<RestorePreview>;
  /** Restores it. `replace` says the patient agreed to replacing the vault
   * on this device, which a native dialog then confirms; false if they
   * cancelled there. The vault is left locked. `vaultName` as for `inspectRestore`. */
  restore(
    pickId: string,
    credential: RestoreCredential,
    replace: boolean,
    vaultName?: string,
  ): Promise<boolean>;
  createProfile(displayName: string, details?: PersonDetails): Promise<string>;
  renameProfile(profileId: string, displayName: string): Promise<void>;
  updateProfileDetails?(
    profileId: string,
    details: PersonDetails,
  ): Promise<void>;
  sharedIdentity?(recordId: string): Promise<FoundIdentity | null>;
  createFolder(
    profileId: string,
    parentId: string | null,
    name: string,
  ): Promise<string>;
  updateFolder(
    folderId: string,
    parentId: string | null,
    name: string,
  ): Promise<void>;
  renameRecord(recordId: string, name: string): Promise<void>;
  assignFolders(recordId: string, folderIds: string[]): Promise<void>;
  assignFoldersBatch(recordIds: string[], folderIds: string[]): Promise<void>;
  /** Opens the file picker. Resolves to the id of the chosen files, kept
   * natively, or null when the picker was cancelled. `onLate` is for the page's
   * own wrapper (src/unansweredPick.ts): a pick it settled as unanswered that
   * brings files after all; the native bridge never calls it. */
  pickImportFiles(
    profileId: string,
    folderIds: string[],
    onLate?: (pickId: string) => void,
  ): Promise<string | null>;
  importPickedFiles(
    pickId: string,
    profileId: string,
    folderIds: string[],
  ): Promise<ImportOutcome>;
  /** Opens the one picker the Add menu's "Import file" uses (PDF documents, pictures and videos). Resolves to what was
   * picked, or null when it was cancelled. A "documents" pick is added with `importPickedFiles`, a
   * "video" pick with `importPickedVideo`. `onLate` as for `pickImportFiles`. */
  pickImportAny?(
    profileId: string,
    folderIds: string[],
    onLate?: (picked: ImportPick) => void,
  ): Promise<ImportPick | null>;
  /** Opens the picker for one video. Resolves to the id of the chosen file,
   * kept natively, or null when the picker was cancelled. */
  pickImportVideo?(
    profileId: string,
    folderIds: string[],
  ): Promise<string | null>;
  /** Checks, cleans and adds the picked video. Resolves when it is done, refused
   * or cancelled; watch it with `videoImportProgress`, stop it with
   * `videoImportCancel`. */
  importPickedVideo?(
    pickId: string,
    profileId: string,
    folderIds: string[],
  ): Promise<VideoImportResult>;
  videoImportProgress?(): Promise<VideoImportProgress>;
  videoImportCancel?(pickId?: string): Promise<void>;
  /** Opens the save picker. Resolves to the id of the chosen destination,
   * kept natively, or null when the picker was cancelled. */
  pickExportDestination(recordId: string): Promise<string | null>;
  exportToPicked(pickId: string, recordId: string): Promise<void>;
  /** Saves a photo taken with the camera (a JPEG) under `name`, in the
   * folders given or in My records. The vault cleans and checks it first. */
  savePhoto(
    profileId: string,
    folderIds: string[],
    name: string,
    jpeg: Uint8Array,
  ): Promise<ImportOutcome>;
  /** Starts a video recording for a person (#359). Nothing is added to the
   * library until `videoStop`. */
  videoStart(
    profileId: string,
    folderIds: string[],
    name: string,
  ): Promise<{ recordingId: string }>;
  /** Adds one piece of the recording (about a second of video). Each carries
   * the sequence number the last answer asked for: a repeat of the last piece
   * is answered, not added twice; any other number is refused. */
  videoAppend(
    recordingId: string,
    sequence: number,
    piece: Uint8Array,
  ): Promise<RecordingProgress>;
  videoPause(recordingId: string): Promise<void>;
  videoResume(recordingId: string): Promise<void>;
  /** Ends the recording: the video is added to the library, or nothing is when
   * nothing complete was recorded (`recordId` is null). */
  videoStop(recordingId: string): Promise<VideoSaved>;
  /** How much room there is to record. Asked before the camera and microphone
   * are turned on, and again on every resume. */
  videoSpace(): Promise<RecordingSpace>;
  /** The recordings a crash or a lock left unfinished. */
  videoPending(): Promise<PendingRecordings>;
  /** Keeps (`true`) or deletes (`false`) one of them. */
  videoRecover(recordingId: string, keep: boolean): Promise<VideoSaved>;
  /** Whether a document's file starts as an MP4 does. */
  isVideo(recordId: string): Promise<boolean>;
  /** Opens a video for playback: the address for a `<video>`, good until it is
   * closed or the vault locks. */
  videoOpen(recordId: string): Promise<VideoPlayback>;
  videoClose(token: string): Promise<void>;
  /** Whether a document's file starts as a JPEG does. Only its first bytes
   * are read; the photo itself stays native. */
  isPhoto(recordId: string): Promise<boolean>;
  /** A document's photo, as a `data:image/jpeg` or `data:image/png` URL, if its file is a whole
   * JPEG or PNG the vault can show; rejected with the code "not_a_photo" otherwise. */
  viewPhoto(recordId: string): Promise<string>;
  /** Hides a document (#71). There is no way to delete one. */
  /** Hides a whole person (#360): one step, nothing deleted. */
  hideProfile?(profileId: string): Promise<void>;
  /** Brings a hidden person back; says which documents arrived for them while they were
   * hidden and wait in Shared with me. */
  restoreProfile?(profileId: string): Promise<ArrivedWhileHidden[]>;
  /** The patient opened these documents: they stop being new on this device. Optional so that
   * a bridge without the marker leaves things as they were. */
  markSeen?(recordIds: string[]): Promise<void>;
  /** "Mark all as seen": every new clinic document the patient can see stops being new. */
  markAllSeen?(): Promise<void>;
  hideFolder?(folderId: string): Promise<void>;
  restoreFolder?(folderId: string): Promise<void>;
  hideRecord(recordId: string): Promise<void>;
  /** Puts a hidden document back. One hidden as damaged only once its file
   * is back. */
  unhideRecord(recordId: string): Promise<void>;
  /** Hides, as damaged, the records in `confirmed`, those shown as damaged,
   * whose encrypted file is still missing, so the vault leaves recovery
   * mode. Refused when the vault's own list differs. Resolves to the ids
   * hidden. */
  hideUnavailableRecords(
    confirmed: string[],
    hiddenPeopleDocuments?: number,
    hiddenFolderDocuments?: number,
  ): Promise<string[]>;
  /** Whether a stored PDF may be locked with a password (#54): a scan of its
   * names only, so the details can offer Unlock. */
  isLockedPdf(recordId: string): Promise<boolean>;
  /** Unlocks a stored PDF with the password the patient typed (#54). The
   * unlocked copy is added beside it with its name; the locked original is
   * kept, renamed. The password is not kept. */
  unlockPdf(recordId: string, password: string): Promise<UnlockedPdf>;
  /** The shared files waiting, and what could not be received since the
   * last call (that part is reported once). Works while locked. */
  listReceived(): Promise<ReceivedState>;
  /** Adds every waiting file to Shared with me; a file that is not a PDF is
   * forgotten and named. If anything else fails, they all keep waiting. */
  /** Adds the waiting files to Shared with me: exactly `ids` (the files the patient confirmed)
   * when given, otherwise every waiting file. */
  acceptReceived(ids?: string[]): Promise<ReceivedAcceptOutcome>;
  /** Forgets the waiting files the patient cancelled; nothing was stored. */
  discardReceived(ids: string[]): Promise<number>;
  /** Not now keeps sealed files for the next unlock; Remove deletes them (and forgets the rest). */
  removeReceived?(ids: string[]): Promise<number>;
  /** Moves files to another person, into their folders. Duplicates stay at source. */
  moveToPerson(
    recordIds: string[],
    profileId: string,
    folderIds: string[],
  ): Promise<MoveOutcome>;
  /** Page `page` (from 0) of a stored document, about `width` pixels wide,
   * drawn by the separate PDF helper. `password` is the document's own, when
   * it is locked with one; it is not kept. */
  viewPage(
    recordId: string,
    page: number,
    width: number,
    password?: string,
  ): Promise<ViewedPage>;
  /** Stops a page still being drawn when superseded or when the reader closes. */
  cancelView(): Promise<void>;
  /** iOS only: native-memory PDF preview, with no document bytes in this bridge.
   * Resolves when the native reader is dismissed. cancelView also stops it. */
  readNativePdf(recordId: string, closeLabel: string): Promise<void>;
  /** Android only (#358): the document is shown by the native PdfRenderer reader, from a sealed
   * in-memory file, with no document bytes in this bridge. `labels` are the words it shows and
   * speaks; "{page}" and "{total}" in `page` and `pageStatus` are filled in natively. Resolves
   * when the native reader is dismissed; cancelView also stops it. */
  readAndroidPdf?(recordId: string, labels: AndroidReaderLabels): Promise<void>;
  /** Where the span `start..end` (UTF-16 units) of page `page`'s readable
   * text, which holds `quoted`, is drawn on the page picture (#292). Exact or
   * nothing: `rects` is empty, with the reason, when the helper cannot tie
   * every character of the span to the glyph that draws it. Computers only. */
  pageBoxes?(
    recordId: string,
    page: number,
    span: { start: number; end: number; quoted: string },
    password?: string,
  ): Promise<PageBoxes>;
  /** Whether the AI helper (#72) has a model on this computer. */
  aiModelStatus(): Promise<ModelStatus>;
  /** A plain-words summary of a document's pages, written by the model on
   * this computer. One run at a time; `aiCancel` stops it. */
  /** With `keep` (the document and the ticket of the text read the pages
   * came from, unchanged), the answer is also kept natively for that
   * document's save and comes with its `keptId` (#212). */
  aiSummarize(
    pages: DocumentPageText[],
    lang: string,
    keep?: { recordId: string; ticket: string },
    answerId?: string,
    /** Told how far this answer's run is, as the helper reports it: counts
     * only (`ai-answer-progress`), matched to `answerId`. */
    onProgress?: (event: SummaryProgressEvent) => void,
  ): Promise<ModelSummary>;
  /** A term explained in plain words, with the sentence it is in. With
   * `recordId`, kept natively for that document's save, as a summary is. */
  aiExplain(
    term: string,
    context: string,
    lang: string,
    recordId?: string,
    answerId?: string,
  ): Promise<ModelExplanation>;
  /** Stops the model's answer in flight, if any. */
  aiCancel(): Promise<void>;
  /** What the speed check measured for the model in use on this computer (#305), or null. */
  aiModelSpeed?(): Promise<unknown>;
  /** Calls `handler` with an answer's own time limit, in milliseconds, as
   * the model is asked it: the automatic lock waits that long at most for
   * it (D19). Returns the way to stop listening. */
  onAiAnswerStarted?(
    handler: (answer: { answerId: string; limitMs: number }) => void,
  ): () => void;
  /** Calls `handler` when a native lock completed (`"closed"` or `"idle"`),
   * or when Windows begins minimizing the window (`"minimized"` with its
   * generation). The screen conceals immediately and acknowledges a minimize
   * only after its DOM is committed. Computers only. Returns the way to stop
   * listening. */
  onVaultLocked?(handler: (locked: VaultLockNotice) => void): () => void;
  /** Current pending Windows minimize generation, if the main WebView is shielded. */
  minimizeLockState?(): Promise<number | null>;
  /** Acknowledges after the concealed screen has committed its DOM, for the matching Windows
   * minimize generation. The native side shows a shielded WebView only after this and its lock
   * worker are both complete. */
  minimizeLockAck?(generation: number): Promise<void>;
  /** Whether the tray check found a document waiting while the vault was locked (#230): the
   * unlock screen shows one fixed sentence when it did. Computers only. */
  trayWaiting?(): Promise<TrayWaiting>;
  /** The same, as it changes. Returns the way to stop listening. */
  onTrayWaiting?(handler: (status: TrayWaiting) => void): () => void;
  /** The whole text of a stored PDF for the AI helper's preview (#72):
   * every page's readable text, read once by the PDF helper on this device.
   * Computers only. `password` is the document's own, when it is locked
   * with one; it is not kept. The result carries the ticket one save
   * needs. `readId` names the screen that asks (a random id of its own), so
   * that its cancel ends only its own read. */
  documentText(
    recordId: string,
    readId: string,
    password?: string,
  ): Promise<DocumentText>;
  /** Stops the text the screen `readId` is still reading: it closed.
   * Another screen's read goes on. */
  cancelDocumentText(readId: string): Promise<void>;
  /** What the vault knows about a document's patient, for the remover:
   * names, birth dates, the provider and the clinic of its delivery. */
  recordKnownDetails(recordId: string): Promise<KnownIdentifiers>;
  /** Opens the save picker for an anonymized text, with a generic name in
   * the app's language. Needs the preview's ticket. The id of the chosen
   * place, or null when cancelled. */
  pickTextExportDestination(
    recordId: string,
    ticket: string,
  ): Promise<string | null>;
  /** Writes the anonymized text where the picker chose, after the native
   * re-check: saved, or refused with the ranges still holding a detail the
   * vault knows. One save ends the ticket. */
  exportTextToPicked(
    pickId: string,
    recordId: string,
    ticket: string,
    text: string,
    kept?: TextRange[],
  ): Promise<TextSaveOutcome>;
  /** The text a copy may put on the clipboard: the same native re-check as
   * a save, on the same text, and the file a save would write. Refused with
   * the same ranges a save gives; a copy never uses up the ticket. */
  copyTextExport(
    recordId: string,
    ticket: string,
    text: string,
    kept?: TextRange[],
  ): Promise<TextCopyOutcome>;
  /** Keeps an AI answer with its document, encrypted. A new answer to the
   * same question (tool, language, term) is the one shown; the old one stays
   * in the vault, hidden, never deleted (D3). */
  /** The answer is the one the native side kept under `keptId` (#212):
   * page code only names it, and gives a summary's source places, one per
   * sentence. */
  saveAiResult(
    recordId: string,
    keptId: string,
    sources?: (SourceSpan | null)[],
  ): Promise<AiResultInfo>;
  /** The AI answers kept with a document, newest first. */
  aiResults(recordId: string): Promise<AiResultInfo[]>;
  /** One kept answer's text. */
  readAiResult(recordId: string, resultId: string): Promise<string>;
  /** Sets a vault aside after a native confirmation; false when it was declined. `vaultName`: the
   * vault username typed on the unlock screen (#489); without one, the vault the screen is on. */
  reset(confirmation: string, vaultName?: string): Promise<boolean>;
}

export type VaultLockNotice =
  | { by: "closed" | "idle" }
  | { by: "minimized"; generation: number };

/** What the vault knows about a document's patient (#72 part B). */
export interface KnownIdentifiers {
  names: string[];
  /** As "1961-04-17". */
  birthDates: string[];
  doctorNames: string[];
  clinicNames: string[];
}

/** How a text save ended (#72 part B, AI-02). */
export interface TextSaveOutcome {
  saved: boolean;
  /** Ranges of the text, in UTF-16 units, that still hold a detail the
   * vault knows or a character the cleaning drops. Empty when saved. */
  hits: { start: number; end: number }[];
}

/** A range of the text, in UTF-16 units: a medical term the patient kept (#366). A claim the
 * native re-check checks against its own list, never a fact. */
export interface TextRange {
  start: number;
  end: number;
}

/** How a copy ended: the approved file text, to put on the clipboard as it
 * is, or a refusal with a save's ranges. */
export interface TextCopyOutcome {
  approved: string | null;
  hits: { start: number; end: number }[];
}

export interface PublicError {
  code?: string;
  message?: string;
  messageKey?: string;
  noteKey?: string;
  damageRecord?: { name: string; at: number; person?: string };
  /** The document a failure is about, if it is about one. */
  recordId?: string;
  /** A sentence to add after the message, about how the failure came about. */
  note?: string;
  /** How long to wait before the next try: after several wrong ones, or
   * when the clinic portal asked myCarlos to wait. */
  retryAfterMs?: number;
  /** For an AI refusal for lack of memory (`aiMemory`, #305): what a start needs and what is
   * free now, in bytes (no `availableBytes` when this computer could not say). */
  memory?: { neededBytes: number; availableBytes?: number };
}

/** A box the patient typed in, named in the language in use ("the folder
 * name"), for "Check …, then try again." */
export type BoxKey = Extract<MessageKey, `box.${string}`>;

/** "a, b and c" in the language in use. English has no comma before "and",
 * as before. */
const listed = (items: string[]) => {
  const locale = getLocale();
  return new Intl.ListFormat(locale === "en" ? "en-GB" : locale, {
    type: "conjunction",
  }).format(items);
};

/** Of the boxes named with what was typed in them, those holding a control
 * character: at setup, the one refusal of typed text that the screen does not
 * catch first. None: a refusal is not about what was typed, as far as the
 * screen can tell, and is not blamed on a box. */
export function boxesWithControlCharacters(
  typed: [value: string, box: BoxKey][],
): BoxKey[] | undefined {
  const boxes = typed
    .filter(([value]) => /\p{Cc}/u.test(value))
    .map(([, box]) => box);
  return boxes.length ? boxes : undefined;
}

/** Refusals the app words itself, in the language in use, by their code: a
 * vault or backup that a newer myCarlos saved is not damaged, and updating
 * opens it. */
const ownWording: Readonly<Record<string, MessageKey>> = {
  vault_newer_format: "error.newerFormat.vault",
  backup_newer_format: "error.newerFormat.backup",
  new_marker_capacity: "notificationsPage.markerCapacity",
  profile_aliases_too_many: "handover.import.error.previousNamesTooMany",
};

/** The message for a failed vault operation. `boxes` names, in plain words,
 * what the patient typed for it ("the folder name"): a refusal of what was
 * typed then says which box to check (#69). */
export function vaultErrorMessage(error: unknown, boxes?: BoxKey[]): string {
  if (error instanceof UiError)
    return typeof error.uiText === "string"
      ? error.uiText
      : error.uiText.render();
  const portalErrors = {
    approval_expired: "portal.approvalExpired",
    approval_cancelled: "portal.approvalCancelled",
    approval_refused: "portal.approvalRefused",
    approval_contact_clinic: "portal.approvalContact",
    approval_missing: "portal.approvalMissing",
    approval_reply_invalid: "portal.approvalReplyInvalid",
    approval_still_open: "portal.approvalStillOpen",
    portal_device_removed: "portal.deviceRemoved",
    portal_refused: "portal.approvalUnanswered",
    portal_link_address: "portal.errorAddress",
    portal_link_code: "portal.errorCode",
    portal_link_qr: "portal.errorQr",
    portal_link_device_name: "portal.errorDeviceName",
    portal_link_code_rejected: "portal.errorCodeRejected",
    portal_link_keys_missing: "portal.errorKeys",
    portal_link_device_exists: "portal.errorExists",
    portal_link_incomplete: "portal.errorIncomplete",
    portal_busy: "portal.errorBusy",
    portal_rate_limited: "portal.errorRateLimited",
    pickup_refused: "portal.errorRefused",
    pickup_damaged: "portal.errorDamaged",
    approval_code_mismatch: "portal.codeMismatch",
    approval_code_locked: "portal.codeLocked",
    approval_code_not_open: "portal.codeNotOpen",
    approval_code_format: "portal.codeFormat",
    approval_code_refused: "portal.codeRefused",
    document_check_busy: "notifications.checkBusy",
  } as const;
  for (const [code, key] of Object.entries(portalErrors))
    if (hasErrorCode(error, code)) {
      // The portal may say how long to wait (#131).
      const wait = (error as PublicError).retryAfterMs;
      return typeof wait === "number" && wait > 0
        ? `${t(key)} ${t("error.retryIn", { count: Math.ceil(wait / 1000) })}`
        : t(key);
    }
  if (boxes?.length && hasErrorCode(error, "invalid"))
    return t("error.checkBoxes", {
      boxes: listed(boxes.map((box) => t(box))),
    });
  const code =
    typeof error === "object" && error !== null
      ? (error as PublicError).code
      : undefined;
  if (typeof code === "string" && Object.hasOwn(ownWording, code))
    return t(ownWording[code]);
  if (typeof error === "object" && error !== null) {
    const { message, messageKey, note, noteKey, retryAfterMs, damageRecord } =
      error as PublicError;
    const knownKey = (key: unknown): key is MessageKey => hasMessageKey(key);
    const translatedMessage = knownKey(messageKey) ? t(messageKey) : undefined;
    if (translatedMessage !== undefined || typeof message === "string") {
      const parts = [
        damageRecord
          ? damageText(damageRecord)
          : (translatedMessage ?? message),
      ];
      if (knownKey(noteKey)) parts.push(t(noteKey));
      else if (typeof note === "string") parts.push(note);
      if (typeof retryAfterMs === "number" && retryAfterMs > 0) {
        const seconds = Math.ceil(retryAfterMs / 1000);
        parts.push(t("error.retryIn", { count: seconds }));
      }
      return parts.join(" ");
    }
  }
  return t("error.fallback");
}

/** Resolve a damaged document's own values once in the selected language. */
function damageText(record: NonNullable<PublicError["damageRecord"]>): string {
  // As the computer writes dates, whatever language myCarlos uses (Ben,
  // 21 Oct): a Canadian computer writes 2026-01-15, never 1/15/2026.
  const date = new Date(record.at).toLocaleDateString();
  const where = t(
    record.person ? "error.damaged.whereFor" : "error.damaged.where",
    { date, person: record.person ?? "" },
  );
  return t("error.damaged", { name: record.name, where });
}

/** A backup refused over one document that no longer reads, named: the
 * native side gives only its id. Any other error is returned as it is. */
export function namedDamage(
  error: unknown,
  vault: Pick<VaultSnapshot, "profiles" | "records" | "sharedProfileId">,
): unknown {
  if (!hasErrorCode(error, "damaged_document")) return error;
  const id = (error as PublicError).recordId;
  const record = vault.records.find((candidate) => candidate.id === id);
  if (!record) return error;
  // Two documents can share a name: when it was added, and whose records
  // hold it if there is more than one person's, tell them apart.
  const profile =
    vault.profiles.length > 1
      ? vault.profiles.find((candidate) => candidate.id === record.profileId)
      : undefined;
  const damageRecord = {
    name: record.displayName,
    at: record.importedAtMs,
    ...(profile &&
      profile.id !== vault.sharedProfileId && { person: profile.displayName }),
  };
  return {
    ...(error as PublicError),
    damageRecord,
    get message() {
      return damageText(damageRecord);
    },
  };
}

/** The note a failure carries about how it came about, if any. */
export function vaultErrorNote(error: unknown): string | null {
  if (typeof error !== "object" || error === null) return null;
  const { note, noteKey } = error as PublicError;
  return hasMessageKey(noteKey)
    ? t(noteKey as MessageKey)
    : typeof note === "string"
      ? note
      : null;
}

function hasErrorCode(error: unknown, code: string): boolean {
  return (
    typeof error === "object" &&
    error !== null &&
    (error as PublicError).code === code
  );
}

/** One page of a stored document, drawn by myCarlos's PDF helper: a `data:`
 * URL of its picture, and its text for screen readers and copying. */
export interface ViewedPage {
  pageCount: number;
  width: number;
  height: number;
  image: string;
  /** Legacy extraction, unchanged for consumers that require its exact output. */
  text: string;
  /** Reader-only extraction retaining supported PDF line-position boundaries. */
  readableText?: string;
}

/** Where a quoted span is on a page picture (#292): one rectangle per line
 * run, as fractions of the picture's width and height from its top left
 * ([left, top, right, bottom]), or none, with why. */
export interface PageBoxes {
  rects: [number, number, number, number][];
  /** Why there is no box, for tests and support; never shown as such. */
  absent?: string;
}

/** True when the native side refused with `code`. */
export function hasVaultErrorCode(error: unknown, code: string): boolean {
  return hasErrorCode(error, code);
}

/** True when the native side reports that the vault is locked, for example by
 * its own idle deadline while this screen was not running. */
export const isLockedError = (error: unknown) => hasErrorCode(error, "locked");

/** True when the vault is in read-only recovery mode. */
export const isRecoveryModeError = (error: unknown) =>
  hasErrorCode(error, "recovery_mode");

/** True when a password did not open a locked PDF (#54): the patient may try
 * again. */
export const isWrongPdfPassword = (error: unknown) =>
  hasErrorCode(error, "pdf_wrong_password");

/** True when an operation stopped because a lock was requested while it ran
 * (the vault may still be open if that lock found it no longer due). */
export const isCancelledError = (error: unknown) =>
  hasErrorCode(error, "cancelled");

/** True when typed-back groups of a recovery key, or a recovery key, do not
 * match what was expected. */
export const isRecoveryKeyTypo = (error: unknown) =>
  hasErrorCode(error, "recovery_key_typo");

/** True when a restore was checked but has not yet replaced the vault: the
 * next start puts it in place. */
export const isRestoreUnfinished = (error: unknown) =>
  hasErrorCode(error, "restore_unfinished");

/** True when the native side reports that there is no vault to unlock or erase. */
export const isMissingVaultError = (error: unknown) =>
  hasErrorCode(error, "missing");

function isNativeRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function createVaultBridge(): VaultBridge {
  const native = isNativeRuntime();
  // A delayed cancellation must finish before a newer page takes a native
  // ticket. Keep this on the bridge, including across reader close/reopen.
  let pendingViewCancellation: Promise<void> | undefined;
  let viewGeneration = 0;
  return {
    native,
    status: () => invoke<VaultStatus>("vault_status"),
    passphraseRules: (passphrase, initialProfileName) =>
      invoke<PassphraseRules>("vault_passphrase_rules", {
        request: { passphrase, initialProfileName },
      }),
    create: (passphrase, initialProfileName, vaultName) =>
      invoke<VaultSnapshot>("vault_create", {
        // An undefined `vaultName` is left out of the JSON: the vault is made as before.
        request: { passphrase, initialProfileName, vaultName },
      }),
    unlock: (passphrase) =>
      invoke<VaultSnapshot>("vault_unlock", { request: { passphrase } }),
    unlockNamed: (name, passphrase) =>
      invoke<VaultSnapshot>("vault_unlock_named", {
        request: { name, passphrase },
      }),
    addVault: (name, passphrase, initialProfileName) =>
      invoke<VaultSnapshot>("vault_add_vault", {
        request: { name, passphrase, initialProfileName },
        // The words of the device's own confirmation dialog (#562).
        locale: getLocale(),
      }),
    lock: () => {
      viewGeneration += 1;
      return invoke<void>("vault_lock");
    },
    touch: () => invoke<void>("vault_touch"),
    setAutoLock: (minutes) =>
      invoke<void>("vault_set_auto_lock", { request: { minutes } }),
    platform: () =>
      invoke<{ platform: string }>("runtime_info").then(
        (info) => info.platform,
      ),
    speedTestInBuild: () =>
      invoke<{ speedTest?: unknown }>("runtime_info").then((info) =>
        typeof info.speedTest === "boolean" ? info.speedTest : null,
      ),
    buildType: () =>
      invoke<{ buildType?: unknown }>("runtime_info").then((info) =>
        info.buildType === "evaluation" || info.buildType === "release"
          ? info.buildType
          : null,
      ),
    audioOutputs: () => invoke<AudioOutput[]>("audio_outputs"),
    playTestClip: (clip) => invoke<void>("audio_play_clip", { request: clip }),
    stopTestClip: () => invoke<void>("audio_stop_clip"),
    snapshot: () => invoke<VaultSnapshot>("vault_snapshot"),
    history: () => invoke<AuditHistoryView>("vault_history"),
    checkDocuments: () => invoke("vault_check_documents"),
    restartDeviceApproval: (linkId) =>
      invoke("vault_restart_device_approval", { linkId }),
    forgetRefusedDeliveries: (linkId) =>
      invoke("vault_forget_refused_deliveries", { linkId }),
    removePortalLink: (linkId) =>
      invoke("vault_portal_remove_link", { linkId }),
    stopCheckingPortalLink: (linkId) =>
      invoke("vault_portal_stop_checking_link", { linkId }),
    removeIncompletePortalLinks: () =>
      invoke("vault_portal_remove_incomplete_links"),
    sendClinics: () => invoke<ClinicSend[]>("vault_send_clinics"),
    sendablePdfs: () => invoke<SendablePdf[]>("vault_sendable_pdfs"),
    sendToClinic: (linkId, requestRef, recordId) =>
      invoke<SendReply>("vault_send_to_clinic", {
        request: { linkId, requestRef, recordId },
      }),
    resumeSend: (messageId) =>
      invoke<SendReply>("vault_resume_send", { messageId }),
    sentMessages: () => invoke<SentList>("vault_sent_messages"),
    requestDeviceApproval: (linkId) =>
      invoke("vault_request_device_approval", { linkId }),
    submitApprovalCode: (linkId, code) =>
      invoke("vault_submit_approval_code", { linkId, code }),
    refreshDeviceApproval: (linkId) =>
      invoke<PortalApprovalCheck>("vault_refresh_device_approval", { linkId }),
    linkPortal: (request) =>
      invoke<PortalLinkSummary>("vault_portal_link", { request }),
    parseLinkQr: (payload) =>
      invoke<ScannedLink>("vault_portal_parse_link_qr", { payload }),
    scanLinkQr: (labels) =>
      invoke<LinkQrScan>("vault_scan_link_qr", { labels }),
    connectPortal: (request) => invoke("vault_portal_connect", { request }),
    changePassphrase: (currentPassphrase, newPassphrase) =>
      invoke<void>("vault_change_passphrase", {
        request: { currentPassphrase, newPassphrase },
      }),
    beginRecoveryKey: (passphrase) =>
      invoke<string>("vault_recovery_key_begin", { request: { passphrase } }),
    confirmRecoveryKey: (groups) =>
      invoke<VaultSnapshot | null>("vault_recovery_key_confirm", {
        locale: getLocale(),
        request: { groups },
      }),
    saveRecoveryKit: () =>
      invoke<boolean>("vault_recovery_kit_save", { locale: getLocale() }),
    benchmarkKdf: () => invoke<SpeedTestReport>("kdf_benchmark"),
    recoveryKeyLabel: () => invoke<string>("vault_recovery_key_label"),
    cancelRecoveryKey: () => invoke<void>("vault_recovery_key_cancel"),
    recover: (recoveryKey, newPassphrase, vaultName) =>
      invoke<RecoverOutcome>("vault_recover", {
        request: { name: vaultName, recoveryKey, newPassphrase },
      }),
    pickBackupDestination: (localDate) =>
      invoke<string | null>("vault_backup_pick", { request: { localDate } }),
    saveBackupToPicked: (pickId, leaveVideosOut = false) =>
      invoke<SavedBackup>("vault_backup_picked", {
        // The patient's own calendar day, for the backup reminder (a UTC day
        // would call an 8 pm backup tomorrow's).
        request: {
          pickId,
          leaveVideosOut,
          localDate: localDateText(new Date()),
        },
      }),
    backupSize: () => invoke<BackupSize>("vault_backup_size"),
    snoozeBackupReminder: () =>
      invoke<void>("vault_backup_reminder_snooze", {
        localDate: localDateText(new Date()),
      }),
    leftOutRecords: () => invoke<string[]>("vault_left_out_records"),
    prepareProfileExport: (request) =>
      invoke<ProfileExportPrepared>("vault_profile_export_prepare", {
        request,
      }),
    pickProfileExportDestination: (exportId, localDate) =>
      invoke<string | null>("vault_profile_export_pick", {
        request: { exportId, localDate },
      }),
    saveProfileExportToPicked: (pickId) =>
      invoke<SavedProfileExport>("vault_profile_export_picked", {
        request: { pickId },
      }),
    pickProfileImportSource: () =>
      invoke<string | null>("vault_profile_import_pick"),
    profileImportKeyKind: (pickId) =>
      invoke<"key" | "passphrase">("vault_profile_import_key_kind", {
        request: { pickId },
      }),
    inspectProfileImport: (request) =>
      invoke<ProfileImportPreview>("vault_profile_import_inspect", {
        request: { ...request, today: localDateText(new Date()) },
      }),
    importProfile: (request) =>
      invoke<ProfileImportOutcome>("vault_profile_import", {
        request: { ...request, today: localDateText(new Date()) },
      }),
    pickRestoreSource: () =>
      invoke<string | null>("vault_restore_pick", { locale: getLocale() }),
    inspectRestore: (pickId, credential, vaultName) =>
      invoke<RestorePreview>("vault_restore_inspect", {
        request: { pickId, ...credential, name: vaultName },
      }),
    restore: (pickId, credential, replace, vaultName) =>
      invoke<boolean>("vault_restore", {
        locale: getLocale(),
        request: {
          pickId,
          ...credential,
          replace,
          localDate: localDateText(new Date()),
          name: vaultName,
        },
      }),
    createProfile: (displayName, details = {}) =>
      invoke<string>("vault_create_profile", {
        request: { displayName, details, today: localDateText(new Date()) },
      }),
    renameProfile: (profileId, displayName) =>
      invoke<void>("vault_rename_profile", {
        request: { profileId, displayName },
      }),
    updateProfileDetails: (profileId, details) =>
      invoke<void>("vault_update_profile_details", {
        request: { profileId, details, today: localDateText(new Date()) },
      }),
    sharedIdentity: (recordId) =>
      invoke<FoundIdentity | null>("vault_shared_identity", { recordId }),
    createFolder: (profileId, parentId, name) =>
      invoke<string>("vault_create_folder", {
        request: { profileId, parentId, name },
      }),
    updateFolder: (folderId, parentId, name) =>
      invoke<void>("vault_update_folder", {
        request: { folderId, parentId, name },
      }),
    renameRecord: (recordId, name) =>
      invoke<void>("vault_rename_record", { request: { recordId, name } }),
    assignFolders: (recordId, folderIds) =>
      invoke<void>("vault_assign_folders", {
        request: { recordId, folderIds },
      }),
    assignFoldersBatch: (recordIds, folderIds) =>
      invoke<void>("vault_assign_folders_batch", {
        request: { recordIds, folderIds },
      }),
    pickImportFiles: (profileId, folderIds) =>
      invoke<string | null>("vault_import_pick", {
        locale: getLocale(),
        request: { profileId, folderIds },
      }),
    importPickedFiles: (pickId, profileId, folderIds) =>
      invoke<ImportOutcome>("vault_import_picked", {
        request: { pickId, profileId, folderIds },
      }),
    pickImportAny: (profileId, folderIds) =>
      invoke<ImportPick | null>("vault_import_any_pick", {
        locale: getLocale(),
        request: { profileId, folderIds },
      }),
    pickImportVideo: (profileId, folderIds) =>
      invoke<string | null>("vault_import_video_pick", {
        locale: getLocale(),
        request: { profileId, folderIds },
      }),
    importPickedVideo: (pickId, profileId, folderIds) =>
      invoke<VideoImportResult>("vault_import_video_picked", {
        request: { pickId, profileId, folderIds },
      }),
    videoImportProgress: () =>
      invoke<VideoImportProgress>("vault_video_import_progress"),
    videoImportCancel: (pickId) =>
      pickId
        ? invoke<void>("vault_video_import_cancel", { pickId })
        : invoke<void>("vault_video_import_cancel"),
    pickExportDestination: (recordId) =>
      // The patient's own date, for the neutral name the save dialog suggests.
      invoke<string | null>("vault_export_pick", {
        request: { recordId, localDate: localDateText(new Date()) },
      }),
    exportToPicked: (pickId, recordId) =>
      invoke<void>("vault_export_picked", { request: { pickId, recordId } }),
    savePhoto: (profileId, folderIds, name, jpeg) => {
      // One body, as Tauri carries bytes on every platform: the target's
      // length (4 bytes, big-endian), the target as JSON, then the JPEG.
      // Custom headers do not reach the vault on Windows.
      const target = new TextEncoder().encode(
        JSON.stringify({ profileId, folderIds, name }),
      );
      const request = new Uint8Array(4 + target.length + jpeg.length);
      new DataView(request.buffer).setUint32(0, target.length);
      request.set(target, 4);
      request.set(jpeg, 4 + target.length);
      return invoke<ImportOutcome>("vault_save_photo", request).finally(() =>
        request.fill(0),
      );
    },
    videoStart: (profileId, folderIds, name) =>
      invoke<{ recordingId: string }>("vault_video_start", {
        request: { profileId, folderIds, name },
      }),
    videoAppend: (recordingId, sequence, piece) =>
      // As base64 text in the ordinary arguments: a byte body arrives on
      // Android as a JSON array of numbers several times its size.
      invoke<RecordingProgress>("vault_video_append", {
        request: { recordingId, sequence, data: bytesToBase64(piece) },
      }),
    videoPause: (recordingId) =>
      invoke<void>("vault_video_pause", { request: { recordingId } }),
    videoResume: (recordingId) =>
      invoke<void>("vault_video_resume", { request: { recordingId } }),
    videoStop: (recordingId) =>
      invoke<VideoSaved>("vault_video_stop", { request: { recordingId } }),
    videoSpace: () => invoke<RecordingSpace>("vault_video_space"),
    videoPending: () => invoke<PendingRecordings>("vault_video_pending"),
    videoRecover: (recordingId, keep) =>
      invoke<VideoSaved>("vault_video_recover", {
        request: { recordingId, keep },
      }),
    isVideo: (recordId) =>
      invoke<boolean>("vault_is_video", { request: { recordId } }),
    videoOpen: async (recordId) => {
      const opened = await invoke<{ token: string; totalBytes: number }>(
        "vault_video_open",
        { request: { recordId } },
      );
      // The address the webview shows for the scheme on this platform. Loaded
      // here, when a video is opened, so that nothing else needs it: tests that
      // stand in for the core module with `invoke` alone still load this file.
      const { convertFileSrc } = await import("@tauri-apps/api/core");
      return {
        token: opened.token,
        totalBytes: opened.totalBytes,
        url: convertFileSrc(opened.token, "mycarlos-video"),
      };
    },
    videoClose: (token) =>
      invoke<void>("vault_video_close", { request: { token } }),
    isPhoto: (recordId) =>
      invoke<boolean>("vault_is_photo", { request: { recordId } }),
    viewPhoto: (recordId) =>
      invoke<string>("vault_view_photo", { request: { recordId } }),
    isLockedPdf: (recordId) =>
      invoke<boolean>("vault_is_locked_pdf", { request: { recordId } }),
    unlockPdf: (recordId, password) =>
      invoke<UnlockedPdf>("vault_unlock_pdf", {
        request: { recordId, password },
      }),
    listReceived: () => invoke<ReceivedState>("received_list"),
    acceptReceived: (ids) =>
      ids
        ? invoke<ReceivedAcceptOutcome>("received_accept", {
            request: { ids },
          })
        : invoke<ReceivedAcceptOutcome>("received_accept"),
    discardReceived: (ids) =>
      invoke<number>("received_discard", { request: { ids } }),
    removeReceived: (ids) =>
      invoke<number>("received_remove", { request: { ids } }),
    moveToPerson: (recordIds, profileId, folderIds) =>
      invoke<MoveOutcome>("vault_move_to_person", {
        request: { recordIds, profileId, folderIds },
      }),
    viewPage: async (recordId, page, width, password) => {
      const generation = ++viewGeneration;
      if (pendingViewCancellation) {
        // A failed cancel is still reported to its caller. A new native page
        // ticket can supersede older work, so it need not strand this reader.
        await pendingViewCancellation.catch(() => undefined);
      }
      if (generation !== viewGeneration) throw { code: "cancelled" };
      return invoke<ViewedPage>("vault_view_page", {
        request: { recordId, page, width, password: password ?? null },
      });
    },
    pageBoxes: (recordId, page, span, password) =>
      invoke<PageBoxes>("vault_page_boxes", {
        request: { recordId, page, ...span, password: password ?? null },
      }),
    readAndroidPdf: async (recordId, labels) => {
      const generation = viewGeneration;
      if (pendingViewCancellation) {
        await pendingViewCancellation.catch(() => undefined);
      }
      if (generation !== viewGeneration) throw { code: "cancelled" };
      const activity = new Channel<void>();
      activity.onmessage = () =>
        window.dispatchEvent(new Event(NATIVE_READER_ACTIVITY_EVENT));
      return invoke<void>("vault_read_android_pdf", {
        request: { recordId, labels },
        activity,
      }).finally(() => {
        activity.onmessage = () => undefined;
      });
    },
    cancelView: () => {
      viewGeneration += 1;
      // No newer page can start while this is pending, so one cancellation
      // also covers repeated close/supersede calls during the same wait.
      if (pendingViewCancellation) return pendingViewCancellation;
      const cancellation = invoke<void>("vault_view_cancel");
      pendingViewCancellation = cancellation;
      const clear = () => {
        if (pendingViewCancellation === cancellation) {
          pendingViewCancellation = undefined;
        }
      };
      void cancellation.then(clear, clear);
      return cancellation;
    },
    aiModelStatus: () => invoke<ModelStatus>("ai_model_status"),
    aiSummarize: async (
      pages,
      lang,
      keep,
      answerId = crypto.randomUUID(),
      onProgress,
    ) => {
      // Listening starts before the run does, so that no early event is
      // missed; only this answer's events are passed on. The progress is
      // only for show: a listener that cannot be attached (a refused
      // permission, a webview that will not listen) leaves the summary to
      // run without it, never fails it.
      let unlisten: (() => void) | null = null;
      if (onProgress) {
        try {
          unlisten = await listen<SummaryProgressEvent>(
            "ai-answer-progress",
            (event) => {
              if (event.payload?.answerId === answerId)
                onProgress(event.payload);
            },
          );
        } catch {
          unlisten = null;
        }
      }
      try {
        return await invoke<ModelSummary>("ai_summarize", {
          answerId,
          request: { pages, lang, ...keep },
        });
      } finally {
        try {
          unlisten?.();
        } catch {
          // Already gone: nothing to stop.
        }
      }
    },
    aiExplain: (
      term,
      context,
      lang,
      recordId,
      answerId = crypto.randomUUID(),
    ) =>
      invoke<ModelExplanation>("ai_explain", {
        answerId,
        request: { term, context, lang, ...(recordId ? { recordId } : {}) },
      }),
    aiCancel: () => invoke<void>("ai_cancel"),
    aiModelSpeed: () => invoke<unknown>("ai_model_speed"),
    onAiAnswerStarted: (handler) => {
      const stop = listen<{ answerId: string; limitMs: number }>(
        "ai-answer-started",
        (event) => handler(event.payload),
      );
      return () => void stop.then((unlisten) => unlisten());
    },
    onVaultLocked: (handler) => {
      let live = true;
      let newestGeneration = -1;
      const deliver = (notice: VaultLockNotice) => {
        if (!live) return;
        if (notice.by === "minimized") {
          if (notice.generation < newestGeneration) return;
          newestGeneration = notice.generation;
        }
        handler(notice);
      };
      const stop = listen<VaultLockNotice>("vault-locked", (event) =>
        deliver(event.payload),
      );
      let unlisten: (() => void) | undefined;
      const unlistenOnce = () => {
        const stopListening = unlisten;
        unlisten = undefined;
        stopListening?.();
      };
      // Register first, then query, so a minimize event racing page setup is either delivered by
      // the listener or recovered here. The generation check rejects an older delayed reply.
      const registered = stop
        .then((stopListening) => {
          unlisten = stopListening;
          if (!live) {
            unlistenOnce();
            return;
          }
          void (async () => {
            try {
              const { platform } = await invoke<{ platform: string }>(
                "runtime_info",
              );
              if (!live || platform !== "windows") return;
              const generation = await invoke<number | null>(
                "vault_minimize_lock_state",
              );
              if (
                live &&
                typeof generation === "number" &&
                generation > newestGeneration
              )
                deliver({ by: "minimized", generation });
            } catch {
              // Non-Windows builds have no minimize generation.
            }
          })();
        })
        .catch(() => undefined);
      return () => {
        live = false;
        void registered.then(unlistenOnce);
      };
    },
    minimizeLockState: () => invoke<number | null>("vault_minimize_lock_state"),
    minimizeLockAck: (generation) =>
      invoke<void>("vault_minimize_lock_ack", { generation }),
    trayWaiting: () =>
      invoke<unknown>("tray_waiting_status").then(trayWaitingOf),
    onTrayWaiting: (handler) => {
      const stop = listen<unknown>("tray-waiting", (event) =>
        handler(trayWaitingOf(event.payload)),
      );
      return () => void stop.then((unlisten) => unlisten());
    },
    documentText: (recordId, readId, password) =>
      invoke<DocumentText>("vault_document_text", {
        request: { recordId, readId, password: password ?? null },
      }),
    cancelDocumentText: (readId) =>
      invoke<void>("vault_document_text_cancel", { request: { readId } }),
    recordKnownDetails: (recordId) =>
      invoke<KnownIdentifiers>("vault_record_known_details", {
        request: { recordId },
      }),
    pickTextExportDestination: (recordId, ticket) =>
      invoke<string | null>("vault_export_text_pick", {
        request: { recordId, ticket },
        locale: getLocale(),
      }),
    exportTextToPicked: (pickId, recordId, ticket, text, kept) =>
      invoke<TextSaveOutcome>("vault_export_text_picked", {
        request: { pickId, recordId, ticket, text, kept: kept ?? [] },
        locale: getLocale(),
      }),
    copyTextExport: (recordId, ticket, text, kept) =>
      invoke<TextCopyOutcome>("vault_export_text_copy", {
        request: { recordId, ticket, text, kept: kept ?? [] },
        locale: getLocale(),
      }),
    saveAiResult: (recordId, keptId, sources) =>
      invoke<AiResultInfo>("vault_ai_result_save", {
        request: { recordId, keptId, ...(sources ? { sources } : {}) },
      }),
    aiResults: (recordId) =>
      invoke<AiResultInfo[]>("vault_ai_results", { request: { recordId } }),
    readAiResult: (recordId, resultId) =>
      invoke<string>("vault_ai_result_read", {
        request: { recordId, resultId },
      }),
    readNativePdf: async (recordId, closeLabel) => {
      const generation = viewGeneration;
      if (pendingViewCancellation) {
        await pendingViewCancellation.catch(() => undefined);
      }
      if (generation !== viewGeneration) throw { code: "cancelled" };
      const activity = new Channel<void>();
      activity.onmessage = () =>
        window.dispatchEvent(new Event(NATIVE_READER_ACTIVITY_EVENT));
      return invoke<void>("vault_read_native_pdf", {
        request: { recordId, closeLabel },
        activity,
      }).finally(() => {
        activity.onmessage = () => undefined;
      });
    },
    hideProfile: (profileId) =>
      invoke<void>("vault_hide_profile", { request: { profileId } }),
    restoreProfile: (profileId) =>
      invoke<ArrivedWhileHidden[]>("vault_restore_profile", {
        request: { profileId },
      }),
    markSeen: (recordIds) =>
      invoke<void>("vault_mark_seen", { request: { recordIds } }),
    markAllSeen: () => invoke<void>("vault_mark_all_seen"),
    hideFolder: (folderId) =>
      invoke<void>("vault_hide_folder", { request: { folderId } }),
    restoreFolder: (folderId) =>
      invoke<void>("vault_restore_folder", { request: { folderId } }),
    hideRecord: (recordId) =>
      invoke<void>("vault_hide_record", { request: { recordId } }),
    unhideRecord: (recordId) =>
      invoke<void>("vault_unhide_record", { request: { recordId } }),
    hideUnavailableRecords: (
      confirmed,
      hiddenPeopleDocuments = 0,
      hiddenFolderDocuments = 0,
    ) =>
      invoke<string[]>("vault_hide_unavailable_records", {
        request: {
          confirmed,
          hiddenPeopleDocuments,
          ...(hiddenFolderDocuments > 0 ? { hiddenFolderDocuments } : {}),
        },
      }),
    reset: (confirmation, vaultName) =>
      invoke<boolean>("vault_reset", {
        locale: getLocale(),
        request: { confirmation, name: vaultName },
      }),
  };
}

// The vault limits names and passphrases in UTF-8 bytes. An input's `maxLength`
// counts UTF-16 units, so on its own it lets long non-Latin text through to a
// native rejection that cannot say what was wrong.
export const MAX_PASSPHRASE_BYTES = 1024;
const encoder = new TextEncoder();
export const utf8Length = (value: string) => encoder.encode(value).length;

/** Base64 of a piece of video, built in slices so that no spread of a large
 * array is needed. */
export function bytesToBase64(bytes: Uint8Array): string {
  let text = "";
  const slice = 0x8000;
  for (let at = 0; at < bytes.length; at += slice)
    text += String.fromCharCode(...bytes.subarray(at, at + slice));
  return btoa(text);
}
