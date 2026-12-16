import carlosLogo from "../brand/carlos-logo.jpg";
import { LanguageButton } from "./LanguageButton";
import {
  PersonDetailsOrLater,
  detailsProblem,
  trimmedDetails,
} from "./PersonDetails";
import { formatDate, useI18n, MessageKey } from "../i18n";
import { RevealableSecretField, SecretInput } from "./SecretInput";
import { useHideWhenAway } from "./useHideWhenAway";
import { useEvaluationBuild } from "./buildType";
import {
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from "react";
import { Icon } from "../Icon";
import { REMOVED } from "../deidentify/unicodeCleaningTable";

import { MAX_PASSPHRASE_BYTES, utf8Length } from "../vault";
import {
  NAME_INPUT_MAX_LENGTH,
  nameIsShared,
  nameTooLong,
} from "./recordPresentation";
import { RestoreBackup } from "./RestoreBackup";
import {
  MIN_PASSPHRASE_CHARS,
  PassphraseChecklist,
  tooShortPassphrase,
  useNewPassphraseRules,
  type CheckPassphraseRules,
} from "./PassphraseChecklist";
import type { PersonDetails, TrayWaiting, VaultBridge } from "../vault";

export { MIN_PASSPHRASE_CHARS, tooShortPassphrase };

/** `YYYY-MM-DD` as the app's language words a day and month: "Dec 25", "25 déc.". The tray's own
 * sentence words it the same way (`native-tray-date`; a test keeps them equal). */
export const dayAndMonth = (date: string, locale: string) => {
  const [year, month, day] = date.split("-").map(Number);
  return formatDate(
    new Date(year, month - 1, day),
    { day: "numeric", month: "short" },
    locale,
  );
};

/** The longest name a vault can be given (the registry's own rule, `name_is_valid`): the
 * screen says so early instead of sending a name the native side would refuse. */
export const MAX_VAULT_NAME_CHARS = 64;

/** The registry's empty-name check before case folding. An invisible username must never be
 * passed to a command that can interpret an empty name as the default vault. */
function hasVaultName(name: string): boolean {
  return Array.from(name.normalize("NFKC")).some((character) => {
    if (/\p{White_Space}/u.test(character)) return false;
    const point = character.codePointAt(0)!;
    return !REMOVED.some(([first, last]) => point >= first && point <= last);
  });
}

/** What restoring a backup needs from the bridge. */
export type RestoreBridge = Pick<
  VaultBridge,
  "pickRestoreSource" | "inspectRestore" | "restore"
>;

const FRAME_STATES = {
  Locked: "frame.state.locked",
  Locking: "frame.state.locking",
  "Not locked": "frame.state.notLocked",
  "Setting up": "frame.state.settingUp",
  Opening: "frame.state.opening",
} as const satisfies Record<string, MessageKey>;

export function VaultAuthFrame({
  state,
  language = false,
  split = false,
  children,
}: {
  state: keyof typeof FRAME_STATES;
  /** The language button, for the screens that have no list of their own. */
  language?: boolean;
  /** The unlock screen: the window is split in two, the brand on the left and the form on the
   * right, and fills the whole window instead of sitting in a card (the language button is then
   * the screen's own, at its top right). */
  split?: boolean;
  children: ReactNode;
}) {
  const { t } = useI18n();
  // The unlock and set-up screens have no title bar (Ben, #489): the form starts at the top. Its
  // words stay for screen readers, as the window's name and state.
  const bare = split || state === "Setting up";
  // An evaluation build warns against real patient information; a release build does not (#728).
  const evaluation = useEvaluationBuild();
  return (
    <div
      className={`evaluation-page native-vault-page${split ? " native-auth-split" : ""}`}
    >
      {evaluation && (
        <div className="evaluation-banner" role="note">
          <strong>{t("frame.banner.title")}</strong>
          <span>{t("frame.banner.body")}</span>
        </div>
      )}
      <div className="page-wrap native-auth-wrap">
        <section
          className={`app-window native-auth-window${bare ? " native-auth-bare" : ""}`}
          aria-label={t("frame.window.label")}
        >
          <header className={bare ? "sr-only" : "titlebar"}>
            <span className="window-title">myCarlos</span>
            <span className="native-auth-state">
              <Icon name="shield" /> {t(FRAME_STATES[state])}
            </span>
          </header>
          <main className="vault-auth">
            {language && <LanguageButton />}
            {children}
          </main>
        </section>
      </div>
    </div>
  );
}

const AUTH_NOTICE_ID = "auth-notice";

// A status line is read out only when its text changes while it is on the
// page, so this one stays there when empty, and a wrong passphrase is then
// announced. A message a screen opens with, such as "Vault locked.", is not a
// change: the unlock screen also gives it as the description of the
// Passphrase field, which has focus.
function AuthNotice({
  notice,
  id = AUTH_NOTICE_ID,
}: {
  notice: string;
  id?: string;
}) {
  return (
    <p id={id} role="status">
      {notice}
    </p>
  );
}

/** The typed confirmation shared by every place that can set the vault
 * aside (#71: nothing erases it). */
export function ResetConfirmation({
  busy,
  actionLabel,
  onReset,
}: {
  busy: boolean;
  actionLabel: string;
  onReset: (confirmation: string) => Promise<void>;
}) {
  const { t } = useI18n();
  const resetPhrase = t("native.reset.phrase");
  const [resetText, setResetText] = useState("");
  return (
    <>
      {/* #69: what erasing does, in plain words, before the typed check. */}
      <p className="reset-plainly">{t("reset.plainly")}</p>
      <label>
        {t("reset.type", { phrase: resetPhrase })}
        <input
          maxLength={resetPhrase.normalize("NFD").length + 1}
          value={resetText}
          onChange={(event) => setResetText(event.target.value)}
        />
      </label>
      <button
        className="button danger"
        type="button"
        disabled={
          busy || resetText.normalize("NFC") !== resetPhrase.normalize("NFC")
        }
        onClick={() => void onReset(resetText)}
      >
        {actionLabel}
      </button>
    </>
  );
}

export function CreateVault({
  busy,
  notice,
  onCreate,
  askDetails = false,
  checkRules,
  restoreBridge,
  onRestored,
  newVault,
  askVaultName = false,
  wayOut,
}: {
  busy: boolean;
  notice: string;
  /** Shown under the notice: a way out of what the notice says, such as a Mac's Time Machine
   * switch when the vault could not be kept out of Time Machine (#696). */
  wayOut?: ReactNode;
  /** `details` are the first person's full name and birth date, unless the
   * patient chose to add them later (#234). `vaultName` is given whenever the
   * screen asks for a vault username: another vault on the device
   * (`newVault`, #357), or the first one where the device opens vaults by
   * username (`askVaultName`, #489). */
  onCreate: (
    profile: string,
    passphrase: string,
    details?: PersonDetails,
    vaultName?: string,
  ) => Promise<void>;
  /** Setting up ANOTHER vault on this device (#357), from Security in an unlocked vault or from
   * the unlock screen (`fromLockScreen`): the screen also asks for the new vault's name, says the
   * others are not touched, says that the device asks for a confirmation first, in a window this
   * app cannot click (#562), and can be cancelled. From the lock screen no vault is open, so it
   * does not say that one is locked first. */
  newVault?: { onCancel: () => void; fromLockScreen?: boolean };
  /** The device's first vault, where vaults are opened by a username and a
   * passphrase (#489): the screen asks for the username, as for another vault. */
  askVaultName?: boolean;
  /** Whether the vault can keep a person's details: then they are asked for
   * here, after whose records these are, or left for later. */
  askDetails?: boolean;
  /** The vault's own judgement of a passphrase being typed (#69). Without
   * it, the checklist ticks only the length; Create still judges it all. */
  checkRules?: CheckPassphraseRules;
  restoreBridge: RestoreBridge;
  onRestored: () => void;
}) {
  const { t } = useI18n();
  const [profile, setProfile] = useState("");
  // The username the new vault is opened by on the unlock screen.
  const asksVaultName = Boolean(newVault) || askVaultName;
  const [vaultName, setVaultName] = useState("");
  const nameForVault = vaultName.trim();
  const vaultNameInvalid =
    asksVaultName &&
    (!hasVaultName(vaultName) ||
      Array.from(nameForVault).length > MAX_VAULT_NAME_CHARS);
  const newVaultNameRef = useRef<HTMLInputElement | null>(null);
  const [details, setDetails] = useState<PersonDetails>({});
  const [birthDateUnknown, setBirthDateUnknown] = useState(false);
  const [detailsLater, setDetailsLater] = useState(false);
  const detailsInvalid =
    askDetails &&
    !detailsLater &&
    Boolean(detailsProblem(details, birthDateUnknown));
  const [passphrase, setPassphrase] = useState("");
  const [confirmation, setConfirmation] = useState("");
  // Opened by a button that is gone now (Continue on the comfort screen):
  // the focus goes to the first box rather than nowhere.
  const nameRef = useRef<HTMLInputElement | null>(null);
  useEffect(() => {
    const active = document.activeElement;
    if (!active || active === document.body) nameRef.current?.focus();
  }, []);
  // #69: each box can show what was typed in it.
  const [shown, setShown] = useState(false);
  const [confirmationShown, setConfirmationShown] = useState(false);
  // Shown text must not wait on screen, or in an app switcher's picture.
  useHideWhenAway(() => {
    setShown(false);
    setConfirmationShown(false);
  });
  const { rules, forget } = useNewPassphraseRules(
    checkRules,
    passphrase,
    profile,
    busy,
  );
  const tooLong = utf8Length(passphrase) > MAX_PASSPHRASE_BYTES;
  const tooShort = tooShortPassphrase(passphrase);
  const profileTooLong = nameTooLong(profile);
  const profileShared = nameIsShared(profile);
  // A rule the vault has said is not met: Create would only be refused.
  const unmet = rules !== null && !(rules.notAName && rules.hardToGuess);
  // Everything but the person's details.
  const otherwiseInvalid =
    !profile.trim() ||
    profileTooLong ||
    profileShared ||
    tooLong ||
    tooShort ||
    unmet ||
    vaultNameInvalid ||
    passphrase !== confirmation;
  const invalid = detailsInvalid || otherwiseInvalid;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (invalid) return;
    const secret = passphrase;
    setPassphrase("");
    setConfirmation("");
    setVaultName("");
    setShown(false);
    setConfirmationShown(false);
    forget();
    const forVault = asksVaultName ? nameForVault : undefined;
    if (newVault) void onCreate(profile, secret, undefined, nameForVault);
    else if (askDetails && !detailsLater)
      void onCreate(profile, secret, trimmedDetails(details), forVault);
    else if (forVault !== undefined)
      void onCreate(profile, secret, undefined, forVault);
    else void onCreate(profile, secret);
  };
  return (
    <VaultAuthFrame state="Setting up" language>
      <section className="vault-card" aria-labelledby="create-title">
        <p className="vault-kicker">{t("auth.kicker")}</p>
        <h1 id="create-title">
          {t(newVault ? "newVault.title" : "create.title")}
        </h1>
        <p>
          {t(
            newVault
              ? newVault.fromLockScreen
                ? "newVault.introLocked"
                : "newVault.intro"
              : "create.intro",
          )}
        </p>
        {!newVault && <p>{t("create.stays")}</p>}
        {newVault && <p>{t("newVault.others")}</p>}
        <form onSubmit={submit}>
          {asksVaultName && (
            <>
              <label>
                {t("newVault.name.label")}
                <input
                  ref={newVaultNameRef}
                  required
                  autoComplete="username"
                  maxLength={NAME_INPUT_MAX_LENGTH}
                  aria-describedby="new-vault-name-hint"
                  value={vaultName}
                  onChange={(e) => setVaultName(e.target.value)}
                />
              </label>
              <p id="new-vault-name-hint">{t("newVault.name.hint")}</p>
              {vaultName && vaultNameInvalid && (
                <p role="alert">{t("newVault.name.invalid")}</p>
              )}
            </>
          )}
          <label>
            {t("create.profile.label")}
            <input
              ref={nameRef}
              required
              maxLength={NAME_INPUT_MAX_LENGTH}
              value={profile}
              onChange={(e) => {
                setProfile(e.target.value);
                forget();
              }}
            />
          </label>
          {profileTooLong && <p role="alert">{t("create.profile.tooLong")}</p>}
          {profileShared && (
            <p role="alert">
              {t("create.profile.sharedTaken", {
                folder: t("interface.LibrarySidebar.sharedWithMe"),
              })}
            </p>
          )}
          {askDetails && (
            <PersonDetailsOrLater
              details={details}
              onChange={setDetails}
              birthDateUnknown={birthDateUnknown}
              onBirthDateUnknownChange={setBirthDateUnknown}
              later={detailsLater}
              onLaterChange={setDetailsLater}
              otherwiseReady={!otherwiseInvalid}
            />
          )}
          <RevealableSecretField
            label={t("passphrase.label")}
            actionLabel={t(shown ? "passphrase.hide" : "passphrase.show")}
            shown={shown}
            onToggle={() => setShown((current) => !current)}
            required
            autoComplete={shown ? "off" : "new-password"}
            aria-describedby={
              passphrase && tooShort
                ? "passphrase-rules passphrase-too-short"
                : "passphrase-rules"
            }
            value={passphrase}
            onChange={(e) => {
              setPassphrase(e.target.value);
              forget();
            }}
          />
          <PassphraseChecklist
            id="passphrase-rules"
            passphrase={passphrase}
            rules={rules}
          />
          {/* While typing, not only once the confirmation is filled in. Not an
              alert: it would interrupt a screen reader at every keystroke and
              repeat the checklist. The box is described by it instead. */}
          {passphrase && tooShort && (
            <p id="passphrase-too-short">
              {t("passphrase.tooShort", { min: MIN_PASSPHRASE_CHARS })}
            </p>
          )}
          {tooLong && <p role="alert">{t("passphrase.tooLong")}</p>}
          <RevealableSecretField
            label={t("passphrase.confirm.label")}
            actionLabel={`${t(confirmationShown ? "passphrase.hide" : "passphrase.show")} ${t("passphrase.show.inConfirm")}`}
            shown={confirmationShown}
            onToggle={() => setConfirmationShown((current) => !current)}
            required
            autoComplete={confirmationShown ? "off" : "new-password"}
            value={confirmation}
            onChange={(e) => setConfirmation(e.target.value)}
          />
          {confirmation && passphrase !== confirmation && (
            <p role="alert">{t("passphrase.mismatch")}</p>
          )}
          {newVault && !newVault.fromLockScreen && (
            <p>{t("newVault.lockNote")}</p>
          )}
          {newVault && <p>{t("newVault.confirmNote")}</p>}
          <AuthNotice notice={notice} />
          {wayOut}
          <button className="button primary" disabled={busy || invalid}>
            {t(newVault ? "newVault.submit" : "create.submit")}
          </button>
          {newVault && (
            <button
              className="button"
              type="button"
              disabled={busy}
              onClick={newVault.onCancel}
            >
              {t("newVault.cancel")}
            </button>
          )}
        </form>
        {!newVault && (
          <details className="vault-reset">
            <summary>{t("restore.summary")}</summary>
            {/* On a device with no vault yet the backup becomes its first vault, opened by the
                username typed above (#489): a new device's way back to its records. */}
            <RestoreBackup
              bridge={restoreBridge}
              onRestored={onRestored}
              vaultName={
                asksVaultName
                  ? vaultNameInvalid
                    ? null
                    : nameForVault
                  : undefined
              }
              onInvalidVaultName={() => newVaultNameRef.current?.focus()}
              note={asksVaultName ? "restore.namedHere" : undefined}
            />
          </details>
        )}
      </section>
    </VaultAuthFrame>
  );
}

export function UnlockVault({
  busy,
  notice,
  waiting = 0,
  trayWaiting,
  autoLockMinutes,
  onUnlock,
  severalVaults,
  onRecover,
  onReset,
  restoreBridge,
  onRestored,
  wayOut,
}: {
  busy: boolean;
  notice: string;
  /** Shown under the Unlock form's notice, as for `CreateVault`. */
  wayOut?: ReactNode;
  /** Several vaults on one device (#357). Given wherever the native side can open a vault by
   * name: the screen then asks for a Vault name (pre-filled "Main", the first vault's name) and
   * the passphrase, like a username and a password, on every device alike. There is no list and
   * no "other vault" link (Ben, 30 Nov). Without it the screen is as it always was. */
  severalVaults?: {
    /** "Set up a new vault…" (#562): a new person can set a vault up from the lock screen. The
     * device asks for a confirmation of its own, which this page cannot click, before anything
     * is created. Given wherever the native side can add a vault. */
    onSetUp?: () => void;
  };
  /** How many shared files wait for an unlock. Their names are not shown. */
  waiting?: number;
  /** The tray check found a document waiting at the clinic (#230): one fixed sentence, with
   * nothing about the document, the clinic or the person. */
  trayWaiting?: TrayWaiting;
  autoLockMinutes: number;
  /** `vaultName` is given whenever the screen asks for one (several vaults): the typed username,
   * never empty. Without it, this is the device's own vault, exactly as before. */
  onUnlock: (passphrase: string, vaultName?: string) => Promise<void>;
  /** `vaultName` as for `onUnlock`: the vault whose username is typed (#489). */
  onRecover: (
    recoveryKey: string,
    newPassphrase: string,
    vaultName?: string,
  ) => Promise<void>;
  /** `vaultName` as for `onUnlock`: the vault to set aside (#489). */
  onReset: (confirmation: string, vaultName?: string) => Promise<void>;
  restoreBridge: RestoreBridge;
  onRestored: () => void;
}) {
  const { locale, t } = useI18n();
  const [passphrase, setPassphrase] = useState("");
  // The vault username, empty at first: the person types it, or their password manager fills it
  // (#489). It stays as typed after a wrong passphrase, so only the passphrase has to be typed
  // again (#562 review); the screen's own state is all there is: nothing else keeps it.
  const [vaultName, setVaultName] = useState("");
  // Unlock was chosen with no username: said next to the field, and nothing is sent. A check in
  // this page alone, before any try, so it tells nothing about which usernames exist.
  const [nameMissing, setNameMissing] = useState(false);
  const vaultNameRef = useRef<HTMLInputElement | null>(null);
  // Messages go next to the part of the screen they answer: the Unlock form,
  // or the recovery key and erase controls under "Forgot your passphrase?".
  const [source, setSource] = useState<"unlock" | "forgot">("unlock");
  const passphraseRef = useRef<HTMLInputElement | null>(null);
  // Show the passphrase as text while typing it (#69, as on the set-up screens); never kept after
  // it is sent.
  const [showPassphrase, setShowPassphrase] = useState(false);
  // Shown text must not wait on screen, or in an app switcher's picture.
  useHideWhenAway(() => setShowPassphrase(false));
  const unlockNotice = source === "unlock" ? notice : "";
  // The vault an action under the form is for (#489): the one whose username is typed above,
  // required as for Unlock. `undefined` where the screen asks for no username; `null` when it is
  // missing, which is said by the field before anything is sent.
  const typedVaultName = severalVaults
    ? hasVaultName(vaultName)
      ? vaultName.trim()
      : null
    : undefined;
  const reportMissingVaultName = () => {
    setNameMissing(true);
    vaultNameRef.current?.focus();
  };
  // No vault passphrase can be longer, so say so instead of sending it to a
  // native refusal that can only report invalid input.
  const tooLong = utf8Length(passphrase) > MAX_PASSPHRASE_BYTES;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (tooLong) return;
    // The username is required wherever the screen asks for one (#489). The passphrase is kept,
    // so only the username has to be added.
    if (typedVaultName === null) {
      reportMissingVaultName();
      return;
    }
    const secret = passphrase;
    setPassphrase("");
    setShowPassphrase(false);
    setSource("unlock");
    if (typedVaultName !== undefined) void onUnlock(secret, typedVaultName);
    else void onUnlock(secret);
  };
  return (
    <VaultAuthFrame state="Locked" split>
      <div className="unlock-brand">
        {/* The logo is decoration: the name under it says what it is. */}
        <span className="unlock-logo">
          <img src={carlosLogo} alt="" width="128" height="128" />
        </span>
        <p className="unlock-brand-name">myCarlos</p>
        <p className="unlock-brand-tagline">{t("unlock.brand.tagline")}</p>
      </div>
      <LanguageButton />
      <div className="unlock-pane">
        <section className="vault-card" aria-labelledby="unlock-title">
          <p className="vault-kicker">{t("auth.kicker")}</p>
          <h1 id="unlock-title">{t("unlock.title")}</h1>
          <p>{t("unlock.autoLock", { count: autoLockMinutes })}</p>
          {/* A document waiting at a clinic (#230): one sentence, nothing about it but the date
              to unlock by, when the clinic's portal named one (#726). */}
          {trayWaiting?.waiting && (
            <p className="native-received-waiting" role="status">
              {trayWaiting.unlockBy
                ? t("native.tray.waitingBy", {
                    date: dayAndMonth(trayWaiting.unlockBy, locale),
                  })
                : t("native.tray.waiting")}
            </p>
          )}
          {/* Shared files waiting: a count, never a name, since whoever is
            looking on has not unlocked. */}
          {waiting > 0 && (
            <p className="native-received-waiting">
              {waiting === 1
                ? t("unlock.waiting.one", {
                    folder: t("interface.LibrarySidebar.sharedWithMe"),
                  })
                : t("unlock.waiting", {
                    count: waiting,
                    folder: t("interface.LibrarySidebar.sharedWithMe"),
                  })}
            </p>
          )}
          <form onSubmit={submit}>
            {/* Several vaults: a name and a passphrase, like a username and a password. Never a
                list of the names a device holds, and no link to "another" vault. */}
            {severalVaults && (
              <>
                <label>
                  {t("unlock.vaultName")}
                  <input
                    ref={vaultNameRef}
                    // The first box of the form now that it starts empty.
                    autoFocus
                    autoComplete="username"
                    spellCheck={false}
                    aria-required="true"
                    aria-invalid={nameMissing || undefined}
                    // The screen's message (why it locked, a refusal) is said by the field that
                    // has focus as the screen opens, and this one is first now (#489).
                    aria-describedby={
                      [
                        nameMissing && "vault-name-missing",
                        unlockNotice && AUTH_NOTICE_ID,
                      ]
                        .filter(Boolean)
                        .join(" ") || undefined
                    }
                    value={vaultName}
                    onChange={(event) => {
                      setVaultName(event.target.value);
                      if (hasVaultName(event.target.value))
                        setNameMissing(false);
                    }}
                  />
                </label>
                {nameMissing && (
                  <p id="vault-name-missing" role="alert">
                    {t("unlock.vaultName.missing")}
                  </p>
                )}
              </>
            )}
            <RevealableSecretField
              label={t("passphrase.label")}
              actionLabel={t(
                showPassphrase ? "passphrase.hide" : "passphrase.show",
              )}
              shown={showPassphrase}
              onToggle={() => setShowPassphrase((current) => !current)}
              ref={passphraseRef}
              autoFocus={!severalVaults}
              required
              autoComplete={showPassphrase ? "off" : "current-password"}
              aria-describedby={unlockNotice ? AUTH_NOTICE_ID : undefined}
              value={passphrase}
              onChange={(e) => setPassphrase(e.target.value)}
            />
            {tooLong && <p role="alert">{t("passphrase.longerThanAny")}</p>}
            <AuthNotice notice={unlockNotice} />
            {wayOut}
            <button className="button primary" disabled={busy || tooLong}>
              {t("unlock.submit")}
            </button>
            {severalVaults?.onSetUp && (
              <button
                className="button"
                type="button"
                disabled={busy}
                onClick={severalVaults.onSetUp}
              >
                {t("security.newVault.button")}
              </button>
            )}
          </form>
          {/* Recovering, erasing and restoring a backup act on the vault whose username is typed
              above (#489), so they are always shown: there is no vault they are "for" until then. */}
          <details className="vault-reset">
            <summary>{t("unlock.forgot.summary")}</summary>
            <RecoverWithKey
              busy={busy}
              notice={source === "forgot" ? notice : ""}
              onRecover={(recoveryKey, newPassphrase) => {
                setSource("forgot");
                if (typedVaultName === null) {
                  reportMissingVaultName();
                  return Promise.resolve();
                }
                return onRecover(recoveryKey, newPassphrase, typedVaultName);
              }}
            />
            <h2 className="vault-reset-heading">{t("unlock.noKey.heading")}</h2>
            <p>{t("unlock.noKey.body")}</p>
            <ResetConfirmation
              busy={busy}
              actionLabel={t("reset.submit")}
              onReset={(confirmation) => {
                setSource("forgot");
                if (typedVaultName === null) {
                  reportMissingVaultName();
                  return Promise.resolve();
                }
                return onReset(confirmation, typedVaultName);
              }}
            />
          </details>
          <details className="vault-reset">
            <summary>{t("restore.summary")}</summary>
            <RestoreBackup
              bridge={restoreBridge}
              vaultName={typedVaultName}
              onInvalidVaultName={reportMissingVaultName}
              namedRefusal="unlock.restoreFailed"
              onRestored={() => {
                // Its message belongs by the Passphrase field, which is next,
                // and the button that had focus is gone.
                setSource("unlock");
                onRestored();
                passphraseRef.current?.focus();
              }}
            />
          </details>
        </section>
      </div>
    </VaultAuthFrame>
  );
}

// What is typed on the recovery form is cleared after this long untouched.
export const UNATTENDED_CLEAR_MS = 5 * 60 * 1000;

/** Opens the vault with its recovery key and replaces the forgotten
 * passphrase. */
function RecoverWithKey({
  busy,
  notice,
  onRecover,
}: {
  busy: boolean;
  notice: string;
  onRecover: (recoveryKey: string, newPassphrase: string) => Promise<void>;
}) {
  const { t } = useI18n();
  const [recoveryKey, setRecoveryKey] = useState("");
  const [shown, setShown] = useState(false);
  const [passphrase, setPassphrase] = useState("");
  const [confirmation, setConfirmation] = useState("");
  // The key shown as text goes back to dots as soon as the app may leave the screen (before an
  // app switcher's picture is taken, which is before the page is reported hidden).
  useHideWhenAway(() => setShown(false));
  // Nothing locks this screen, so what was typed here is cleared when the app
  // is hidden: it must not wait on screen, or in an app switcher's picture.
  useEffect(() => {
    const clearWhenHidden = () => {
      if (document.visibilityState !== "hidden") return;
      setRecoveryKey("");
      setPassphrase("");
      setConfirmation("");
      setShown(false);
    };
    document.addEventListener("visibilitychange", clearWhenHidden);
    return () =>
      document.removeEventListener("visibilitychange", clearWhenHidden);
  }, []);
  // Nor may it wait on a screen left unattended.
  useEffect(() => {
    if (!recoveryKey && !passphrase && !confirmation) return;
    const timer = window.setTimeout(() => {
      setRecoveryKey("");
      setPassphrase("");
      setConfirmation("");
      setShown(false);
    }, UNATTENDED_CLEAR_MS);
    return () => window.clearTimeout(timer);
  }, [recoveryKey, passphrase, confirmation]);
  const tooLong = utf8Length(passphrase) > MAX_PASSPHRASE_BYTES;
  const tooShort = tooShortPassphrase(passphrase);
  const invalid =
    !recoveryKey.trim() || tooLong || tooShort || passphrase !== confirmation;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (invalid) return;
    const newPassphrase = passphrase;
    setPassphrase("");
    setConfirmation("");
    // The key stays, so that a typo in it can be corrected, but hidden again.
    setShown(false);
    void onRecover(recoveryKey, newPassphrase);
  };
  return (
    <form onSubmit={submit}>
      <p>{t("recover.intro")}</p>
      <label>
        {t("recover.key.label")}
        <SecretInput
          aria-label={t("recover.key.label")}
          required
          type={shown ? "text" : "password"}
          secretKind="recovery key"
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="characters"
          spellCheck={false}
          maxLength={64}
          aria-describedby="recover-key-format"
          value={recoveryKey}
          onChange={(e) => setRecoveryKey(e.target.value)}
        />
      </label>
      <small id="recover-key-format">{t("recover.key.format")}</small>
      <button
        className="button"
        type="button"
        aria-pressed={shown}
        onClick={() => setShown((current) => !current)}
      >
        {t("recover.key.show")}
      </button>
      <label>
        {t("passphrase.new.label")}
        <SecretInput
          aria-label={t("passphrase.new.label")}
          required
          type="password"
          autoComplete="new-password"
          aria-describedby="recover-passphrase-rules"
          value={passphrase}
          onChange={(e) => setPassphrase(e.target.value)}
        />
      </label>
      <small id="recover-passphrase-rules">
        {t("passphrase.rules", { min: MIN_PASSPHRASE_CHARS })}
      </small>
      <label>
        {t("passphrase.confirmNew.label")}
        <SecretInput
          aria-label={t("passphrase.confirmNew.label")}
          required
          type="password"
          autoComplete="new-password"
          value={confirmation}
          onChange={(e) => setConfirmation(e.target.value)}
        />
      </label>
      {confirmation && passphrase !== confirmation && (
        <p role="alert">{t("passphrase.mismatch")}</p>
      )}
      {tooLong && <p role="alert">{t("passphrase.tooLong")}</p>}
      {tooShort && confirmation && (
        <p role="alert">
          {t("passphrase.tooShort", { min: MIN_PASSPHRASE_CHARS })}
        </p>
      )}
      <AuthNotice id="recover-notice" notice={notice} />
      <button className="button primary" disabled={busy || invalid}>
        {t("recover.submit")}
      </button>
    </form>
  );
}
