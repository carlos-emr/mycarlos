import carlosLogo from "../brand/carlos-logo.jpg";
import { LanguageButton } from "./LanguageButton";
import {
  PersonDetailsOrLater,
  detailsProblem,
  trimmedDetails,
} from "./PersonDetails";
import { useI18n, MessageKey } from "../i18n";
import { SecretInput } from "./SecretInput";
import { useHideWhenAway } from "./useHideWhenAway";
import {
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from "react";
import { Icon } from "../Icon";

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
import type { PersonDetails, VaultBridge } from "../vault";

export { MIN_PASSPHRASE_CHARS, tooShortPassphrase };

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
  return (
    <div
      className={`evaluation-page native-vault-page${split ? " native-auth-split" : ""}`}
    >
      <div className="evaluation-banner" role="note">
        <strong>{t("frame.banner.title")}</strong>
        <span>{t("frame.banner.body")}</span>
      </div>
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
}: {
  busy: boolean;
  notice: string;
  /** `details` are the first person's full name and birth date, unless the
   * patient chose to add them later (#234). */
  onCreate: (
    profile: string,
    passphrase: string,
    details?: PersonDetails,
  ) => Promise<void>;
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
    passphrase !== confirmation;
  const invalid = detailsInvalid || otherwiseInvalid;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (invalid) return;
    const secret = passphrase;
    setPassphrase("");
    setConfirmation("");
    setShown(false);
    setConfirmationShown(false);
    forget();
    if (askDetails && !detailsLater)
      void onCreate(profile, secret, trimmedDetails(details));
    else void onCreate(profile, secret);
  };
  return (
    <VaultAuthFrame state="Setting up" language>
      <section className="vault-card" aria-labelledby="create-title">
        <p className="vault-kicker">{t("auth.kicker")}</p>
        <h1 id="create-title">{t("create.title")}</h1>
        <p>{t("create.intro")}</p>
        <p>{t("create.stays")}</p>
        <form onSubmit={submit}>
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
          <label>
            {t("passphrase.label")}
            <SecretInput
              aria-label={t("passphrase.label")}
              required
              type={shown ? "text" : "password"}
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
          </label>
          <button
            className="button show-secret"
            type="button"
            aria-pressed={shown}
            onClick={() => setShown((current) => !current)}
          >
            {t("passphrase.show")}
          </button>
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
          <label>
            {t("passphrase.confirm.label")}
            <SecretInput
              aria-label={t("passphrase.confirm.label")}
              required
              type={confirmationShown ? "text" : "password"}
              autoComplete={confirmationShown ? "off" : "new-password"}
              value={confirmation}
              onChange={(e) => setConfirmation(e.target.value)}
            />
          </label>
          <button
            className="button show-secret"
            type="button"
            aria-pressed={confirmationShown}
            onClick={() => setConfirmationShown((current) => !current)}
          >
            {t("passphrase.show")}
            <span className="sr-only"> {t("passphrase.show.inConfirm")}</span>
          </button>
          {confirmation && passphrase !== confirmation && (
            <p role="alert">{t("passphrase.mismatch")}</p>
          )}
          <AuthNotice notice={notice} />
          <button className="button primary" disabled={busy || invalid}>
            {t("create.submit")}
          </button>
        </form>
        <details className="vault-reset">
          <summary>{t("restore.summary")}</summary>
          <RestoreBackup bridge={restoreBridge} onRestored={onRestored} />
        </details>
      </section>
    </VaultAuthFrame>
  );
}

export function UnlockVault({
  busy,
  notice,
  waiting = 0,
  trayWaiting = false,
  autoLockMinutes,
  onUnlock,
  onRecover,
  onReset,
  restoreBridge,
  onRestored,
}: {
  busy: boolean;
  notice: string;
  /** How many shared files wait for an unlock. Their names are not shown. */
  waiting?: number;
  /** The tray check found a document waiting at the clinic (#230): one fixed sentence, with
   * nothing about the document, the clinic or the person. */
  trayWaiting?: boolean;
  autoLockMinutes: number;
  onUnlock: (passphrase: string) => Promise<void>;
  onRecover: (recoveryKey: string, newPassphrase: string) => Promise<void>;
  onReset: (confirmation: string) => Promise<void>;
  restoreBridge: RestoreBridge;
  onRestored: () => void;
}) {
  const { t } = useI18n();
  const [passphrase, setPassphrase] = useState("");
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
  // No vault passphrase can be longer, so say so instead of sending it to a
  // native refusal that can only report invalid input.
  const tooLong = utf8Length(passphrase) > MAX_PASSPHRASE_BYTES;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (tooLong) return;
    const secret = passphrase;
    setPassphrase("");
    setShowPassphrase(false);
    setSource("unlock");
    void onUnlock(secret);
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
      <div className="unlock-pane">
        <LanguageButton />
        <section className="vault-card" aria-labelledby="unlock-title">
          <p className="vault-kicker">{t("auth.kicker")}</p>
          <h1 id="unlock-title">{t("unlock.title")}</h1>
          <p>{t("unlock.autoLock", { count: autoLockMinutes })}</p>
          {/* A document waiting at a clinic (#230): one fixed sentence, nothing about it. */}
          {trayWaiting && (
            <p className="native-received-waiting" role="status">
              {t("native.tray.waiting")}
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
            <label>
              {t("passphrase.label")}
              <SecretInput
                aria-label={t("passphrase.label")}
                ref={passphraseRef}
                autoFocus
                required
                type={showPassphrase ? "text" : "password"}
                autoComplete={showPassphrase ? "off" : "current-password"}
                aria-describedby={unlockNotice ? AUTH_NOTICE_ID : undefined}
                value={passphrase}
                onChange={(e) => setPassphrase(e.target.value)}
              />
            </label>
            <button
              className="button show-secret"
              type="button"
              aria-pressed={showPassphrase}
              onClick={() => setShowPassphrase((current) => !current)}
            >
              {t("passphrase.show")}
            </button>
            {tooLong && <p role="alert">{t("passphrase.longerThanAny")}</p>}
            <AuthNotice notice={unlockNotice} />
            <button className="button primary" disabled={busy || tooLong}>
              {t("unlock.submit")}
            </button>
          </form>
          <details className="vault-reset">
            <summary>{t("unlock.forgot.summary")}</summary>
            <RecoverWithKey
              busy={busy}
              notice={source === "forgot" ? notice : ""}
              onRecover={(recoveryKey, newPassphrase) => {
                setSource("forgot");
                return onRecover(recoveryKey, newPassphrase);
              }}
            />
            <h2 className="vault-reset-heading">{t("unlock.noKey.heading")}</h2>
            <p>{t("unlock.noKey.body")}</p>
            <ResetConfirmation
              busy={busy}
              actionLabel={t("reset.submit")}
              onReset={(confirmation) => {
                setSource("forgot");
                return onReset(confirmation);
              }}
            />
          </details>
          <details className="vault-reset">
            <summary>{t("restore.summary")}</summary>
            <RestoreBackup
              bridge={restoreBridge}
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
