import { useEffect, useRef, useState } from "react";
import { useI18n } from "../i18n";
import type { FoundVaults } from "../vault";

/**
 * "Use a different vault" on the unlock screen (#357): a Vault name field, never a list, since the
 * device keeps no readable name (only a salted hash of each) and a list would also say which names
 * exist. Closed by default and shown on every device, so that showing it says nothing about how
 * many vaults there are. An empty name is the device's own vault: Unlock then behaves as it always
 * did. Inside it, "Find my other vaults" tries the typed passphrase on each folder the device does
 * not know, and names what it finds (all or none).
 *
 * Nothing here says how many vaults the device lists. After a search the screen shows the counts
 * that search returned (found, did not open, empty): they depend on the passphrase typed, and a
 * search with ANY passphrase returns counts of the folders the registry does not list, so they say
 * nothing of the listed vaults. The opaque folder ids a search returns reach this page's code, but
 * only to be used as keys and sent back to name the vaults; they are never shown.
 */
export function OtherVaults({
  highlightChoice = false,
  name,
  onName,
  passphrase,
  busy,
  onFind,
  onNameFound,
}: {
  highlightChoice?: boolean;
  name: string;
  onName: (value: string) => void;
  /** The passphrase typed on the unlock screen, which "Find vaults" tries. */
  passphrase: string;
  busy: boolean;
  /** Runs the search (counted as passphrase tries); null when it could not run. */
  onFind: (passphrase: string) => Promise<FoundVaults | null>;
  /** Saves the names given to the found vaults, all or none: whether it was saved. */
  onNameFound: (vaults: { id: string; name: string }[]) => Promise<boolean>;
}) {
  const { t } = useI18n();
  const [result, setResult] = useState<FoundVaults | null>(null);
  // The name typed for each found vault, in the order they were found.
  const [names, setNames] = useState<string[]>([]);
  const [saved, setSaved] = useState<"" | "saved" | "failed">("");
  const find = async () => {
    setSaved("");
    setResult(null);
    const found = await onFind(passphrase);
    if (!found) return;
    setResult(found);
    setNames(found.found.map(() => ""));
  };
  const save = async () => {
    if (!result) return;
    const ok = await onNameFound(
      result.found.map((id, index) => ({ id, name: names[index].trim() })),
    );
    setSaved(ok ? "saved" : "failed");
    if (ok) {
      setResult(null);
      setNames([]);
    }
  };
  const everyNameGiven = names.every((value) => value.trim().length > 0);
  // After a sign out the highlighted choice is where the person lands (the passphrase box is not
  // focused then). React's `autoFocus` only reaches form controls, so it is done here.
  const choiceRef = useRef<HTMLElement>(null);
  useEffect(() => {
    if (highlightChoice) choiceRef.current?.focus();
  }, [highlightChoice]);
  return (
    <details className="vault-reset other-vaults">
      <summary ref={choiceRef} data-highlighted={highlightChoice || undefined}>
        {t("unlock.otherVault.summary")}
      </summary>
      <label>
        {t("unlock.otherVault.name")}
        <input
          autoComplete="off"
          spellCheck={false}
          aria-describedby="other-vault-hint"
          value={name}
          onChange={(event) => onName(event.target.value)}
        />
      </label>
      <p id="other-vault-hint">{t("unlock.otherVault.hint")}</p>
      <h2 className="vault-reset-heading">{t("unlock.otherVault.find")}</h2>
      <p>{t("unlock.otherVault.findHelp")}</p>
      <button
        className="button"
        type="button"
        disabled={busy || !passphrase}
        onClick={() => void find()}
      >
        {t("unlock.otherVault.findButton")}
      </button>
      {result && (
        <div role="status" className="other-vaults-result">
          {result.found.length > 0 ? (
            <p>
              {t("unlock.otherVault.found", { count: result.found.length })}
            </p>
          ) : (
            <p>{t("unlock.otherVault.none")}</p>
          )}
          {result.notOpened > 0 && (
            <p>
              {t("unlock.otherVault.notOpened", { count: result.notOpened })}
            </p>
          )}
          {result.empty > 0 && (
            <p>{t("unlock.otherVault.empty", { count: result.empty })}</p>
          )}
        </div>
      )}
      {result && result.found.length > 0 && (
        <fieldset className="other-vaults-names">
          <legend>{t("unlock.otherVault.nameTitle")}</legend>
          {result.found.map((id, index) => (
            <label key={id}>
              {t("unlock.otherVault.nameLabel", {
                number: index + 1,
                count: result.found.length,
              })}
              <input
                autoComplete="off"
                spellCheck={false}
                value={names[index] ?? ""}
                onChange={(event) =>
                  setNames((current) =>
                    current.map((value, at) =>
                      at === index ? event.target.value : value,
                    ),
                  )
                }
              />
            </label>
          ))}
          <button
            className="button primary"
            type="button"
            disabled={busy || !everyNameGiven}
            onClick={() => void save()}
          >
            {t("unlock.otherVault.save")}
          </button>
        </fieldset>
      )}
      {saved === "saved" && <p role="status">{t("unlock.otherVault.named")}</p>}
      {saved === "failed" && (
        <p role="alert">{t("unlock.otherVault.nameFailed")}</p>
      )}
    </details>
  );
}
