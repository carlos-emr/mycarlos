import { useId, useRef } from "react";
import { Icon, type IconName } from "../Icon";
import { useI18n } from "../i18n";
import { useModalFocus } from "../useModalFocus";

export interface AddFileChoice {
  id: string;
  label: string;
  icon: IconName;
  disabled: boolean;
  onChoose: () => void;
}

export function LibraryAddActions({
  disabled,
  working,
  onOpen,
  onNewFolder,
}: {
  disabled: boolean;
  working: boolean;
  onOpen: () => void;
  onNewFolder: () => void;
}) {
  const { t } = useI18n();
  return (
    <div className="library-add-actions">
      <button
        type="button"
        className="button primary add-file-trigger"
        aria-haspopup="dialog"
        disabled={disabled || working}
        onClick={(event) => {
          event.currentTarget.focus();
          onOpen();
        }}
      >
        <Icon name="plus" />
        {t(
          working
            ? "interface.VaultLibrary.working"
            : "interface.AddMenu.addFile",
        )}
      </button>
      <button
        type="button"
        className="button"
        disabled={disabled || working}
        onClick={onNewFolder}
      >
        <Icon name="folder-plus" />
        {t("interface.VaultLibrary.newFolder")}
      </button>
    </div>
  );
}

export function AddFileDialog({
  choices,
  onClose,
}: {
  choices: AddFileChoice[];
  onClose: () => void;
}) {
  const { t } = useI18n();
  const title = useId();
  const dialog = useRef<HTMLElement | null>(null);
  useModalFocus(true, dialog, onClose);
  return (
    <div className="dialog-backdrop" role="presentation" onMouseDown={onClose}>
      <section
        className="record-dialog add-file-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={title}
        ref={dialog}
        onMouseDown={(event) => event.stopPropagation()}
      >
        <header className="dialog-head">
          <h2 id={title}>{t("interface.AddMenu.addFile")}</h2>
        </header>
        <div className="add-file-choices">
          {choices.map((choice) => (
            <button
              className="button"
              key={choice.id}
              type="button"
              disabled={choice.disabled}
              onClick={() => {
                onClose();
                choice.onChoose();
              }}
            >
              <Icon name={choice.icon} />
              {choice.label}
            </button>
          ))}
        </div>
        <footer className="dialog-actions">
          <button type="button" className="button" onClick={onClose}>
            {t("common.cancel")}
          </button>
        </footer>
      </section>
    </div>
  );
}
