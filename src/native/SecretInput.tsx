import { useId, type ComponentPropsWithRef } from "react";
import { useI18n } from "../i18n";

type Props = Omit<ComponentPropsWithRef<"input">, "value" | "type"> & {
  value: string;
  type?: "password" | "text";
  secretKind?: "password" | "recovery key";
};

/** Keep the browser's protected input semantics. Only the count, never the
 * secret, goes into the accessible description (it is visually hidden, and
 * there is no hover text). Native screen reader password echo remains
 * controlled by the reader and needs device tests.
 * A secret shown as text is not handed to the spell checker, autocorrection or
 * capitalization (#69); a caller may still choose its capitalization, as the
 * recovery key does. */
export function SecretInput({
  value,
  type = "password",
  secretKind = "password",
  "aria-describedby": describedBy,
  ...props
}: Props) {
  const { t } = useI18n();
  const countId = useId();
  const countedValue =
    secretKind === "password" ? value.normalize("NFC") : value;
  const count = t(
    secretKind === "password"
      ? "secret.count.password"
      : "secret.count.recoveryKey",
    { count: Array.from(countedValue).length },
  );
  const description =
    type === "password"
      ? count
      : t("secret.count.shown", { description: count });
  return (
    <span className="secret-input">
      <input
        spellCheck={false}
        autoCorrect="off"
        autoCapitalize="off"
        {...props}
        type={type}
        value={value}
        aria-describedby={[countId, describedBy].filter(Boolean).join(" ")}
      />
      {/* Not drawn: the count is the field's description for a screen reader
          (aria-describedby above), and no hover text repeats it. */}
      <small id={countId} className="secret-count sr-only">
        {description}
      </small>
    </span>
  );
}

/** A labelled secret field with its visibility action inside the same border. */
export function RevealableSecretField({
  label,
  actionLabel,
  shown,
  onToggle,
  ...input
}: Omit<Props, "id" | "type"> & {
  label: string;
  actionLabel: string;
  shown: boolean;
  onToggle: () => void;
}) {
  const { t } = useI18n();
  const id = useId();
  return (
    <div className="revealable-secret">
      <label htmlFor={id}>{label}</label>
      <div className="secret-control">
        <SecretInput
          {...input}
          id={id}
          aria-label={label}
          type={shown ? "text" : "password"}
        />
        <button type="button" aria-controls={id} onClick={onToggle}>
          <span aria-hidden="true">
            {t(shown ? "secret.hide" : "secret.show")}
          </span>
          <span className="sr-only">{actionLabel}</span>
        </button>
      </div>
    </div>
  );
}
