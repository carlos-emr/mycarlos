import { createHash } from "node:crypto";
import { expect, type Page } from "@playwright/test";
import type { MessageKey } from "../../src/i18n/locales/fluent/keys";
import type { VaultStart } from "./a11y";
import { translate } from "./fluent";

// A fake native side for specs that follow a whole flow to its outcome:
// reading a document, unlocking, saving a copy, hiding, clinic documents and
// recovery keys. Its vault and its answers are copied from `fakeVault` in
// tests/support/a11y.ts, which stays as it is (other specs, and open PRs,
// rely on it). Unlike that one, this fake:
// - records every command with its arguments (fakeCalls), so that a spec can
//   check what the screens asked the native side to do;
// - refuses as the native side does, in its error shape (`PublicError` in
//   src-tauri/src/lib.rs: code, English message, messageKey): a wrong
//   passphrase, a document locked with its own password, a recovery key
//   typed back wrong;
// - can be given the next answer to a command (scriptFake): a refusal, a
//   cancelled picker, or a page still being drawn;
// - keeps its state in sessionStorage, so that it outlives page.reload() as
//   the native vault outlives a reload of its window.
// As in a11y.ts, a command it does not answer is kept in `__unexpectedIpc`
// (kept across reloads too) and thrown, so expectOnlyFakedCommands fails.

/** The passphrase the fake vault opens with: plain words, not a secret. */
export const FAKE_PASSPHRASE = "FAKE passphrase for the fake";
/** The password FAKE Locked.pdf is locked with. */
export const FAKE_DOCUMENT_PASSWORD = "FAKE document password";
/** How many pages every fake document has. */
export const FAKE_PAGE_COUNT = 3;
/** The clinic a fake link is to, and the document a check brings from it. */
export const FAKE_CLINIC = "FAKE Clinic";
export const FAKE_CLINIC_DOCUMENT = "FAKE Clinic letter.pdf";
/** The device code of the first link made, or of the link set up. */
export const FAKE_DEVICE_CODE = "FAKE-DEVICE-1";
/** A link code for which the fake's `vault_portal_connect` links the device but
 * answers with an approval error (#136): the request to the clinic failed. */
export const FAKE_APPROVAL_FAILS_CODE = "FAKE-CODE-APPROVAL-FAILS";
/** Labels of the vault's recovery key, and of a key being set up. */
export const FAKE_KEY_LABEL = "FAKE-KEY1";
/** What the fake device reports for the passphrase speed test (#39): round
 * numbers, under a thousand, so that no locale puts separators in them. */
export const FAKE_SPEED_REPORT = {
  memoryKib: 65536,
  iterations: 3,
  lanes: 1,
  samplesMs: [312, 298, 305],
  medianMs: 305,
  maxMs: 312,
  release: false,
  simulator: false,
  platform: "windows",
  architecture: "x86_64",
  appVersion: "0.0.0-FAKE",
};
export const FAKE_NEW_KEY_LABEL = "FAKE-KEY2";

// Fixed synthetic UUIDs, in the wire format accepted by native Uuid fields.
const UUID_PREFIX = "00000000-0000-4000-8000-";
export const fakeUuid = (index: number) =>
  UUID_PREFIX + index.toString(16).padStart(12, "0");
export const FAKE_IDS = {
  profile: fakeUuid(1),
  folder: fakeUuid(2),
  letters: fakeUuid(3),
  record: fakeUuid(4),
  letter: fakeUuid(5),
  locked: fakeUuid(6),
  unlocked: fakeUuid(7),
  shared: fakeUuid(8),
  clinicLetter: fakeUuid(9),
  link: fakeUuid(101),
  exportPick: fakeUuid(1000),
  backupPick: fakeUuid(1000),
  restorePick: fakeUuid(1000),
  importPick: fakeUuid(1000),
};

const PAGE_TEXT = "FAKE text of page {page} of {name}";

/** The text the fake gives for a page (from 1) of a document. */
export const fakePageText = (name: string, page: number) =>
  PAGE_TEXT.replace("{page}", String(page)).replace("{name}", name);

/** As the native side names a locked PDF's original once a copy is unlocked
 * (`locked_original_name` in src-tauri/src/lib.rs), for a name ending .pdf. */
export const lockedOriginalName = (name: string) =>
  `${name.replace(/\.pdf$/i, "").trimEnd()} (locked original)${name.match(/\.pdf$/i)?.[0] ?? ""}`;

// Crockford base32, as the vault writes recovery keys (src-tauri/src/vault.rs):
// the digits and letters but I, L, O and U.
const CROCKFORD = Array.from({ length: 36 }, (_, value) =>
  value.toString(36).toUpperCase(),
)
  .filter((symbol) => !"ILOU".includes(symbol))
  .join("");

/**
 * A recovery key as myCarlos shows one (7 groups of 4 letters and digits),
 * derived at run time from `seed`: the same seed gives the same key, and no
 * key is written in the tests. FAKE: it opens nothing but this fake.
 */
export function fakeRecoveryKey(seed: string): string {
  const bytes = createHash("sha256")
    .update(`FAKE myCarlos e2e recovery key seed: ${seed}`)
    .digest();
  const symbols = Array.from(
    bytes.subarray(0, 28),
    (byte) => CROCKFORD[byte % 32],
  ).join("");
  return (symbols.match(/.{4}/g) ?? []).join("-");
}

/** The same key with its last letter or digit changed: a typo. */
/** The recovery key the fake's vault has unless a spec gives its own. */
export const FAKE_VAULT_KEY = fakeRecoveryKey("the vault's key");

/** Regex-escapes catalogue text for a pattern a spec builds around it. */
export const escapeRegExp = (text: string) =>
  text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

const en = (key: MessageKey, params?: Parameters<typeof translate>[2]) =>
  translate("en", key, params);

/** My records' heading, once the library is open. */
export const myRecords = (page: Page) =>
  page.getByRole("heading", { name: en("sidebar.myRecords"), exact: true });

/** The fake's own vault's username: "Main", as a vault made before usernames (#489). */
export const FAKE_VAULT_USERNAME = "Main";

/** Types a vault username on the unlock screen, which sends nothing without one (#489). */
export async function fillVaultUsername(
  page: Page,
  name = FAKE_VAULT_USERNAME,
  locale: Parameters<typeof translate>[0] = "en",
) {
  await page
    .getByLabel(translate(locale, "unlock.vaultName"), { exact: true })
    .fill(name);
}

/** The sidebar. */
export const sidebar = (page: Page) =>
  page.getByRole("navigation", { name: en("sidebar.label"), exact: true });

/** Opens a document's details from My records. */
export async function openDetails(page: Page, name: string) {
  await expect(myRecords(page)).toBeVisible();
  await page.getByRole("button", { name, exact: true }).click();
  const details = page.getByRole("dialog", { name, exact: true });
  await expect(
    details.getByRole("button", {
      name: en("interface.RecordDetails.closeDocumentDetails"),
      exact: true,
    }),
  ).toBeVisible();
  return details;
}

export function mistypedKey(key: string): string {
  const last = key.slice(-1);
  const other = CROCKFORD[(CROCKFORD.indexOf(last) + 1) % CROCKFORD.length];
  return key.slice(0, -1) + other;
}

/** A refusal as the native side sends it. */
export interface FakeRefusal {
  code: string;
  message: string;
  messageKey: string;
  retryAfterMs?: number;
}

export function refusal(
  code: string,
  messageKey: MessageKey,
  extra: { retryAfterMs?: number } = {},
): FakeRefusal {
  return { code, message: translate("en", messageKey), messageKey, ...extra };
}

/** The next answer to a command: a value, a refusal, or none ever (a page
 * still being drawn). */
export type FakeOutcome =
  | { resolve: unknown }
  | { reject: FakeRefusal }
  | { pending: true };

export interface FakeVaultSetup {
  start: VaultStart;
  /** The vault's recovery key, or null for none. Default: one, derived. */
  recoveryKey?: string | null;
  /** The key a recovery key setup makes. Default: one, derived. */
  newRecoveryKey?: string;
  /** Adds FAKE Locked.pdf, locked with FAKE_DOCUMENT_PASSWORD. */
  lockedPdf?: boolean;
  /** FAKE Letter.pdf also holds a clinic reading aid (vault format 8). */
  readingAid?: boolean;
  /** A computer that can keep myCarlos running in the background (the tray icon), or one whose
   * icon cannot be made. Default: no such mode. */
  background?: "available" | "noIcon";
  /** A Mac, with its Time Machine choice as it starts (#696); "excludeFails" starts on, and turning
   * it off keeps off but reports that the exclusion could not be set; "includeFails" starts off,
   * and turning it on is kept but the folder stays excluded (native reports `leftOut`). Default:
   * not a Mac. */
  timeMachine?: "off" | "on" | "excludeFails" | "includeFails";
  /** The number of videos the vault holds, as the backup's size answer tells it (#359): above
   * zero the encrypted backup offers "Leave videos out". The fake holds no video file. */
  backupVideos?: number;
  /** Clinic linking is built in: with no clinic linked yet, or with one
   * linked and approved, unless `approval` says the request did not end in
   * approval. */
  portal?: "unlinked" | "linked";
  /** The service date the clinic's document from a check carries, as the
   * clinic sent it ("" = not recorded). Default: none. */
  clinicServiceDate?: string;
  /** With the clinic approved: how many of its documents failed their
   * checks and are remembered as refused (#143); Try again forgets them. */
  refusedDeliveries?: number;
  /** With the clinic approved: why its link cannot be removed (#160): documents from this clinic
   * are saved in the vault, or document notices are on for it. Natively the vault refuses the
   * removal with the code "invalid" in either case. Default: neither. */
  linkKeeps?: "documents" | "notices";
  /** With a clinic linked ("linked" only; anything else is refused by
   * fakeVaultWith) but not approved: the current approval request's state,
   * and whether a new request may be started (natively: an expired or
   * cancelled one, within the request limit; never a refused one). */
  approval?: {
    status: "pending" | "refused" | "expired" | "cancelled";
    canRestart?: boolean;
    /** What the clinic view's read-only status checks find, one entry for each check and the last
     * for every check after it (#194): "pending" is the request still waiting, "accepted" is the
     * clinic's verified approval, saved on the link, and "removed" is the device taken off the
     * portal account, which native saves on the link and answers with the issue
     * `portal_device_removed`. Default: every check finds the request still waiting. */
    checks?: ("pending" | "accepted" | "removed")[];
  };
  /** An iPhone with notices for a closed myCarlos available: the setting is shown, off, and `state` says
   * why notices are not coming once it is on (the iPhone push setting). Default: not an iPhone. */
  iphonePush?: {
    state?:
      | "ok"
      | "refused"
      | "iosOff"
      | "unavailable"
      | "timedOut"
      | "needsAttention";
  };
  /** An Android phone with the notices check connected (#643): the setting is shown, off. `permission`
   * is what the phone's question gets answered ("grant" by default); `blockedLater` makes the phone's
   * Settings block notices after the switch is on; `checkNow` is a test build (the button shows).
   * Default: not an Android phone. */
  androidNotices?: {
    permission?: "grant" | "refuse";
    blockedLater?: boolean;
    scheduleFails?: boolean;
    checkNow?: boolean;
  };
  /** The backup file a restore would choose: what it replaces on this
   * device, whether the vault here differs, the documents it holds (FAKE
   * names), and the passphrase it was made with (the vault's by default). */
  backup?: {
    replaces: "nothing" | "sameVault" | "otherVault" | "unreadable";
    differs?: boolean;
    documents: string[];
    passphrase?: string;
  };
  /** The tray check says a document is waiting (#362), with the day to unlock by when the Portal
   * named an expiry (#726). Default: nothing waiting. */
  trayWaiting?: { unlockBy: string | null };
  /** The vault opens in recovery mode: these documents' encrypted files are
   * missing, so changes are paused until they are hidden as damaged. */
  missingFiles?: string[];
  /** More people in the vault, with the details clinic documents carry. */
  people?: {
    displayName: string;
    fullName?: string;
    birthDate?: string;
    previousFullNames?: string[];
  }[];
  /** Files another app shared to myCarlos, waiting to be added (#61). */
  received?: string[];
  /** What the vault finds on a shared document, by its name: the name and
   * birth date written on it, for the person suggestion. */
  identities?: Record<string, { name: string; birthDate?: string }>;
  /** The history opens damaged: entries before `checkedFromMs` are gone,
   * the later ones proven by the pinned end (D129/D146). */
  damagedHistory?: boolean;
  /** Photos taken with the camera, already in the vault, by name (FAKE
   * names ending in .jpg): each has a small JPEG made at run time. */
  photos?: string[];
  /** Videos already in the vault, by name (FAKE names ending in .mp4): each is a record the
   * library offers to play. The fake holds no video file: `vault_video_open` answers a made-up
   * address, so a journey that plays one supplies the media element's clock itself. */
  videos?: string[];

  /** Clinic documents (FAKE Clinic note 1.pdf ...) the patient has not looked at yet, from
   * "FAKE Clinic One" (and "FAKE Clinic Two" for the last one when `newFromTwoClinics`): each is
   * new until it is opened or "Mark all as seen" is pressed. Default: none. */
  newClinicDocuments?: number;
  newFromTwoClinics?: boolean;
  /** Clinic documents from "FAKE Clinic One" already seen (FAKE Seen clinic note 1.pdf ...),
   * filed an hour apart from 1 Sep 2026: what the Notifications page's Cleared list holds.
   * Default: none. */
  seenClinicDocuments?: number;
  /** The portal address (`portalHost`, #707) that the new and seen clinic documents above came
   * through. Default: none, as on a vault from before #707. */
  clinicPortalHost?: string;
  /** What runtime_info reports: "windows" (default), "macos", "linux",
   * "android" or "ios". A computer has the app's own zoom; a phone has not. */
  platform?: string;
  /** What `runtime_info` says about the passphrase speed test (#579): true in a development or
   * evaluation build, false in a release build. Left out: the answer is not given, and the
   * browser's build flags decide, as they do for a browser run. */
  speedTest?: boolean;
  /** What `runtime_info` says the app was built as (#728): "evaluation" or "release". Left out:
   * the answer is not given, and the web build decides, as it does for a browser run. */
  buildType?: "evaluation" | "release";
  /** The sound outputs the app's native speaker list gives (a Mac: `audio_outputs`, #636 follow-up),
   * by name; each has the id `FAKE-output-<n>`. Left out: none, as on a platform with no native
   * backend. `audio_play_clip` records its call and plays nothing (the fake has no sound hardware). */
  audioOutputs?: string[];
  /** Pages drawn as a FAKE letter (#292), one entry per page: a letterhead
   * drawn as shapes, then `lines` from `top` (a fraction of the page's
   * height) down. A line ending in a space runs on into the next one in the
   * page's text, as a sentence wrapped on the page does. The page's text is
   * these lines, and vault_page_boxes measures where a quote is drawn. */
  drawnPages?: { top: number; lines: string[] }[];
  /** vault_page_boxes answers no box, for this reason (#292). */
  boxesAbsent?: string;
  /** People (by display name) who are hidden when the vault opens (#360). */
  hiddenPeople?: string[];
  /** Folders (by name) already hidden when the vault opens (#574). */
  hiddenFolders?: string[];
  /** The patient the clinic's first delivery names (#340): the document arrives in Shared
   * with me carrying these words. */
  clinicPatient?: {
    name: string;
    birthDate: string;
    linkPerson?: string;
    linkedToHidden?: boolean;
    matchingPeople?: string[];
  };
  /** Documents (by name) that came in a handover file and stand on what the file says (#360):
   * they carry `fileSaysCheckedAtMs` until `__fakeVault.verifyCarried` links their clinic. */
  fileSays?: string[];
  /** This many more documents (FAKE Document 001.pdf ...) in the patient's own place, to check
   * a long list (the library's list scrolls inside its own region). */
  manyDocuments?: number;
  /** More top-level folders in the patient's own place, by name, after FAKE Results and FAKE
   * Letters: long names for the sidebar's rows (#734). */
  extraFolders?: string[];
}

/** The id of the n-th extra person (`people` in the setup), counting from 1. */
export const fakePersonId = (n: number) => fakeUuid(500 + n);

// The refusals the fake makes itself, by message key, in English as the
// native side sends them (the screens show the messageKey's own text).
const NATIVE_MESSAGES: MessageKey[] = [
  "native.error.07",
  "native.error.08",
  "native.error.11",
  "native.error.12",
  "native.error.13",
  "native.error.14",
  "native.error.16",
  "native.error.18",
  "native.error.19",
  "native.error.23",
  "native.error.24",
  "native.error.25",
  "native.error.26",
  "native.error.38",
  "native.error.40",
  "native.error.36",
  "native.error.41",
  "native.error.42",
  "native.error.44",
];

/**
 * Installs the fake: one patient, two folders and two documents, as in
 * a11y.ts's fakeVault, opened with FAKE_PASSPHRASE.
 */
export async function fakeVaultWith(page: Page, setup: FakeVaultSetup) {
  if (setup.approval && setup.portal !== "linked")
    throw new Error('an approval state needs portal: "linked"');
  await page.addInitScript(
    (setup) => {
      const STORE = "mycarlos-e2e-fake-vault";
      type FakeRecord = {
        id: string;
        profileId: string;
        folderIds: string[];
        displayName: string;
        sourceLabel: string;
        mediaType: string;
        plaintextSize: number;
        importedAtMs: number;
        available: boolean;
        /** A clinic document not looked at yet on this device (the New marker). */
        isNew?: boolean;
        /** Whether this clinic document participates in the New marker on this device. */
        newMarkerEligible?: boolean;
        hidden?: { atMs: number; reason: "patient" | "damaged" } | null;
        clinicId?: string;
        clinicName?: string;
        verifiedClinicName?: string;
        portalHost?: string;
        /** What the clinic wrote as the patient, on a document in Shared with me (#340). */
        clinicPatient?: {
          name: string;
          birthDate: string;
          linkPerson?: string;
          linkedToHidden?: boolean;
          matchingPeople?: string[];
        };
        /** What a handover file says of this document's checking (#360). */
        fileSaysCheckedAtMs?: number;
        clinicServiceDate?: string;
        readingAid?: {
          deliveryId: string;
          language: string;
          reviewedAtMs: number;
          notice: { version: string; heading: string; body: string };
          overview: string;
          points: { text: string; evidence: string[] }[];
        };
      };
      type Link = {
        id: string;
        portalBase: string;
        deviceName: string;
        profileId: string | null;
        clinicName: string | null;
        fingerprints: string[];
        incomplete: boolean;
        deviceKeyId: string;
        deviceFingerprint: string;
        approvalRequested: boolean;
        clinicApproved: boolean;
        approvalStatus: string | null;
        approvalReason?: string | null;
        approvalCanRestart?: boolean;
        clinicRemoved?: boolean;
        refusedDeliveries?: number;
        hasDocuments?: boolean;
        noticesEnrolled?: boolean;
      };
      type Snapshot = {
        profiles: {
          id: string;
          displayName: string;
          createdAtMs: number;
          /** Set while the whole person is hidden (#360). */
          hidden?: { atMs: number } | null;
          fullName?: string;
          birthDate?: string;
          previousFullNames?: string[];
        }[];
        folders: {
          id: string;
          profileId: string;
          parentId: string | null;
          name: string;
          createdAtMs: number;
          hiddenAtMs?: number;
        }[];
        records: FakeRecord[];
        recovery: "lostObjects" | null;
        recoveryKeySetAtMs: number | null;
        recoveryKeyLabel: string | null;
        portalLinkingEnabled?: boolean;
        portalLinks?: Link[];
        sharedProfileId?: string;
        // Days only, as the native side keeps them (the patient's own calendar days).
        backupReminder?: {
          savedDay?: number;
          partialDay?: number;
          snoozedUntilDay?: number;
        };
      };
      type Outcome = { resolve?: unknown; reject?: unknown; pending?: true };
      type HistoryEntry = {
        seq: number;
        atMs: number;
        app: string;
        event: string;
        name: string | null;
        oldName: string | null;
        from: string[] | null;
        fromTotal: number | null;
        to: string[] | null;
        toTotal: number | null;
        how: string | null;
        place: string | null;
        previousSession: string | null;
      };
      type State = {
        /** The background mode's two choices, both off until chosen. */
        background: { keepRunning: boolean; startAtLogin: boolean };
        /** A Mac's Time Machine choice (#696). */
        timeMachineIncluded: boolean;
        captureEpoch: string;
        captureSequence: number;
        status: string;
        passphrase: string;
        /** Several vaults (#357): the other vaults on the device, by the name they were given
         * (compared without case or outer spaces), and which one is open ("" is the main one). */
        otherVaults: { name: string; passphrase: string }[];
        /** The main vault's username, compared the same way: "main" unless it was made with one
         * of its own (#489). */
        ownName: string;
        openVault: string;
        recoveryKey: string | null;
        pendingKey: string | null;
        /** Documents locked with their own password, by record id. */
        documentPasswords: Record<string, string>;
        checks: number;
        /** Status checks of an approval request answered so far (`approval.checks`). */
        approvalChecks: number;
        nextRecordId: number;
        nextPickId: number;
        picks: Record<
          string,
          {
            kind: string;
            videoCancelled?: boolean;
            recordId?: string;
            profileId?: string | null;
            folderIds?: string[];
          }
        >;
        /** The files the next import picker "chooses" (FAKE names). */
        importQueue: string[];
        /** The video the next video picker "chooses": refused with a reason, or slow
         * (progress and Cancel can be seen), as asked. */
        videoQueue: {
          name: string;
          refusal: string | null;
          slow: boolean;
        } | null;
        /** Documents that arrived for a hidden person, by person (#360). */
        arrivedWhileHidden: Record<
          string,
          { recordId: string; displayName: string }[]
        >;
        /** Files shared to myCarlos, waiting (#61). */
        received: { id: string; name: string; sourceLabel: string }[];
        /** The next id for a file shared while the page is open. */
        nextReceivedId: number;
        /** The JPEG each photo record shows, as a data: URL, by record id. */
        photoUrls: Record<string, string>;
        /** The ids of the records that are videos. */
        videoIds: Record<string, true>;
        /** What the vault wrote down (#71), as the native side would. */
        history: HistoryEntry[];
        /** Backups saved and the one the restore picker chooses. */
        backupsSaved: number;
        snapshot: Snapshot;
        calls: { command: string; args: unknown }[];
        unexpected: string[];
        script: Record<string, Outcome[]>;
      };
      type Request = {
        passphrase?: string;
        initialProfileName?: string;
        vaultName?: string;
        recordId?: string;
        recordIds?: string[];
        folderIds?: string[];
        folderId?: string;
        parentId?: string | null;
        name?: string;
        page?: number;
        width?: number;
        password?: string | null;
        recoveryKey?: string;
        newPassphrase?: string;
        groups?: { index: number; value: string }[];
        portalBase?: string;
        code?: string;
        deviceName?: string;
        profileId?: string | null;
        currentPassphrase?: string;
        displayName?: string;
        details?: {
          fullName?: string;
          birthDate?: string;
          previousFullNames?: string[];
        };
        confirmed?: string[];
        hiddenPeopleDocuments?: number;
        hiddenFolderDocuments?: number;
        pickId?: string;
        replace?: boolean;
        confirmation?: string;
      };
      type Args = {
        pickId?: string;
        request?: Request;
        linkId?: string;
        recordId?: string;
        locale?: string;
        /** vault_save_photo's body, parsed: the name and the JPEG. */
        photo?: { name: string; jpeg: Uint8Array };
      };

      const copy = <T>(value: T): T =>
        value === undefined ? value : JSON.parse(JSON.stringify(value));

      const makeUuid = (index: number) =>
        setup.uuidPrefix + index.toString(16).padStart(12, "0");
      const link = (n: number, portalBase: string, approved: boolean) => ({
        id: makeUuid(100 + n),
        portalBase,
        deviceName: "FAKE device",
        profileId: null,
        clinicName: setup.clinic,
        fingerprints: [],
        incomplete: false,
        deviceKeyId: `FAKE-DEVICE-${n}`,
        deviceFingerprint: `FAKE FINGERPRINT ${n}`,
        approvalRequested: approved,
        clinicApproved: approved,
        approvalStatus: approved ? "accepted" : null,
      });

      /** A small JPEG, made here rather than kept as bytes in the test. It
       * must stay tiny: the whole state, URLs included, is written to
       * sessionStorage on every save. */
      const makeJpegUrl = (): string => {
        const canvas = document.createElement("canvas");
        canvas.width = 16;
        canvas.height = 16;
        const context = canvas.getContext("2d");
        if (context) {
          context.fillStyle = "#4466aa";
          context.fillRect(0, 0, 16, 16);
        }
        return canvas.toDataURL("image/jpeg");
      };
      const jpegUrlOf = (jpeg: Uint8Array): string => {
        let binary = "";
        for (const byte of jpeg) binary += String.fromCharCode(byte);
        return `data:image/jpeg;base64,${btoa(binary)}`;
      };

      const initial = (): State => {
        const records: FakeRecord[] = [
          {
            id: setup.ids.record,
            profileId: setup.ids.profile,
            folderIds: [setup.ids.folder],
            displayName: "FAKE Bloodwork.pdf",
            sourceLabel: "Manual import — unverified",
            mediaType: "application/pdf",
            plaintextSize: 2048,
            importedAtMs: Date.UTC(2026, 9, 2, 12),
            available: true,
          },
          {
            id: setup.ids.letter,
            profileId: setup.ids.profile,
            folderIds: [],
            displayName: "FAKE Letter.pdf",
            sourceLabel: "Manual import — unverified",
            mediaType: "application/pdf",
            plaintextSize: 1024,
            importedAtMs: Date.UTC(2026, 9, 3, 12),
            available: true,
            ...(setup.readingAid
              ? {
                  readingAid: {
                    deliveryId: "00000000-0000-4000-8000-0000000000a1",
                    language: "en",
                    reviewedAtMs: Date.UTC(2026, 9, 3, 11),
                    notice: {
                      version: "carlos-5537-en-1",
                      heading: "FAKE notice heading",
                      body: "FAKE notice body: this reading aid was produced by software.\n\nFAKE second paragraph: open the original for what your clinic recorded.",
                    },
                    overview: "FAKE overview of the letter.",
                    points: [
                      {
                        text: "FAKE point: a follow-up is planned.",
                        evidence: ["FAKE quote from the letter."],
                      },
                    ],
                  },
                }
              : {}),
          },
        ];
        const documentPasswords: Record<string, string> = {};
        if (setup.lockedPdf) {
          records.push({
            id: setup.ids.locked,
            profileId: setup.ids.profile,
            folderIds: [],
            displayName: "FAKE Locked.pdf",
            sourceLabel: "Manual import — unverified",
            mediaType: "application/pdf",
            plaintextSize: 3072,
            importedAtMs: Date.UTC(2026, 9, 4, 12),
            available: true,
          });
          documentPasswords[setup.ids.locked] = setup.documentPassword;
        }
        for (let index = 0; index < setup.newClinicDocuments; index += 1) {
          records.push({
            // Past the 99th, ids come from a range of their own: 1000 and up are import picks.
            id: makeUuid(index < 99 ? 900 + index + 1 : 0x100000 + index),
            profileId: setup.ids.profile,
            folderIds: [],
            displayName: `FAKE Clinic note ${index + 1}.pdf`,
            sourceLabel: "Clinic delivery",
            mediaType: "application/pdf",
            plaintextSize: 1500 + index,
            importedAtMs: Date.UTC(2026, 9, 6, 12, index),
            available: true,
            isNew: true,
            newMarkerEligible: true,
            clinicId:
              setup.newFromTwoClinics && index === setup.newClinicDocuments - 1
                ? "FAKE-clinic-two"
                : "FAKE-clinic-one",
            clinicName:
              setup.newFromTwoClinics && index === setup.newClinicDocuments - 1
                ? "FAKE Clinic Two"
                : "FAKE Clinic One",
            verifiedClinicName:
              setup.newFromTwoClinics && index === setup.newClinicDocuments - 1
                ? "FAKE Clinic Two"
                : "FAKE Clinic One",
            ...(setup.clinicPortalHost
              ? { portalHost: setup.clinicPortalHost }
              : {}),
          });
        }
        for (let index = 0; index < setup.seenClinicDocuments; index += 1) {
          records.push({
            id: makeUuid(0x200000 + index),
            profileId: setup.ids.profile,
            folderIds: [],
            displayName: `FAKE Seen clinic note ${index + 1}.pdf`,
            sourceLabel: "Clinic delivery",
            mediaType: "application/pdf",
            plaintextSize: 1800 + index,
            importedAtMs: Date.UTC(2026, 8, 1, 12) + index * 3_600_000,
            available: true,
            newMarkerEligible: true,
            clinicId: "FAKE-clinic-one",
            clinicName: "FAKE Clinic One",
            verifiedClinicName: "FAKE Clinic One",
            ...(setup.clinicPortalHost
              ? { portalHost: setup.clinicPortalHost }
              : {}),
          });
        }
        const photoUrls: Record<string, string> = {};
        for (const [index, name] of setup.photos.entries()) {
          const id = makeUuid(800 + index + 1);
          records.push({
            id,
            profileId: setup.ids.profile,
            folderIds: [],
            displayName: name,
            sourceLabel: "Manual import — unverified",
            // As the vault stores a photo: bytes it does not name.
            mediaType: "application/octet-stream",
            plaintextSize: 1234,
            importedAtMs: Date.UTC(2026, 9, 5, 12),
            available: true,
          });
          photoUrls[id] = makeJpegUrl();
        }
        const videoIds: Record<string, true> = {};
        for (const [index, name] of (setup.videos ?? []).entries()) {
          const id = makeUuid(900 + index + 1);
          records.push({
            id,
            profileId: setup.ids.profile,
            folderIds: [],
            displayName: name,
            sourceLabel: "Manual import — unverified",
            // As the vault stores a video: bytes it does not name.
            mediaType: "application/octet-stream",
            plaintextSize: 4096,
            importedAtMs: Date.UTC(2026, 9, 6, 12),
            available: true,
          });
          videoIds[id] = true;
        }
        for (let index = 1; index <= (setup.manyDocuments ?? 0); index++) {
          records.push({
            id: makeUuid(2000 + index),
            profileId: setup.ids.profile,
            folderIds: [],
            displayName: `FAKE Document ${String(index).padStart(3, "0")}.pdf`,
            sourceLabel: "Manual import — unverified",
            mediaType: "application/pdf",
            plaintextSize: 2048,
            importedAtMs: Date.UTC(2026, 9, 6, 12) + index * 60_000,
            available: true,
          });
        }
        for (const record of records) {
          if (setup.missingFiles.includes(record.displayName))
            record.available = false;
        }
        const hasKey = setup.start !== "absent" && setup.recoveryKey !== null;
        const snapshot: Snapshot = {
          profiles: [
            {
              id: setup.ids.profile,
              displayName: "FAKE Patient",
              createdAtMs: 1,
            },
          ],
          folders: [
            {
              id: setup.ids.folder,
              profileId: setup.ids.profile,
              parentId: null,
              name: "FAKE Results",
              createdAtMs: Date.UTC(2026, 9, 1, 12),
            },
            {
              id: setup.ids.letters,
              profileId: setup.ids.profile,
              parentId: null,
              name: "FAKE Letters",
              createdAtMs: Date.UTC(2026, 9, 1, 13),
            },
          ],
          records,
          recovery: setup.missingFiles.length ? "lostObjects" : null,
          recoveryKeySetAtMs: hasKey ? 1 : null,
          recoveryKeyLabel: hasKey ? setup.keyLabel : null,
        };
        if (setup.portal) {
          snapshot.portalLinkingEnabled = true;
          const approval = setup.approval;
          snapshot.portalLinks =
            setup.portal === "linked"
              ? [
                  approval
                    ? {
                        ...link(1, "https://fake-clinic.example.com", false),
                        approvalRequested: true,
                        approvalStatus: approval.status,
                        approvalCanRestart:
                          approval.canRestart ??
                          ["expired", "cancelled"].includes(approval.status),
                      }
                    : {
                        ...link(1, "https://fake-clinic.example.com", true),
                        ...(setup.refusedDeliveries
                          ? { refusedDeliveries: setup.refusedDeliveries }
                          : {}),
                        ...(setup.linkKeeps === "documents"
                          ? { hasDocuments: true }
                          : {}),
                        ...(setup.linkKeeps === "notices"
                          ? { noticesEnrolled: true }
                          : {}),
                      },
                ]
              : [];
        }
        for (const [index, name] of (setup.extraFolders ?? []).entries()) {
          snapshot.folders.push({
            id: makeUuid(0x300000 + index),
            profileId: setup.ids.profile,
            parentId: null,
            name,
            createdAtMs: Date.UTC(2026, 9, 1, 14) + index,
          });
        }
        for (const [index, person] of setup.people.entries()) {
          snapshot.profiles.push({
            id: makeUuid(500 + index + 1),
            displayName: person.displayName,
            createdAtMs: 3 + index,
            ...(person.fullName ? { fullName: person.fullName } : {}),
            ...(person.birthDate ? { birthDate: person.birthDate } : {}),
            ...(person.previousFullNames
              ? { previousFullNames: [...person.previousFullNames] }
              : {}),
          });
        }
        for (const record of snapshot.records)
          if ((setup.fileSays ?? []).includes(record.displayName))
            record.fileSaysCheckedAtMs = Date.UTC(2026, 10, 14, 12);
        for (const profile of snapshot.profiles)
          if ((setup.hiddenPeople ?? []).includes(profile.displayName))
            profile.hidden = { atMs: Date.UTC(2026, 9, 2, 12) };
        for (const folder of snapshot.folders)
          if (setup.hiddenFolders.includes(folder.name))
            folder.hiddenAtMs = Date.UTC(2026, 9, 2, 12);
        const history: HistoryEntry[] = [
          {
            seq: 1,
            atMs: Date.UTC(2026, 9, 1, 12),
            app: "FAKE 0.1.0",
            event: "created",
            name: "FAKE Patient",
            oldName: null,
            from: null,
            fromTotal: null,
            to: null,
            toTotal: null,
            how: null,
            place: null,
            previousSession: null,
          },
        ];
        return {
          captureEpoch: crypto.randomUUID(),
          captureSequence: 0,
          nextRecordId: 401,
          nextPickId: 1000,
          picks: {},
          importQueue: [],
          videoQueue: null,
          arrivedWhileHidden: {},
          backupsSaved: 0,
          received: setup.received.map((name, index) => ({
            id: makeUuid(600 + index + 1),
            name,
            sourceLabel: "Shared to myCarlos",
          })),
          nextReceivedId: 700,
          photoUrls,
          videoIds,
          history,
          status: setup.start,
          passphrase: setup.passphrase,
          otherVaults: [],
          ownName: "main",
          openVault: "",
          recoveryKey: hasKey ? setup.recoveryKey : null,
          pendingKey: null,
          documentPasswords,
          checks: 0,
          approvalChecks: 0,
          background: { keepRunning: false, startAtLogin: false },
          timeMachineIncluded:
            setup.timeMachine === "on" || setup.timeMachine === "excludeFails",
          snapshot,
          calls: [],
          unexpected: [],
          script: {},
        };
      };

      let state: State;
      try {
        const kept = window.sessionStorage.getItem(STORE);
        state = kept ? (JSON.parse(kept) as State) : initial();
      } catch {
        state = initial();
      }
      state.captureEpoch ??= crypto.randomUUID();
      state.captureSequence ??= 0;
      state.nextReceivedId ??= 700;
      state.photoUrls ??= {};
      state.videoIds ??= {};
      const save = () => {
        try {
          window.sessionStorage.setItem(STORE, JSON.stringify(state));
        } catch {
          // No storage here (about:blank): nothing to keep.
        }
      };
      save();
      type Folder = Snapshot["folders"][number];
      const folderPath = (folder: Folder, folders: Folder[]) => {
        const path = [folder];
        for (let depth = 0; depth < folders.length; depth++) {
          const parentId = path.at(-1)?.parentId;
          if (parentId === null) return path;
          const parent = folders.find((entry) => entry.id === parentId);
          if (!parent) break;
          path.push(parent);
        }
        return [];
      };
      const folderReach = (snapshot: Snapshot) => {
        const hiddenPeople = new Set(
          snapshot.profiles
            .filter((person) => person.hidden)
            .map((person) => person.id),
        );
        const paths = new Map(
          snapshot.folders.map((folder) => [
            folder.id,
            folderPath(folder, snapshot.folders),
          ]),
        );
        const visibleFolders = new Set(
          snapshot.folders
            .filter((folder) => {
              const path = paths.get(folder.id) ?? [];
              return (
                !hiddenPeople.has(folder.profileId) &&
                path.length > 0 &&
                path.every((entry) => entry.hiddenAtMs === undefined)
              );
            })
            .map((folder) => folder.id),
        );
        const obscuredByFolder = (record: FakeRecord) =>
          record.folderIds.length > 0 &&
          !record.folderIds.some((id) => visibleFolders.has(id));
        return { hiddenPeople, paths, visibleFolders, obscuredByFolder };
      };
      const captured = () => {
        const capture = {
          epoch: state.captureEpoch,
          sequence: ++state.captureSequence,
        };
        const whole = copy(state.snapshot);
        const {
          hiddenPeople: hiddenIds,
          paths,
          visibleFolders,
          obscuredByFolder,
        } = folderReach(whole);
        const snapshot = {
          ...whole,
          profiles: whole.profiles
            .filter((p) => !p.hidden)
            .map(({ hidden: _hidden, ...rest }) => rest),
          hiddenPeopleDamaged: whole.records.filter(
            (r) =>
              hiddenIds.has(r.profileId) &&
              !r.available &&
              r.hidden?.reason !== "damaged",
          ).length,
          hiddenProfiles: whole.profiles
            .filter((p) => p.hidden)
            .map((p) => ({
              id: p.id,
              displayName: p.displayName,
              hiddenAtMs: p.hidden?.atMs ?? 0,
              documents: whole.records.filter((r) => r.profileId === p.id)
                .length,
            })),
          hiddenFolders: whole.folders.flatMap((folder) => {
            if (
              folder.hiddenAtMs === undefined ||
              hiddenIds.has(folder.profileId) ||
              (folder.parentId !== null && !visibleFolders.has(folder.parentId))
            )
              return [];
            const subtree = new Set(
              whole.folders
                .filter((candidate) =>
                  paths.get(candidate.id)?.includes(folder),
                )
                .map((candidate) => candidate.id),
            );
            return [
              {
                id: folder.id,
                profileId: folder.profileId,
                parentId: folder.parentId,
                name: folder.name,
                hiddenAtMs: folder.hiddenAtMs,
                documents: whole.records.filter((record) =>
                  record.folderIds.some((id) => subtree.has(id)),
                ).length,
                subfolders: subtree.size - 1,
              },
            ];
          }),
          hiddenFoldersDamaged: whole.records.filter(
            (record) =>
              !hiddenIds.has(record.profileId) &&
              obscuredByFolder(record) &&
              !record.available &&
              record.hidden?.reason !== "damaged",
          ).length,
          folders: whole.folders.filter((folder) =>
            visibleFolders.has(folder.id),
          ),
          records: whole.records
            .filter(
              (record) =>
                !hiddenIds.has(record.profileId) && !obscuredByFolder(record),
            )
            .map((record) => ({
              ...record,
              folderIds: record.folderIds.filter((id) =>
                visibleFolders.has(id),
              ),
            })),
          capture,
        };
        save();
        return snapshot;
      };

      // What the fake says a handed-over person's file holds (#360).
      const HANDOVER_SUMMARY = {
        documents: 3,
        hidden: 1,
        folders: 2,
        aiAnswers: 1,
        withClinicEvidence: 1,
        leftOutDamaged: 0,
        evidenceLeftOut: 0,
        historyEntries: 5,
        plaintextBytes: 123456,
      };

      const refuse = (
        code: string,
        messageKey: string,
        extra: Record<string, unknown> = {},
      ) => ({
        code,
        message: setup.messages[messageKey] ?? messageKey,
        messageKey,
        ...extra,
      });
      const recordById = (id: string | undefined) => {
        const found = state.snapshot.records.find((record) => record.id === id);
        if (!found) throw refuse("not_found", "native.error.18");
        return found;
      };
      // As the vault reads a recovery key typed back: case and anything but
      // letters and digits do not matter; I and L are 1, O is 0.
      const symbolsOf = (text: string) =>
        text
          .toUpperCase()
          .replace(/[^\p{L}\p{N}]/gu, "")
          .replace(/[IL]/g, "1")
          .replace(/O/g, "0");
      // A page's picture: drawn here, small; the reader scales it.
      // A FAKE letter page (#292): a letterhead in shapes, then text lines.
      // Sizes are fractions of the page's width, so any width draws the same
      // page, and drawnBoxes measures what drawPage drew.
      const LETTER_ASPECT = 11 / 8.5;
      type Drawn = { top: number; lines: string[] };
      const FONT = 0.021;
      const LEFT = 0.1;
      const LEADING = 1.55;
      const fontAt = (width: number) =>
        `${Math.round(width * FONT * 100) / 100}px Arial, Helvetica, sans-serif`;
      const drawnText = (drawn: Drawn) =>
        drawn.lines
          .map((line) => (line.endsWith(" ") ? line : `${line}\n`))
          .join("")
          .replace(/\n$/, "");
      const baseline = (drawn: Drawn, index: number, width: number) =>
        drawn.top * width * LETTER_ASPECT + index * width * FONT * LEADING;
      const drawPage = (drawn: Drawn, width: number) => {
        const height = Math.round(width * LETTER_ASPECT);
        const canvas = document.createElement("canvas");
        canvas.width = width;
        canvas.height = height;
        const context = canvas.getContext("2d")!;
        context.fillStyle = "#ffffff";
        context.fillRect(0, 0, width, height);
        context.fillStyle = "#b9c4cf";
        context.fillRect(
          width * LEFT,
          height * 0.05,
          width * 0.12,
          width * 0.12,
        );
        context.fillRect(
          width * 0.26,
          height * 0.06,
          width * 0.5,
          width * 0.018,
        );
        context.fillRect(
          width * 0.26,
          height * 0.085,
          width * 0.34,
          width * 0.014,
        );
        context.fillStyle = "#1f2328";
        context.font = fontAt(width);
        drawn.lines.forEach((line, index) =>
          context.fillText(line, width * LEFT, baseline(drawn, index, width)),
        );
        return canvas.toDataURL("image/png");
      };
      const drawnBoxes = (
        drawn: Drawn,
        start: number,
        end: number,
        quoted: string,
      ) => {
        const text = drawnText(drawn);
        if (start >= end || text.slice(start, end) !== quoted)
          return { rects: [], absent: "textDiffers" };
        const width = 1000;
        const height = width * LETTER_ASPECT;
        const context = document.createElement("canvas").getContext("2d")!;
        context.font = fontAt(width);
        const measure = (part: string) => context.measureText(part).width;
        const rects: [number, number, number, number][] = [];
        let at = 0;
        drawn.lines.forEach((line, index) => {
          const from = Math.max(start, at) - at;
          const to = Math.min(end, at + line.length) - at;
          at += line.length + (line.endsWith(" ") ? 0 : 1);
          if (from >= to || !line.slice(from, to).trim()) return;
          const lead =
            line.slice(from, to).length -
            line.slice(from, to).trimStart().length;
          const tail =
            line.slice(from, to).length - line.slice(from, to).trimEnd().length;
          const y = baseline(drawn, index, width);
          rects.push([
            (width * LEFT + measure(line.slice(0, from + lead))) / width,
            (y - width * FONT * 0.8) / height,
            (width * LEFT + measure(line.slice(0, to - tail))) / width,
            (y + width * FONT * 0.25) / height,
          ]);
        });
        return rects.length ? { rects } : { rects: [], absent: "empty" };
      };
      const picture = () => {
        const canvas = document.createElement("canvas");
        canvas.width = 60;
        canvas.height = 80;
        const context = canvas.getContext("2d");
        if (context) {
          context.fillStyle = "#ffffff";
          context.fillRect(0, 0, 60, 80);
          context.fillStyle = "#555555";
          context.fillRect(8, 10, 44, 4);
        }
        return canvas.toDataURL("image/png");
      };

      const fakeRecord = (
        displayName: string,
        profileId: string,
        folderIds: string[],
      ): FakeRecord => ({
        id: makeUuid(state.nextRecordId++),
        profileId,
        folderIds,
        displayName,
        sourceLabel: "Manual import — unverified",
        mediaType: "application/pdf",
        plaintextSize: 1024,
        importedAtMs: Date.now(),
        available: true,
      });
      const wrote = (event: string, fields: Partial<HistoryEntry> = {}) => {
        state.history.push({
          seq: state.history.length + 1,
          atMs: Date.now(),
          app: "FAKE 0.1.0",
          event,
          name: null,
          oldName: null,
          from: null,
          fromTotal: null,
          to: null,
          toTotal: null,
          how: null,
          place: null,
          previousSession: null,
          ...fields,
        });
      };
      // The iPhone push switch, in memory for the page's life.
      let iphonePushEnabled = false;
      // The Android notices switch and why the last turn-on failed, in memory for the page's life.
      let androidNoticesEnabled = false;
      let androidNoticesFailure: "refused" | "unavailable" | null = null;
      const androidNoticesStatus = () => {
        const phone = setup.androidNotices;
        return {
          supported: phone != null,
          enabled: androidNoticesEnabled,
          state: androidNoticesEnabled
            ? phone?.blockedLater
              ? "systemOff"
              : "ok"
            : (androidNoticesFailure ?? "ok"),
          checkNow: Boolean(phone?.checkNow),
        };
      };
      const sharedProfile = () => {
        const snapshot = state.snapshot;
        if (!snapshot.sharedProfileId) {
          snapshot.sharedProfileId = setup.ids.shared;
          snapshot.profiles.push({
            id: setup.ids.shared,
            displayName: "FAKE shared files",
            createdAtMs: 2,
          });
        }
        return snapshot.sharedProfileId;
      };
      const refuseLocked = () => {
        if (state.status !== "unlocked")
          throw refuse("locked", "native.error.14");
      };
      // The picked video's import, as the page watches it (not saved: it lasts one call).
      let videoProgress = {
        stage: "idle",
        doneBytes: 0,
        totalBytes: 0,
      };
      let videoCancelled = false;
      let activeVideoPick: string | undefined;
      const refusePaused = () => {
        refuseLocked();
        if (state.snapshot.recovery !== null)
          throw refuse("recovery_mode", "native.error.40");
      };
      const profileOf = (id: string | null | undefined) => {
        const found = state.snapshot.profiles.find((p) => p.id === id);
        if (!found) throw refuse("not_found", "native.error.18");
        return found;
      };

      // Promises and command guards belong to this window, not sessionStorage.
      const pendingViews = new Set<(reason: unknown) => void>();
      // The clip the app is "playing" (`audio_play_clip`): it ends when a test says so
      // (__fakeVault.endClip) or on `audio_stop_clip`, so a test can see the playing phase.
      let endPlayingClip: (() => void) | null = null;
      // Scripted answers still pending, oldest first, for __fakeVault.settle.
      // One cancelled by cancelViews() is marked settled, so a later settle
      // skips it instead of resolving a dead promise silently.
      type Pending = {
        settled: boolean;
        resolve: (value: unknown) => void;
        reject: (reason: unknown) => void;
      };
      const pendingScripts: Record<string, Pending[]> = {};
      let cancelledViews = 0;
      let checkingDocuments = false;
      const cancelViews = () => {
        const stopped = [...pendingViews];
        pendingViews.clear();
        cancelledViews += stopped.length;
        for (const reject of stopped)
          reject(refuse("cancelled", "native.error.36"));
      };
      // Native request deserialization rejects malformed Uuid arguments before
      // executing a command, including a command with a scripted answer.
      const validateIds = (args: Args) => {
        const uuid =
          /^(?:[0-9a-f]{32}|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|\{[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\}|urn:uuid:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$/i;
        const check = (value: unknown) => {
          if (typeof value !== "string" || !uuid.test(value))
            throw new Error("invalid UUID in native request");
        };
        const request = (args.request ?? {}) as Record<string, unknown>;
        for (const field of [
          "recordId",
          "profileId",
          "folderId",
          "parentId",
          "pickId",
        ])
          if (request[field] != null) check(request[field]);
        for (const field of ["recordIds", "folderIds", "confirmed"])
          if (Array.isArray(request[field]))
            for (const id of request[field]) check(id);
        if (args.linkId != null) check(args.linkId);
        if ("recordId" in args && args.recordId != null) check(args.recordId);
      };

      const makePick = (
        kind: string,
        target: {
          recordId?: string;
          profileId?: string | null;
          folderIds?: string[];
        } = {},
      ) => {
        const id = makeUuid(state.nextPickId++);
        state.picks[id] = { kind, ...copy(target) };
        return id;
      };
      const pick = (id: string | undefined, kind: string, consume: boolean) => {
        const found = id ? state.picks[id] : undefined;
        if (id && consume) delete state.picks[id];
        if (!found || found.kind !== kind)
          throw refuse("not_found", "native.error.18");
        return found;
      };

      const answer = async (command: string, args: Args): Promise<unknown> => {
        const queued = state.script[command]?.shift();
        if (queued) {
          save();
          if (queued.pending)
            return new Promise((resolve, reject) => {
              const entry: Pending = {
                settled: false,
                resolve: (value) => {
                  entry.settled = true;
                  resolve(value);
                },
                reject: (reason) => {
                  entry.settled = true;
                  reject(reason);
                },
              };
              if (command === "vault_view_page") pendingViews.add(entry.reject);
              (pendingScripts[command] ??= []).push(entry);
            });
          if ("reject" in queued) throw queued.reject;
          // Scripted snapshots are already captured. Never stamp them when
          // their reply is delivered, including an intentionally old reply.
          if (
            [
              "vault_snapshot",
              "vault_create",
              "vault_unlock",
              "vault_recovery_key_confirm",
              "vault_recover",
            ].includes(command) &&
            !(
              command === "vault_recovery_key_confirm" &&
              queued.resolve === null
            )
          ) {
            const value =
              command === "vault_recover"
                ? (queued.resolve as { snapshot?: unknown } | undefined)
                    ?.snapshot
                : queued.resolve;
            const capture = (
              value as
                | { capture?: { epoch?: unknown; sequence?: unknown } }
                | undefined
            )?.capture;
            if (
              !capture ||
              typeof capture.epoch !== "string" ||
              !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(
                capture.epoch,
              ) ||
              typeof capture.sequence !== "number" ||
              !Number.isSafeInteger(capture.sequence) ||
              capture.sequence <= 0
            ) {
              throw new Error(
                "FAKE scripted snapshot requires capture-time metadata",
              );
            }
          }
          return queued.resolve;
        }
        const request: Request = args.request ?? {};
        const snapshot = state.snapshot;
        switch (command) {
          case "runtime_info":
            // `speedTest` is what a real app says (#579): true in a development or evaluation build,
            // false in a release build. Left out, the build flags of the browser decide.
            // `buildType` likewise (#728): left out unless the test sets it.
            return {
              platform: setup.platform,
              ...(typeof setup.speedTest === "boolean"
                ? { speedTest: setup.speedTest }
                : {}),
              ...(setup.buildType ? { buildType: setup.buildType } : {}),
            };
          // The Mac's sound outputs, and the microphone test's clip played on one (#636 follow-up).
          case "audio_outputs":
            return (setup.audioOutputs ?? []).map((name, index) => ({
              id: `FAKE-output-${index + 1}`,
              name,
            }));
          case "audio_play_clip":
            // Plays nothing: the call is in the log for the test to read. The clip "plays" until the
            // test ends it (__fakeVault.endClip) or the page stops it.
            return new Promise<void>((resolve) => {
              endPlayingClip = resolve;
            });
          case "audio_stop_clip":
            endPlayingClip?.();
            endPlayingClip = null;
            return;
          // Preferences on a computer asks whether an AI model is installed (#72).
          case "ai_model_status":
            return { state: "notInstalled" };
          case "ai_models":
          case "ai_model_catalog":
          case "ai_model_limits":
            return [];
          // No model in use to check (D218).
          case "ai_model_check":
            return "skipped";
          // No add or download running when the row opens (#275).
          case "ai_model_add_active":
            return null;
          // Nothing measured yet (the speed check, #305).
          case "ai_model_speed":
            return null;
          case "vault_status":
            return state.status;
          case "vault_minimize_lock_state":
            return null;
          case "vault_minimize_lock_ack":
            return;
          // The background mode (tray icon, start at login): the native side is faked, so what is
          // asserted is what the screen asks and shows.
          case "background_status":
            return {
              supported: setup.background != null,
              keepRunning: state.background.keepRunning,
              startAtLogin: state.background.startAtLogin,
              trayReady: state.background.keepRunning,
              pausedWhileLocked:
                setup.background != null && state.background.keepRunning,
            };
          case "background_set_keep_running":
            if (setup.background === "noIcon" && args.enabled)
              throw new Error("FAKE: the tray icon could not be made");
            state.background.keepRunning = Boolean(args.enabled);
            return answer("background_status", {});
          case "background_set_start_at_login":
            state.background.startAtLogin = Boolean(args.enabled);
            return answer("background_status", {});
          case "background_report_locale":
            return null;
          // A Mac's Time Machine choice (#696): faked natively, so what is asserted is what the
          // screen asks and shows.
          case "backup_time_machine_status":
            return {
              supported: setup.timeMachine != null,
              included: setup.timeMachine != null && state.timeMachineIncluded,
              leftOut:
                setup.timeMachine === "includeFails" &&
                state.timeMachineIncluded,
            };
          case "backup_set_time_machine":
            if (setup.timeMachine == null) throw new Error("FAKE: not a Mac");
            state.timeMachineIncluded = Boolean(args.enabled);
            if (setup.timeMachine === "excludeFails" && !args.enabled)
              throw refuse(
                "backup_exclusion_failed",
                "native.backupExclusionFailed",
              );
            return answer("backup_time_machine_status", {});
          case "tray_waiting_status":
            return {
              waiting: Boolean(setup.trayWaiting),
              unlockBy: setup.trayWaiting?.unlockBy ?? null,
            };
          case "vault_notification_status":
            return {
              supported: false,
              available: false,
              enabled: false,
              permission: "unavailable",
              automaticChecksEnabled: false,
              automaticChecksSupported: false,
              automaticChecksPaused: false,
              lastOutcome: null,
            };
          // The iPhone push setting: not an iPhone unless the setup says so.
          case "vault_iphone_push_status":
            return {
              supported: setup.iphonePush !== null,
              enabled: iphonePushEnabled,
              state: setup.iphonePush?.state ?? "ok",
            };
          case "vault_iphone_push_set":
            iphonePushEnabled = Boolean(args.enabled);
            return {
              supported: setup.iphonePush !== null,
              enabled: iphonePushEnabled,
              state: setup.iphonePush?.state ?? "ok",
            };
          // The Android notices setting: not an Android phone unless the setup says so. Turning it on
          // asks the phone (answered by `permission`); a refusal leaves it off and says why.
          case "android_notices_status":
            return androidNoticesStatus();
          case "android_notices_set": {
            const phone = setup.androidNotices;
            if (!phone) throw new Error("FAKE: not an Android phone");
            if (!args.enabled) {
              androidNoticesEnabled = false;
              androidNoticesFailure = null;
            } else if (phone.permission === "refuse") {
              androidNoticesEnabled = false;
              androidNoticesFailure = "refused";
            } else if (phone.scheduleFails) {
              androidNoticesEnabled = false;
              androidNoticesFailure = "unavailable";
            } else {
              androidNoticesEnabled = true;
              androidNoticesFailure = null;
            }
            return androidNoticesStatus();
          }
          case "android_notices_check_now":
            if (!setup.androidNotices?.checkNow || !androidNoticesEnabled)
              throw new Error(
                "FAKE: no check without a test build and the switch on",
              );
            return null;
          // The Record dialog's sound-route button (#641): as the platform answers off an iPhone,
          // so the dialog shows no button. Nothing here pretends to be an iPhone.
          case "iphone_route_picker_probe":
          case "iphone_route_picker_show":
            return "notAnIphone";
          // Files shared to myCarlos wait until the vault is unlocked (#61).
          case "received_list":
            return {
              files: copy(state.received),
              notice: { dropped: 0, refusedShares: 0 },
            };
          case "received_accept": {
            refuseLocked();
            const imported: string[] = [];
            const skippedDuplicates: string[] = [];
            const notPdf: string[] = [];
            for (const file of state.received.splice(0)) {
              if (!/\.pdf$/i.test(file.name)) {
                notPdf.push(file.name);
                continue;
              }
              const profileId = sharedProfile();
              // The fake knows a duplicate by its name; the native side by
              // the encrypted content's fingerprint. A test here proves what
              // the library does with skippedDuplicates, not native matching.
              if (
                snapshot.records.some(
                  (r) =>
                    r.profileId === profileId && r.displayName === file.name,
                )
              ) {
                skippedDuplicates.push(file.name);
                continue;
              }
              const record = fakeRecord(file.name, profileId, []);
              record.sourceLabel = file.sourceLabel;
              snapshot.records.push(record);
              imported.push(record.id);
              wrote("imported", { name: file.name, how: "shared" });
            }
            return { imported, skippedDuplicates, notPdf, unreadable: [] };
          }
          case "vault_shared_identity": {
            refuseLocked();
            // Sent with the id beside `request`, as the link commands are.
            const record = recordById(args.recordId ?? request.recordId);
            return copy(setup.identities[record.displayName] ?? null);
          }
          case "vault_history": {
            refuseLocked();
            const hiddenNames = new Set(
              state.snapshot.profiles
                .filter((p) => p.hidden)
                .map((p) => p.displayName),
            );
            // Entries about a hidden person are counted, not shown (#360).
            const all = copy(state.history);
            const entries = all.filter(
              (e) =>
                !(
                  (e.event === "profileHidden" ||
                    e.event === "profileRestored") &&
                  hiddenNames.has(e.name ?? "")
                ),
            );
            if (!setup.damagedHistory)
              return {
                entries,
                laterEntries: [],
                complete: true,
                checkedUntilMs: null,
                checkedFromMs: null,
                aboutHiddenPeople: all.length - entries.length,
              };
            // The start is damaged: only what the pinned end proves shows.
            const later = entries.slice(1);
            return {
              entries: [],
              laterEntries: later,
              complete: false,
              checkedUntilMs: null,
              checkedFromMs: later[0]?.atMs ?? null,
            };
          }
          // As a11y.ts: the snapshot is given whenever it is asked for.
          case "vault_snapshot":
            return captured();
          case "vault_passphrase_rules":
            return { longEnough: true, notAName: true, hardToGuess: true };
          case "vault_create":
            if (state.status !== "absent")
              throw refuse("already_exists", "native.error.12");
            // A new vault: its one person, and nothing in it yet; opened afterwards by the
            // username it was made with, when one was given (#489).
            state.status = "unlocked";
            state.passphrase = request.passphrase ?? "";
            if (request.vaultName !== undefined)
              state.ownName = request.vaultName.trim().toLowerCase();
            snapshot.profiles = [
              {
                id: setup.ids.profile,
                displayName: request.initialProfileName ?? "",
                createdAtMs: Date.now(),
              },
            ];
            snapshot.folders = [];
            snapshot.records = [];
            return captured();
          case "vault_unlock":
            if (state.status === "absent")
              throw refuse("missing", "native.error.13");
            if (request.passphrase !== state.passphrase)
              throw refuse("wrong_passphrase", "native.error.16");
            state.status = "unlocked";
            wrote("unlocked", { how: "passphrase" });
            return captured();
          // --- Several vaults (#357). The name is compared without case or outer spaces; a wrong
          // name and a wrong passphrase are one refusal, as natively. ---
          case "vault_unlock_named": {
            if (state.status === "absent")
              throw refuse("missing", "native.error.13");
            const typed = (request.name ?? "").trim().toLowerCase();
            const other = state.otherVaults.find(
              (vault) => vault.name === typed,
            );
            // The first vault's own username ("Main" unless it was made with another, #627, #489),
            // the same vault the empty name opens.
            const own = typed === "" || typed === state.ownName;
            const passphrase = own ? state.passphrase : other?.passphrase;
            if (passphrase === undefined || request.passphrase !== passphrase)
              throw refuse("wrong_passphrase", "native.error.16");
            state.openVault = own ? "" : typed;
            state.status = "unlocked";
            wrote("unlocked", { how: "passphrase" });
            return captured();
          }
          // The add works from the lock screen (a new person) or from an open vault, on a native
          // confirmation (the fake agrees: the real one is an OS dialog the page cannot click). An
          // open vault is locked first, then the new vault is made and opened; a locked one is not
          // touched. The fake keeps one snapshot for every vault.
          case "vault_add_vault": {
            if (state.status !== "unlocked" && state.status !== "locked")
              throw refuse("locked", "native.error.14");
            const wasOpen = state.status === "unlocked";
            // A degraded (read-only) vault is not left locked behind a new one.
            if (wasOpen && state.snapshot.recovery !== null)
              throw refuse("recovery_mode", "native.error.40");
            const typed = (request.name ?? "").trim().toLowerCase();
            if (
              typed === "" ||
              Array.from(typed).length > 64 ||
              !request.passphrase ||
              !request.initialProfileName
            )
              throw refuse("invalid", "native.error.19");
            // The lock comes first, and is recorded as the order the test reads (an open vault
            // only: a locked screen has nothing to lock).
            if (wasOpen) {
              cancelViews();
              state.status = "locked";
              state.picks = {};
              state.pendingKey = null;
              wrote("locked");
            }
            state.otherVaults.push({
              name: typed,
              passphrase: request.passphrase,
            });
            state.openVault = typed;
            state.status = "unlocked";
            wrote("created", { name: request.initialProfileName });
            return captured();
          }
          case "vault_recover":
            // By username (#489): only the screen's own vault has a key in the fake; any other
            // username is the one refusal, as natively.
            if (
              ((request.name ?? "").trim() !== "" &&
                (request.name ?? "").trim().toLowerCase() !== state.ownName) ||
              !state.recoveryKey ||
              symbolsOf(request.recoveryKey ?? "") !==
                symbolsOf(state.recoveryKey)
            )
              throw refuse("wrong_recovery_key", "native.error.44");
            state.passphrase = request.newPassphrase ?? "";
            state.status = "unlocked";
            return { passphraseReplaced: true, snapshot: captured() };
          case "vault_lock":
            cancelViews();
            // A key being set up does not outlive the session.
            state.status = "locked";
            state.picks = {};
            state.pendingKey = null;
            return;
          // --- Starting again (#71): the typed words are checked first, then
          // a native dialog asks once more. "Keep this vault" there answers
          // false: script it with { resolve: false }. ---
          case "vault_reset":
            if (request.confirmation !== setup.resetPhrase)
              throw refuse("invalid", "native.error.19");
            // A username is required, the screen's own vault included (#722): none is refused
            // before any dialog, as natively.
            if ((request.name ?? "").trim() === "")
              throw refuse("invalid", "native.error.19");
            if (state.status === "absent")
              throw refuse("missing", "native.error.13");
            // By the username of another vault (#489): that vault is set aside and its username
            // freed; the screen's vault stays. A username no vault has is refused after the
            // dialog (the fake agrees to it).
            if ((request.name ?? "").trim().toLowerCase() !== state.ownName) {
              const named = (request.name ?? "").trim().toLowerCase();
              const index = state.otherVaults.findIndex(
                (vault) => vault.name === named,
              );
              if (index < 0) throw refuse("not_found", "native.error.18");
              state.otherVaults.splice(index, 1);
              return true;
            }
            cancelViews();
            // The capture epoch and sequence carry on across the reset here;
            // the native side likely starts a new epoch with the new vault.
            // Align this once #193 (native capture ordering) lands.
            state.status = "absent";
            state.passphrase = "";
            state.recoveryKey = null;
            state.pendingKey = null;
            state.documentPasswords = {};
            state.picks = {};
            state.importQueue = [];
            state.videoQueue = null;
            state.received = [];
            state.history = [];
            snapshot.profiles = [];
            snapshot.folders = [];
            snapshot.records = [];
            snapshot.recovery = null;
            snapshot.recoveryKeySetAtMs = null;
            snapshot.recoveryKeyLabel = null;
            if (snapshot.portalLinks) snapshot.portalLinks = [];
            return true;
          case "vault_recovery_key_begin":
            if (request.passphrase !== state.passphrase)
              throw refuse("wrong_passphrase", "native.error.16");
            state.pendingKey = setup.newRecoveryKey;
            return state.pendingKey;
          case "vault_recovery_key_label":
            return state.pendingKey
              ? setup.newKeyLabel
              : snapshot.recoveryKeyLabel;
          case "vault_recovery_key_cancel":
            state.pendingKey = null;
            return;
          case "vault_recovery_kit_save":
            if (!state.pendingKey) throw refuse("invalid", "native.error.19");
            // The patient chose where, and the kit was written.
            return true;
          case "vault_recovery_key_confirm": {
            const groups = request.groups ?? [];
            const expected = state.pendingKey?.split("-") ?? [];
            const indexes = new Set(groups.map((group) => group.index));
            if (
              expected.length !== 7 ||
              groups.length !== 7 ||
              indexes.size !== 7 ||
              groups.some((group) => !(group.index >= 0 && group.index < 7))
            )
              throw refuse("invalid", "native.error.19");
            if (
              !groups.every(
                (group) => symbolsOf(group.value) === expected[group.index],
              )
            )
              throw refuse("recovery_key_typo", "native.error.41");
            // A key replacing another is confirmed natively: here, yes.
            state.recoveryKey = state.pendingKey;
            state.pendingKey = null;
            snapshot.recoveryKeySetAtMs = Date.now();
            snapshot.recoveryKeyLabel = setup.newKeyLabel;
            return captured();
          }
          case "vault_assign_folders":
          case "vault_assign_folders_batch":
            for (const record of snapshot.records)
              if (
                record.id === request.recordId ||
                request.recordIds?.includes(record.id)
              ) {
                if (
                  JSON.stringify(record.folderIds) ===
                  JSON.stringify(request.folderIds ?? [])
                )
                  continue;
                const folderName = (id: string) =>
                  snapshot.folders.find((f) => f.id === id)?.name ?? id;
                wrote("moved", {
                  name: record.displayName,
                  from: record.folderIds.map(folderName),
                  to: (request.folderIds ?? []).map(folderName),
                });
                record.folderIds = [...(request.folderIds ?? [])];
              }
            return;
          case "vault_create_folder": {
            const id = makeUuid(300 + snapshot.folders.length + 1);
            snapshot.folders.push({
              id,
              profileId: request.profileId ?? setup.ids.profile,
              parentId: request.parentId ?? null,
              name: request.name ?? "",
              createdAtMs: Date.UTC(2026, 9, 5, 12),
            });
            wrote("folderCreated", { name: request.name ?? "" });
            return id;
          }
          case "vault_update_folder":
            for (const folder of snapshot.folders)
              if (folder.id === request.folderId)
                folder.parentId = request.parentId ?? null;
            return;
          case "vault_is_locked_pdf":
            return Object.hasOwn(
              state.documentPasswords,
              request.recordId ?? "",
            );
          case "vault_unlock_pdf": {
            const record = recordById(request.recordId);
            const password = state.documentPasswords[record.id];
            if (password === undefined)
              throw refuse("pdf_not_locked", "native.error.24");
            if (request.password !== password)
              throw refuse("pdf_wrong_password", "native.error.26");
            // The copy opens without the password, beside the original,
            // which is kept, locked, under a new name.
            if (
              snapshot.records.some(
                (candidate) => candidate.id === setup.ids.unlocked,
              )
            )
              throw refuse("pdf_already_unlocked", "native.error.25");
            const unlocked: FakeRecord = {
              ...copy(record),
              id: setup.ids.unlocked,
              importedAtMs: Date.now(),
            };
            snapshot.records.push(unlocked);
            record.displayName = setup.lockedOriginal.replace(
              "{name}",
              record.displayName.replace(/\.pdf$/i, "").trimEnd(),
            );
            return { recordId: unlocked.id, originalName: record.displayName };
          }
          case "vault_view_page": {
            const record = recordById(request.recordId);
            const password = state.documentPasswords[record.id];
            if (password !== undefined) {
              if (request.password == null)
                throw refuse("pdf_locked", "native.error.23");
              if (request.password !== password)
                throw refuse("pdf_wrong_password", "native.error.26");
            }
            const drawn = setup.drawnPages?.[Number(request.page)];
            if (drawn) {
              const width = Math.min(4096, Number(request.width));
              return {
                pageCount: setup.pageCount,
                width,
                height: Math.round(width * LETTER_ASPECT),
                image: drawPage(drawn, width),
                text: drawnText(drawn),
                readableText: drawnText(drawn),
              };
            }
            const text = setup.pageText
              .replace("{page}", String(Number(request.page) + 1))
              .replace("{name}", record.displayName);
            const width = Number(request.width);
            return {
              pageCount: setup.pageCount,
              width,
              height: Math.round((width * 4) / 3),
              image: picture(),
              text,
              readableText: text,
            };
          }
          case "vault_view_cancel":
            cancelViews();
            return;
          case "vault_page_boxes": {
            // Where the helper would find a quote on the picture (#292):
            // here, where drawPage drew it. No drawn page, no box.
            recordById(request.recordId);
            if (setup.boxesAbsent)
              return { rects: [], absent: setup.boxesAbsent };
            const drawn = setup.drawnPages?.[Number(request.page)];
            if (!drawn) return { rects: [], absent: "noText" };
            return drawnBoxes(
              drawn,
              Number(request.start),
              Number(request.end),
              String(request.quoted ?? ""),
            );
          }
          case "vault_export_pick":
            refuseLocked();
            return makePick("export", { recordId: request.recordId });
          case "vault_export_picked": {
            const chosen = pick(request.pickId, "export", true);
            if (chosen.recordId !== request.recordId)
              throw refuse("invalid", "native.error.19");
            recordById(request.recordId);
            return;
          }
          case "vault_rename_record": {
            refusePaused();
            const record = recordById(request.recordId);
            if (record.displayName === request.name) return;
            wrote("renamed", {
              name: request.name ?? "",
              oldName: record.displayName,
            });
            record.displayName = request.name ?? "";
            return;
          }
          // --- Photos taken with the camera (#95): the vault keeps the JPEG;
          // the viewer gets it back as a data: URL ---
          case "vault_save_photo": {
            refuseLocked();
            refusePaused();
            const photo = args.photo;
            if (!photo) throw refuse("invalid", "native.error.19");
            const profileId = request.profileId ?? setup.ids.profile;
            const duplicate = snapshot.records.find(
              (r) => r.profileId === profileId && r.displayName === photo.name,
            );
            if (duplicate)
              return { imported: [], skippedDuplicates: [duplicate.id] };
            const record = fakeRecord(
              photo.name,
              profileId,
              request.folderIds ?? [],
            );
            record.mediaType = "application/octet-stream";
            record.plaintextSize = photo.jpeg.length;
            snapshot.records.push(record);
            state.photoUrls[record.id] = jpegUrlOf(photo.jpeg);
            wrote("imported", { name: photo.name, how: "camera" });
            return { imported: [record.id], skippedDuplicates: [] };
          }
          case "vault_is_photo": {
            refuseLocked();
            const record = recordById(request.recordId);
            return Boolean(state.photoUrls[record.id]);
          }
          // Video (#359). The e2e fake holds no recordings and no video
          // files: nothing is waiting to be finished, and no document starts
          // as an MP4 does. Answering these keeps the photo flow, which asks
          // both, from being reported as an unfaked bridge command.
          case "vault_video_space":
            refuseLocked();
            return { freeBytes: 50 * 1024 ** 3, level: "ok", canRecord: true };
          case "vault_video_pending":
            refuseLocked();
            return { recordings: [], unreadable: 0 };
          case "vault_is_video":
            refuseLocked();
            return Boolean(state.videoIds[recordById(request.recordId).id]);
          // Playing a stored video (#359): a token for it and its size. The fake holds no file,
          // so the address the page builds from the token plays nothing; a journey that plays
          // one stands in for the media element's clock (tests/video-controls.spec.ts).
          case "vault_video_open": {
            refuseLocked();
            const record = recordById(request.recordId);
            if (!state.videoIds[record.id])
              throw refuse("not_found", "native.error.18");
            return {
              token: `fake-video-${record.id}`,
              totalBytes: record.plaintextSize,
            };
          }
          case "vault_video_close":
            return;
          case "vault_view_photo": {
            refuseLocked();
            const record = recordById(request.recordId);
            const url = state.photoUrls[record.id];
            if (!url) throw refuse("not_found", "native.error.18");
            return url;
          }
          case "vault_hide_record": {
            const record = recordById(request.recordId);
            if (record.hidden) return;
            wrote("hidden", { name: record.displayName, how: "patient" });
            record.hidden = { atMs: Date.now(), reason: "patient" };
            return;
          }
          case "vault_unhide_record":
            recordById(request.recordId).hidden = null;
            return;
          // The New marker: opening a document, or "Mark all as seen".
          case "vault_mark_seen": {
            for (const id of request.recordIds as string[]) {
              const found = state.snapshot.records.find(
                (record) => record.id === id,
              );
              if (found) found.isNew = false;
            }
            return;
          }
          case "vault_mark_all_seen":
            for (const record of state.snapshot.records)
              if (!record.hidden) record.isNew = false;
            return;
          case "vault_hide_folder":
          case "vault_restore_folder": {
            refusePaused();
            const folder = snapshot.folders.find(
              (entry) => entry.id === request.folderId,
            );
            const { hiddenPeople, visibleFolders } = folderReach(snapshot);
            if (
              !folder ||
              hiddenPeople.has(folder.profileId) ||
              (folder.parentId !== null && !visibleFolders.has(folder.parentId))
            )
              throw refuse("not_found", "native.error.18");
            if (command === "vault_hide_folder") {
              if (!visibleFolders.has(folder.id))
                throw refuse("not_found", "native.error.18");
              folder.hiddenAtMs = Date.now();
              wrote("folderHidden", { name: folder.name, how: "patient" });
            } else if (folder.hiddenAtMs !== undefined) {
              delete folder.hiddenAtMs;
              wrote("folderRestored", { name: folder.name, how: "patient" });
            }
            return;
          }
          // Hiding a whole person (#360): the last visible person and Shared with me stay.
          case "vault_hide_profile": {
            refuseLocked();
            const person = profileOf(request.profileId);
            if (person.id === snapshot.sharedProfileId)
              throw refuse("invalid", "native.error.19");
            const visible = snapshot.profiles.filter(
              (p) => p.id !== snapshot.sharedProfileId && !p.hidden,
            );
            if (!person.hidden && visible.length <= 1)
              throw refuse("last_visible_profile", "native.error.50");
            person.hidden ??= { atMs: Date.now() };
            wrote("profileHidden", { name: person.displayName });
            return;
          }
          case "vault_restore_profile": {
            refuseLocked();
            const person = profileOf(request.profileId);
            if (!person.hidden) return [];
            person.hidden = null;
            wrote("profileRestored", { name: person.displayName });
            const arrived = state.arrivedWhileHidden[person.id] ?? [];
            delete state.arrivedWhileHidden[person.id];
            return arrived;
          }
          case "vault_portal_link": {
            const links = (snapshot.portalLinks ??= []);
            const made = {
              ...link(links.length + 1, request.portalBase ?? "", false),
              deviceName: request.deviceName ?? "",
              profileId: request.profileId ?? null,
            };
            links.push(made);
            return copy(made);
          }
          // #136: links this device and asks the clinic to approve it in one
          // native call. The code FAKE_APPROVAL_FAILS_CODE models a request
          // that fails after the link was made: native answers the new link,
          // not yet requested, with `approvalError` beside it (the same
          // string as the exported constant below, which page code cannot see).
          case "vault_portal_connect": {
            const links = (snapshot.portalLinks ??= []);
            const failed = request.code === "FAKE-CODE-APPROVAL-FAILS";
            const made = {
              ...link(links.length + 1, request.portalBase ?? "", false),
              deviceName: request.deviceName ?? "",
              profileId: request.profileId ?? null,
              approvalRequested: !failed,
              approvalStatus: failed ? null : "pending",
            };
            links.push(made);
            return {
              link: copy(made),
              approvalError: failed
                ? { code: "approval_contact_clinic", message: "FAKE outcome" }
                : null,
            };
          }
          case "vault_request_device_approval": {
            const found = snapshot.portalLinks?.find(
              (candidate) => candidate.id === args.linkId,
            );
            if (!found) throw refuse("not_found", "native.error.18");
            found.approvalRequested = true;
            found.approvalStatus = "pending";
            return;
          }
          // A new approval request after an expired or cancelled one: the
          // old one goes into the link's history natively, and a fresh one
          // is pending. Offered only while the link says it can restart.
          // Not modelled yet (a later round): the history entry native
          // writes for the restart, and approvalRequestLimitReached.
          case "vault_restart_device_approval": {
            const found = snapshot.portalLinks?.find(
              (candidate) => candidate.id === args.linkId,
            );
            if (!found) throw refuse("not_found", "native.error.18");
            // A refused request is answered as native does, by its own code
            // (the app words it as the clinic's decision); reachable here
            // only with a canRestart override.
            if (found.approvalStatus === "refused")
              throw refuse("approval_refused", "portal.approvalRefused");
            if (!found.approvalCanRestart)
              throw refuse("invalid", "native.error.19");
            found.approvalRequested = true;
            found.approvalStatus = "pending";
            found.approvalReason = null;
            found.approvalCanRestart = false;
            return;
          }
          // #137: the clinic view's read-only status check of one device. It
          // finds what the fake knows: an open request is still waiting for
          // the clinic, with the ten minutes a request lasts; it never sends
          // or starts a request.
          case "vault_refresh_device_approval": {
            const found = snapshot.portalLinks?.find(
              (candidate) => candidate.id === args.linkId,
            );
            if (!found) throw refuse("not_found", "native.error.18");
            // #194: what this check finds, when the spec says (`approval.checks`). Native saves
            // an approval or a removal on the link before it answers, so the fake does too.
            const outcomes = setup.approval?.checks ?? [];
            const outcome =
              outcomes[Math.min(state.approvalChecks, outcomes.length - 1)];
            state.approvalChecks += 1;
            if (outcome === "accepted") {
              found.approvalStatus = "accepted";
              found.clinicApproved = true;
            }
            if (outcome === "removed") found.clinicRemoved = true;
            return {
              capture: captured().capture,
              link: copy(found),
              expiresInMs:
                outcome === undefined || outcome === "pending"
                  ? 10 * 60_000
                  : null,
              issue:
                outcome === "removed"
                  ? { code: "portal_device_removed", message: "FAKE outcome" }
                  : null,
              recovery: false,
            };
          }
          // #160: removes a link that delivered nothing. As natively, a link whose clinic has
          // documents saved here, or that has document notices on, is refused with "invalid"
          // and nothing changes; a removal writes its history entry; a link that is not there is
          // not an error (native `remove_portal_link` answers Ok and writes nothing).
          case "vault_portal_remove_link": {
            const links = snapshot.portalLinks ?? [];
            const at = links.findIndex(
              (candidate) => candidate.id === args.linkId,
            );
            if (at < 0) return;
            // Not reachable from the screen while the card hides its Remove button for these two
            // states (remove-clinic-link.spec.ts checks the hiding); kept so that the fake
            // answers as native does if a spec calls the command another way.
            if (links[at].hasDocuments || links[at].noticesEnrolled)
              throw refuse("invalid", "native.error.19");
            links.splice(at, 1);
            wrote("portalLinkRemoved");
            return;
          }
          case "vault_forget_refused_deliveries": {
            const found = snapshot.portalLinks?.find(
              (candidate) => candidate.id === args.linkId,
            );
            if (!found) throw refuse("not_found", "native.error.18");
            found.refusedDeliveries = 0;
            return;
          }
          // Sending to a clinic (#282): no clinic offers it, nothing was sent.
          case "vault_send_clinics":
            return [];
          case "vault_sent_messages":
            return { messages: [], pruned: 0 };
          case "vault_check_documents":
            state.checks += 1;
            if (state.checks > 1)
              return { added: 0, refused: 0, receiptsPending: 0, issues: [] };
            // The first check brings one verified document into Shared with
            // me, made with its first file.
            if (!snapshot.sharedProfileId) {
              snapshot.sharedProfileId = setup.ids.shared;
              snapshot.profiles.push({
                id: setup.ids.shared,
                displayName: "FAKE shared files",
                createdAtMs: 2,
              });
            }
            snapshot.records.push({
              id: setup.ids.clinicLetter,
              profileId: setup.ids.shared,
              folderIds: [],
              displayName: setup.clinicDocument,
              sourceLabel: "FAKE clinic portal",
              mediaType: "application/pdf",
              plaintextSize: 4096,
              importedAtMs: Date.now(),
              available: true,
              verifiedClinicName: setup.clinic,
              ...(setup.clinicPatient
                ? { clinicPatient: { ...setup.clinicPatient } }
                : {}),
              // With both set, it also holds the reading aid, so its details have every action.
              ...(setup.readingAid && setup.clinicPatient
                ? {
                    readingAid: snapshot.records.find(
                      (record) => record.id === setup.ids.letter,
                    )?.readingAid,
                  }
                : {}),
              ...(setup.clinicServiceDate !== null
                ? { clinicServiceDate: setup.clinicServiceDate }
                : {}),
            });
            return { added: 1, refused: 0, receiptsPending: 0, issues: [] };
          // Nothing in the fake documents names a person.
          // --- Security: encrypted backup ---
          // The size the backup would have, with and without videos (#359):
          // the fake holds no video.
          case "vault_backup_reminder_snooze":
            refuseLocked();
            return null;
          case "vault_backup_size": {
            refuseLocked();
            const bytes = snapshot.records.reduce(
              (sum, record) => sum + record.plaintextSize,
              4096,
            );
            const videos = setup.backupVideos ?? 0;
            return {
              totalBytes: bytes + videos * 8_000_000,
              withoutVideosBytes: bytes,
              videoBytes: videos * 8_000_000,
              videoCount: videos,
            };
          }
          case "vault_left_out_records":
            refuseLocked();
            return [];
          case "vault_backup_pick":
            refusePaused();
            return makePick("backup");
          case "vault_backup_picked":
            pick(request.pickId, "backup", true);
            refusePaused();
            state.backupsSaved += 1;
            {
              // Natively the reminder keeps the patient's day (the page sends it); a whole backup
              // satisfies it and ends a snooze, one that left videos out is kept apart.
              const [y, m, d] = String(request.localDate)
                .split("-")
                .map(Number);
              const day = Date.UTC(y, m - 1, d) / 86_400_000;
              const kept = (state.snapshot.backupReminder ??= {});
              if (request.leaveVideosOut) kept.partialDay = day;
              else {
                kept.savedDay = day;
                delete kept.partialDay;
                delete kept.snoozedUntilDay;
              }
            }
            wrote("backupSaved", {
              place: "FAKE Backups/myCarlos backup.mycarlosbackup",
            });
            return {
              name: `myCarlos backup FAKE ${setup.keyLabel}.mycarlosbackup`,
              bytes: 4096 * state.backupsSaved,
            };
          // --- Handing a person's records over, and adding one from a file (#360) ---
          case "vault_profile_export_prepare": {
            refusePaused();
            profileOf(request.profileId);
            const hiddenFolders = snapshot.folders.filter(
              (folder) =>
                folder.profileId === request.profileId &&
                folder.hiddenAtMs !== undefined,
            ).length;
            return {
              exportId: makePick("handoverExport"),
              generatedKey:
                request.passphrase === undefined
                  ? "2345-6789-ABCD-EFGH-JKMN-PQRS-TVWX"
                  : null,
              summary: { ...HANDOVER_SUMMARY, hiddenFolders },
            };
          }
          case "vault_profile_export_pick":
            refusePaused();
            pick(request.exportId, "handoverExport", false);
            return makePick("handoverExportPick");
          case "vault_profile_export_picked":
            pick(request.pickId, "handoverExportPick", true);
            refusePaused();
            return {
              name: "mycarlos-handover-FAKE.mycarlosprofile",
              bytes: 123456,
              summary: HANDOVER_SUMMARY,
            };
          case "vault_profile_import_pick":
            refusePaused();
            return makePick("handoverImport");
          case "vault_profile_import_key_kind":
            pick(request.pickId, "handoverImport", false);
            return "key";
          case "vault_profile_import_inspect": {
            pick(request.pickId, "handoverImport", false);
            if (request.key === "BAD")
              throw refuse("package_key_typo", "native.error.19");
            return {
              exportedAtMs: Date.UTC(2026, 10, 14),
              displayName: "FAKE Child",
              fullName: "FAKE Child Example",
              birthDate: "2015-04-09",
              documents: 3,
              hidden: 1,
              folders: 2,
              aiAnswers: 1,
              withClinicEvidence: 1,
              historyEntries: 5,
              plaintextBytes: 123456,
              alreadyHere: null,
            };
          }
          case "vault_profile_import": {
            refusePaused();
            pick(request.pickId, "handoverImport", true);
            const id = makeUuid(200 + snapshot.profiles.length + 1);
            snapshot.profiles.push({
              id,
              displayName: request.displayName ?? "FAKE Child",
              createdAtMs: Date.now(),
            });
            return {
              status: "imported",
              profileId: id,
              documents: 3,
              folders: 2,
              hidden: 1,
              aiAnswers: 1,
              aiAnswersDropped: 0,
              evidenceKept: 1,
              evidenceDropped: 0,
              historyEntries: 5,
              receiptCode: "AB12-CD34",
              alreadyHere: null,
            };
          }
          // --- The unlock screen: restore from a backup ---
          case "vault_restore_pick":
            if (!setup.backup) throw refuse("not_found", "native.error.18");
            return makePick("restore");
          case "vault_restore_inspect":
          case "vault_restore": {
            pick(request.pickId, "restore", false);
            if (state.status === "unlocked")
              throw refuse("invalid", "native.error.19");
            const backup = setup.backup;
            if (!backup) throw refuse("not_found", "native.error.18");
            // A vault username (#489), as natively: on a device with no vault the backup becomes
            // its first vault under that username; otherwise it is the screen's own vault's
            // username, and any other is answered as a wrong secret once the backup is opened.
            // (The fake's other vaults have no backups.)
            const named = (request.name ?? "").trim().toLowerCase();
            if (state.status === "absent" && Array.from(named).length > 64)
              throw refuse("invalid", "native.error.19");
            const unknownName =
              named !== "" &&
              state.status !== "absent" &&
              named !== state.ownName;
            if (request.recoveryKey !== undefined) {
              if (
                !state.recoveryKey ||
                symbolsOf(request.recoveryKey) !== symbolsOf(state.recoveryKey)
              )
                throw refuse("wrong_recovery_key", "native.error.07");
            } else if (
              request.passphrase !== (backup.passphrase ?? state.passphrase)
            )
              throw refuse("wrong_passphrase", "native.error.08");
            if (unknownName)
              throw request.recoveryKey !== undefined
                ? refuse("wrong_recovery_key", "native.error.07")
                : refuse("wrong_passphrase", "native.error.08");
            if (command === "vault_restore_inspect")
              return {
                replaces: backup.replaces,
                differsFromThisDevice: backup.differs ?? false,
                documentCount: backup.documents.length,
              };
            // The restore itself: the backup's vault takes this one's place,
            // locked, opening with the backup's passphrase.
            if (request.replace !== (backup.replaces !== "nothing"))
              throw refuse("changed", "native.error.42");
            pick(request.pickId, "restore", true);
            state.picks = {};
            // The device's first vault is opened by the username typed with it.
            if (state.status === "absent" && named !== "")
              state.ownName = named;
            state.status = "locked";
            state.passphrase = backup.passphrase ?? state.passphrase;
            snapshot.records = backup.documents.map((name) =>
              fakeRecord(name, setup.ids.profile, []),
            );
            snapshot.recovery = null;
            return true;
          }
          // --- Security: change the passphrase ---
          case "vault_change_passphrase":
            refusePaused();
            if (request.currentPassphrase !== state.passphrase)
              throw refuse("wrong_passphrase", "native.error.16");
            state.passphrase = request.newPassphrase ?? "";
            return;
          // --- People ---
          case "vault_create_profile": {
            refusePaused();
            const id = makeUuid(200 + snapshot.profiles.length + 1);
            snapshot.profiles.push({
              id,
              displayName: request.displayName ?? "",
              createdAtMs: Date.now(),
              ...(request.details?.fullName
                ? { fullName: request.details.fullName }
                : {}),
              ...(request.details?.birthDate
                ? { birthDate: request.details.birthDate }
                : {}),
            });
            return id;
          }
          case "vault_rename_profile":
            refusePaused();
            profileOf(request.profileId).displayName =
              request.displayName ?? "";
            return;
          case "vault_update_profile_details": {
            refusePaused();
            const person = profileOf(request.profileId);
            delete person.fullName;
            delete person.birthDate;
            if (request.details?.fullName)
              person.fullName = request.details.fullName;
            if (request.details?.birthDate)
              person.birthDate = request.details.birthDate;
            if (request.details?.previousFullNames !== undefined)
              person.previousFullNames = [...request.details.previousFullNames];
            return;
          }
          case "vault_move_to_person": {
            refusePaused();
            const to = profileOf(request.profileId);
            const moved: string[] = [];
            const alreadyThere: string[] = [];
            for (const id of request.recordIds ?? []) {
              const record = snapshot.records.find((r) => r.id === id);
              if (!record) continue;
              const duplicate = snapshot.records.some(
                (r) =>
                  r.id !== id &&
                  r.profileId === to.id &&
                  r.displayName === record.displayName,
              );
              if (duplicate) {
                alreadyThere.push(record.displayName);
                continue;
              }
              record.profileId = to.id;
              record.folderIds = request.folderIds ?? [];
              moved.push(id);
            }
            return { moved, alreadyThere };
          }
          // --- Adding documents (the native picker "chooses" what the test
          // queued with __fakeVault.pickFiles) ---
          case "vault_import_pick":
            refusePaused();
            return state.importQueue.length
              ? makePick("import", {
                  profileId: request.profileId,
                  folderIds: request.folderIds ?? [],
                })
              : null;
          // The Add menu's import: one picker for documents, pictures and videos. What the test queued decides
          // the answer, as the native routing does by file name: a video alone is a video, a video
          // with other files is refused, anything else is documents.
          case "vault_import_any_pick": {
            refusePaused();
            const options = {
              profileId: request.profileId,
              folderIds: request.folderIds ?? [],
            };
            if (state.videoQueue && state.importQueue.length)
              return { kind: "videoAlone" };
            if (state.videoQueue)
              return { kind: "video", pickId: makePick("import", options) };
            return state.importQueue.length
              ? { kind: "documents", pickId: makePick("import", options) }
              : null;
          }
          case "vault_import_picked": {
            const chosen = pick(request.pickId, "import", true);
            if (
              chosen.profileId !== request.profileId ||
              JSON.stringify(chosen.folderIds) !==
                JSON.stringify(request.folderIds ?? [])
            )
              throw refuse("invalid", "native.error.19");
            refusePaused();
            const imported: string[] = [];
            const skippedDuplicates: string[] = [];
            for (const name of state.importQueue.splice(0)) {
              const duplicate = snapshot.records.find(
                (r) =>
                  r.profileId === request.profileId && r.displayName === name,
              );
              if (duplicate) {
                skippedDuplicates.push(duplicate.id);
                continue;
              }
              const record = fakeRecord(
                name,
                request.profileId ?? setup.ids.profile,
                request.folderIds ?? [],
              );
              snapshot.records.push(record);
              imported.push(record.id);
              wrote("imported", { name, how: "picked" });
            }
            return { imported, skippedDuplicates };
          }
          // --- a picked video (queued with __fakeVault.pickVideo) ---
          case "vault_import_video_pick":
            refusePaused();
            return state.videoQueue
              ? makePick("import", {
                  profileId: request.profileId,
                  folderIds: request.folderIds ?? [],
                })
              : null;
          case "vault_import_video_picked": {
            const chosen = pick(request.pickId, "import", true);
            if (
              chosen.profileId !== request.profileId ||
              JSON.stringify(chosen.folderIds) !==
                JSON.stringify(request.folderIds ?? [])
            )
              throw refuse("invalid", "native.error.19");
            refusePaused();
            const video = state.videoQueue;
            state.videoQueue = null;
            if (chosen.videoCancelled) return { result: "cancelled" };
            if (!video) return { result: "refused", reason: "notVideo" };
            activeVideoPick = request.pickId;
            videoProgress = { stage: "checking", doneBytes: 0, totalBytes: 0 };
            videoCancelled = false;
            try {
              if (video.slow) {
                // About seven seconds, in steps, so the bar and Cancel can be seen.
                for (let step = 0; step <= 10; step++) {
                  // A lock stops the copy natively: it ends as a refusal of the locked vault.
                  if (state.status === "locked") refuseLocked();
                  if (videoCancelled) return { result: "cancelled" };
                  videoProgress =
                    step < 3
                      ? { stage: "checking", doneBytes: step, totalBytes: 0 }
                      : {
                          stage: "storing",
                          doneBytes: (step - 3) * 100,
                          totalBytes: 700,
                        };
                  await new Promise((resolve) => setTimeout(resolve, 600));
                }
              }
              if (video.refusal)
                return { result: "refused", reason: video.refusal };
              const duplicate = snapshot.records.find(
                (r) =>
                  r.profileId === request.profileId &&
                  r.displayName === video.name,
              );
              if (duplicate) return { result: "duplicate" };
              const record = fakeRecord(
                video.name,
                request.profileId ?? setup.ids.profile,
                request.folderIds ?? [],
              );
              snapshot.records.push(record);
              wrote("imported", { name: video.name, how: "pickedVideo" });
              return { result: "imported", recordId: record.id };
            } finally {
              activeVideoPick = undefined;
              videoProgress = { stage: "idle", doneBytes: 0, totalBytes: 0 };
            }
          }
          case "vault_video_import_progress":
            return videoProgress;
          case "vault_video_import_cancel":
            if (args.pickId === undefined || args.pickId === activeVideoPick)
              videoCancelled = true;
            else if (state.picks[args.pickId]?.kind === "import")
              state.picks[args.pickId].videoCancelled = true;
            return null;
          // --- Recovery mode: hide the documents whose files are missing ---
          case "vault_hide_unavailable_records": {
            refuseLocked();
            const { hiddenPeople: hiddenIds, obscuredByFolder } =
              folderReach(snapshot);
            const lost = snapshot.records.filter(
              (r) => !r.available && r.hidden?.reason !== "damaged",
            );
            // What the patient was shown is the people who are shown; the damaged
            // documents of hidden people are counted, not listed (#360).
            const missing = lost
              .filter(
                (r) => !hiddenIds.has(r.profileId) && !obscuredByFolder(r),
              )
              .map((r) => r.id);
            const lostOfHidden = lost.filter((r) => hiddenIds.has(r.profileId));
            const lostInHiddenFolders = lost.filter(
              (r) => !hiddenIds.has(r.profileId) && obscuredByFolder(r),
            );
            const confirmed = [...(request.confirmed ?? [])].sort();
            if (
              JSON.stringify(confirmed) !==
                JSON.stringify([...missing].sort()) ||
              (request.hiddenPeopleDocuments ?? 0) !== lostOfHidden.length ||
              (request.hiddenFolderDocuments ?? 0) !==
                lostInHiddenFolders.length
            )
              throw refuse("list_changed", "native.error.38");
            for (const record of lost)
              record.hidden = { atMs: Date.now(), reason: "damaged" };
            snapshot.recovery = null;
            return lost.map((record) => record.id);
          }
          // --- The speed test, for testers (#39): the device's timings ---
          case "kdf_benchmark":
            refuseLocked();
            return copy(setup.speedReport);
          case "vault_touch":
          case "vault_set_auto_lock":
          case "plugin:window|set_theme":
          case "plugin:webview|set_webview_zoom":
            return;
        }
        // Kept as well as thrown: a screen showing an error could still pass.
        state.unexpected.push(command);
        throw new Error(`Unexpected IPC command: ${command}`);
      };

      Reflect.set(window, "__unexpectedIpc", state.unexpected);
      Reflect.set(window, "__fakeVault", {
        calls: () => copy(state.calls),
        endClip: () => {
          endPlayingClip?.();
          endPlayingClip = null;
        },
        viewDraws: () => ({
          pending: pendingViews.size,
          cancelled: cancelledViews,
        }),
        snapshot: () => copy(state.snapshot),
        script: (command: string, outcome: Outcome) => {
          (state.script[command] ??= []).push(outcome);
          save();
        },
        missingFiles: (names: string[]) => {
          for (const record of state.snapshot.records)
            record.available = !names.includes(record.displayName);
          state.snapshot.recovery = names.length ? "lostObjects" : null;
          save();
        },
        pickFiles: (names: string[]) => {
          state.importQueue = names;
          save();
        },
        // Several vaults (#357): another vault the device lists, and what a search finds.
        otherVault: (name: string, passphrase: string) => {
          state.otherVaults.push({
            name: name.trim().toLowerCase(),
            passphrase,
          });
          save();
        },
        pickVideo: (
          name: string,
          how: { refusal?: string; slow?: boolean } = {},
        ) => {
          state.videoQueue = {
            name,
            refusal: how.refusal ?? null,
            slow: how.slow ?? false,
          };
          save();
        },
        // A clinic document that arrived for a person while they were hidden: it is in
        // Shared with me, and a restore offers it back (#360).
        // A link of this vault to the clinic now holds the signing key: the documents that stood
        // on a file's say-so are verified (#360).
        verifyCarried: (clinic: string) => {
          for (const record of state.snapshot.records)
            if (record.fileSaysCheckedAtMs !== undefined) {
              delete record.fileSaysCheckedAtMs;
              record.verifiedClinicName = clinic;
            }
          save();
        },
        arriveWhileHidden: (profileId: string, name: string) => {
          const shared = sharedProfile();
          const id = makeUuid(900 + state.snapshot.records.length);
          state.snapshot.records.push({
            id,
            profileId: shared,
            folderIds: [],
            displayName: name,
            sourceLabel: "FAKE clinic",
            mediaType: "application/pdf",
            plaintextSize: 100,
            importedAtMs: Date.now(),
            available: true,
            hidden: null,
          });
          (state.arrivedWhileHidden[profileId] ??= []).push({
            recordId: id,
            displayName: name,
          });
          save();
        },
        settle: (command: string, outcome: Outcome) => {
          let waiting = pendingScripts[command]?.shift();
          while (waiting?.settled) waiting = pendingScripts[command]?.shift();
          if (!waiting) throw new Error(`Nothing pending for ${command}`);
          if ("reject" in outcome) waiting.reject(outcome.reject);
          else waiting.resolve(outcome.resolve);
        },
        share: (names: string[]) => {
          for (const name of names)
            state.received.push({
              id: makeUuid(state.nextReceivedId++),
              name,
              sourceLabel: "Shared to myCarlos",
            });
          save();
        },
      });
      Reflect.set(window, "__TAURI_INTERNALS__", {
        metadata: {
          currentWindow: { label: "main" },
          currentWebview: { label: "main", windowLabel: "main" },
        },
        // The address the webview shows for a custom scheme (a video's, #359): built as Windows
        // builds it; nothing is served there in this fake.
        convertFileSrc: (path: string, protocol: string) =>
          `http://${protocol}.localhost/${path}`,
        invoke: async (
          command: string,
          body?: Args | Uint8Array,
          options?: { headers?: Record<string, string> },
        ) => {
          let args: Args = {};
          if (body instanceof Uint8Array) {
            // vault_save_photo's one body: the target's length (4 bytes,
            // big-endian), the target as JSON, then the JPEG. Recorded as
            // what a test checks, not as the bytes.
            const length = new DataView(body.buffer, body.byteOffset).getUint32(
              0,
            );
            const target = JSON.parse(
              new TextDecoder().decode(body.slice(4, 4 + length)),
            ) as { profileId: string; folderIds: string[]; name: string };
            const jpeg = body.slice(4 + length);
            args = {
              request: {
                profileId: target.profileId,
                folderIds: target.folderIds,
              },
              photo: { name: target.name, jpeg },
            };
            state.calls.push({
              command,
              args: {
                photo: {
                  start: Array.from(jpeg.slice(0, 3)),
                  target,
                  headers: options?.headers ?? null,
                },
              },
            });
          } else {
            args = body ?? {};
            state.calls.push({ command, args: copy(args) });
          }
          save();
          let ownsCheck = false;
          try {
            validateIds(args);
            if (command === "vault_check_documents") {
              if (checkingDocuments) throw refuse("invalid", "native.error.19");
              checkingDocuments = true;
              ownsCheck = true;
            }
            return await answer(command, args);
          } finally {
            if (ownsCheck) checkingDocuments = false;
            save();
          }
        },
      });
    },
    {
      ids: FAKE_IDS,
      uuidPrefix: UUID_PREFIX,
      start: setup.start,
      passphrase: FAKE_PASSPHRASE,
      recoveryKey:
        setup.recoveryKey === undefined ? FAKE_VAULT_KEY : setup.recoveryKey,
      newRecoveryKey: setup.newRecoveryKey ?? fakeRecoveryKey("a new key"),
      keyLabel: FAKE_KEY_LABEL,
      newKeyLabel: FAKE_NEW_KEY_LABEL,
      lockedPdf: setup.lockedPdf ?? false,
      readingAid: setup.readingAid ?? false,
      background: setup.background ?? null,
      timeMachine: setup.timeMachine ?? null,
      trayWaiting: setup.trayWaiting ?? null,
      backupVideos: setup.backupVideos ?? 0,
      documentPassword: FAKE_DOCUMENT_PASSWORD,
      lockedOriginal: lockedOriginalName("{name}.pdf"),
      pageText: PAGE_TEXT,
      pageCount: FAKE_PAGE_COUNT,
      portal: setup.portal ?? null,
      clinicServiceDate: setup.clinicServiceDate ?? null,
      refusedDeliveries: setup.refusedDeliveries ?? 0,
      linkKeeps: setup.linkKeeps ?? null,
      approval: setup.approval ?? null,
      backup: setup.backup ?? null,
      iphonePush: setup.iphonePush ?? null,
      androidNotices: setup.androidNotices ?? null,
      missingFiles: setup.missingFiles ?? [],
      people: setup.people ?? [],
      hiddenPeople: setup.hiddenPeople ?? [],
      hiddenFolders: setup.hiddenFolders ?? [],
      fileSays: setup.fileSays ?? [],
      manyDocuments: setup.manyDocuments ?? 0,
      extraFolders: setup.extraFolders ?? [],
      received: setup.received ?? [],
      identities: setup.identities ?? {},
      damagedHistory: setup.damagedHistory ?? false,
      photos: setup.photos ?? [],
      newClinicDocuments: setup.newClinicDocuments ?? 0,
      newFromTwoClinics: setup.newFromTwoClinics ?? false,
      seenClinicDocuments: setup.seenClinicDocuments ?? 0,
      clinicPortalHost: setup.clinicPortalHost ?? null,
      videos: setup.videos ?? [],
      platform: setup.platform ?? "windows",
      speedTest: setup.speedTest ?? null,
      buildType: setup.buildType ?? null,
      audioOutputs: setup.audioOutputs ?? [],
      drawnPages: setup.drawnPages ?? null,
      boxesAbsent: setup.boxesAbsent ?? null,
      clinic: FAKE_CLINIC,
      clinicDocument: FAKE_CLINIC_DOCUMENT,
      clinicPatient: setup.clinicPatient ?? null,
      resetPhrase: translate("en", "native.reset.phrase"),
      speedReport: FAKE_SPEED_REPORT,
      messages: Object.fromEntries(
        NATIVE_MESSAGES.map((key) => [key, translate("en", key)]),
      ) as Record<string, string>,
    },
  );
}

/** What a command was sent, as the native side received it. */
export type FakeArgs = {
  request?: Record<string, unknown>;
  [key: string]: unknown;
};

/** Every command the page sent the fake, in order, with its arguments. */
async function allCalls(page: Page) {
  return page.evaluate(() =>
    (
      Reflect.get(window, "__fakeVault") as {
        calls: () => { command: string; args: FakeArgs }[];
      }
    ).calls(),
  );
}

/** Ends the clip the fake app is "playing" for `audio_play_clip`, as the end of the sound does. */
export async function fakeEndClip(page: Page) {
  await page.evaluate(() =>
    (Reflect.get(window, "__fakeVault") as { endClip: () => void }).endClip(),
  );
}

/** The arguments of each call of `command`, in order. */
export async function fakeCalls(
  page: Page,
  command: string,
): Promise<FakeArgs[]> {
  return (await allCalls(page))
    .filter((call) => call.command === command)
    .map((call) => call.args);
}

/** Several vaults (#357): another vault the device lists, by the name its owner gave it. */
export async function fakeOtherVault(
  page: Page,
  name: string,
  passphrase: string,
) {
  await page.evaluate(
    ({ name, passphrase }) =>
      (
        Reflect.get(window, "__fakeVault") as {
          otherVault: (name: string, passphrase: string) => void;
        }
      ).otherVault(name, passphrase),
    { name, passphrase },
  );
}

/** The FAKE files the next import picker (the library's "New") chooses. */
export async function fakePickFiles(page: Page, names: string[]) {
  await page.evaluate(
    (names) =>
      (
        Reflect.get(window, "__fakeVault") as {
          pickFiles: (names: string[]) => void;
        }
      ).pickFiles(names),
    names,
  );
}

/** The FAKE video the next pick chooses: the import's one picker (a video alone is added as a
 * video), or the video-only picker where the bridge still uses it. */
export async function fakePickVideo(
  page: Page,
  name: string,
  how: { refusal?: string; slow?: boolean } = {},
) {
  await page.evaluate(
    ([name, how]) =>
      (
        Reflect.get(window, "__fakeVault") as {
          pickVideo: (
            name: string,
            how: { refusal?: string; slow?: boolean },
          ) => void;
        }
      ).pickVideo(name, how),
    [name, how] as const,
  );
}

/** The commands sent, in order. */
export async function fakeCommands(page: Page): Promise<string[]> {
  return (await allCalls(page)).map((call) => call.command);
}

/** The vault as the fake native side holds it now. */
export async function fakeSnapshot(page: Page) {
  return page.evaluate(() =>
    (
      Reflect.get(window, "__fakeVault") as {
        snapshot: () => {
          recoveryKeySetAtMs: number | null;
          recoveryKeyLabel: string | null;
          sharedProfileId?: string;
          profiles: {
            id: string;
            displayName: string;
            fullName?: string;
            birthDate?: string;
          }[];
          records: {
            id: string;
            displayName: string;
            profileId: string;
            folderIds: string[];
            hidden?: { atMs: number; reason: "patient" | "damaged" } | null;
          }[];
        };
      }
    ).snapshot(),
  );
}

/** Gives the next call of `command` this answer, before the fake's own. */
export async function scriptFake(
  page: Page,
  command: string,
  outcome: FakeOutcome,
) {
  await page.evaluate(
    ({ command, outcome }) =>
      (
        Reflect.get(window, "__fakeVault") as {
          script: (command: string, outcome: FakeOutcome) => void;
        }
      ).script(command, outcome),
    { command, outcome },
  );
}

/** Settles the oldest pending scripted answer of `command`, as the native
 * side finishing it would: a picker closing, for one. */
export async function fakeSettle(
  page: Page,
  command: string,
  outcome: Exclude<FakeOutcome, { pending: true }>,
) {
  await page.evaluate(
    ({ command, outcome }) =>
      (
        Reflect.get(window, "__fakeVault") as {
          settle: (command: string, outcome: FakeOutcome) => void;
        }
      ).settle(command, outcome),
    { command, outcome },
  );
}

/** Files another app shares to myCarlos while the page is open (#61): they
 * wait for the next ask, as on focus. */
export async function fakeShare(page: Page, names: string[]) {
  await page.evaluate(
    (names) =>
      (
        Reflect.get(window, "__fakeVault") as {
          share: (names: string[]) => void;
        }
      ).share(names),
    names,
  );
}

/** Pending helper draws and draws actually cancelled in this window. */
export async function fakeViewDraws(
  page: Page,
): Promise<{ pending: number; cancelled: number }> {
  return page.evaluate(() =>
    (
      Reflect.get(window, "__fakeVault") as {
        viewDraws: () => { pending: number; cancelled: number };
      }
    ).viewDraws(),
  );
}

/** Simulates encrypted files disappearing or returning between native requests. */
export async function fakeMissingFiles(page: Page, names: string[]) {
  await page.evaluate(
    (names) =>
      (
        Reflect.get(window, "__fakeVault") as {
          missingFiles: (names: string[]) => void;
        }
      ).missingFiles(names),
    names,
  );
}
