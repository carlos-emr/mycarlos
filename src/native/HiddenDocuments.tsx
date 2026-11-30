import { useEffect, useRef } from "react";
import { useI18n, t as translateNow } from "../i18n";
import { Icon } from "../Icon";
import type { HiddenFolder, VaultRecord } from "../vault";
import { formatBytes, recordKind } from "./recordPresentation";

/**
 * The Hidden list (#71): documents taken out of view, never deleted. Each
 * keeps its encrypted file and comes back with Restore, except one hidden as
 * damaged whose file is still missing.
 */
export function HiddenDocuments({
  records,
  folderNameById,
  rootName = translateNow("sidebar.myRecords"),
  busy,
  readOnly,
  notice,
  onRestore,
  onBack,
  focusOnOpen = false,
  leftOutIds,
  hiddenFolders = [],
  folderLocation,
  onRestoreFolder,
}: {
  /** Folders hidden here, listed before the documents: a hidden folder comes back with what is in it. */
  hiddenFolders?: HiddenFolder[];
  /** Where a hidden folder was (a path from the top), for its row and its Restore button. */
  folderLocation?: (folder: HiddenFolder) => string;
  onRestoreFolder?: (folderId: string) => void;
  records: VaultRecord[];
  folderNameById: Map<string, string>;
  rootName?: string;
  busy: boolean;
  readOnly: boolean;
  notice: string;
  onRestore: (record: VaultRecord) => void;
  onBack?: () => void;
  focusOnOpen?: boolean;
  /** Records a backup was made without the file of: said so, not just missing. */
  leftOutIds?: ReadonlySet<string>;
}) {
  useI18n();
  const headingRef = useRef<HTMLHeadingElement | null>(null);
  useEffect(() => {
    if (focusOnOpen) headingRef.current?.focus();
  }, [focusOnOpen]);
  const total = records.reduce((sum, record) => sum + record.plaintextSize, 0);
  // Most recently hidden first.
  const sorted = [...records].sort(
    (left, right) => (right.hidden?.atMs ?? 0) - (left.hidden?.atMs ?? 0),
  );
  const sortedFolders = [...hiddenFolders].sort(
    (left, right) => right.hiddenAtMs - left.hiddenAtMs,
  );
  return (
    <main className="library-main purpose-screen native-hidden">
      {onBack && (
        <button className="button breadcrumb" type="button" onClick={onBack}>
          <span aria-hidden="true">‹</span>{" "}
          {translateNow("hidden.backToSecurity")}
        </button>
      )}
      <div className="main-head">
        <div>
          <h1 ref={headingRef} tabIndex={-1}>
            {translateNow("interface.HiddenDocuments.hidden")}
          </h1>
          <p>
            {translateNow("interface.count.documents", {
              count: records.length,
            })}{" "}
            · {formatBytes(total)}
          </p>
        </div>
      </div>
      <div className="purpose-note">
        <Icon name="info" />
        <span>
          {translateNow(
            "interface.HiddenDocuments.hiddenDocumentsStayInYourEncryptedVault",
          )}
        </span>
      </div>
      <p className="status-line" role="status" aria-live="polite">
        {notice}
      </p>
      <div
        className="filelist trash-list native-hidden-list"
        aria-label={translateNow("interface.count.hidden", {
          count: records.length + hiddenFolders.length,
        })}
      >
        <div className="file-head" aria-hidden="true">
          <span />
          <span className="sorted">{translateNow("library.column.name")}</span>
          <span className="column">
            {translateNow("interface.HiddenDocuments.wasIn")}
          </span>
          <span className="column">
            {translateNow("interface.HiddenDocuments.hidden")}
          </span>
          <span />
        </div>
        {sortedFolders.map((folder) => {
          const location = folderLocation?.(folder) ?? rootName;
          return (
            <article
              className="file-row"
              key={folder.id}
              aria-label={translateNow("library.folder.label", {
                name: folder.name,
              })}
            >
              <span className="trash-marker">
                <Icon name="hidden" />
              </span>
              <div className="file-name">
                <span className="document-icon folder">
                  <Icon name="folder" />
                </span>
                <span className="name-copy">
                  <strong>{folder.name}</strong>
                  <small>
                    {translateNow("hiddenPeople.documents", {
                      count: folder.documents,
                    })}
                    {folder.subfolders > 0 &&
                      " · " +
                        translateNow("interface.count.folders", {
                          count: folder.subfolders,
                        })}
                  </small>
                </span>
              </div>
              <span className="column">{location}</span>
              <span className="column hidden-date">
                {new Date(folder.hiddenAtMs).toLocaleDateString()}
              </span>
              {onRestoreFolder ? (
                <button
                  className="restore-button"
                  type="button"
                  aria-label={translateNow("hiddenFolders.restoreFor", {
                    name: folder.name,
                    location,
                  })}
                  disabled={busy || readOnly}
                  onClick={() => onRestoreFolder(folder.id)}
                >
                  {translateNow("interface.HiddenDocuments.restore")}
                </button>
              ) : (
                <span />
              )}
            </article>
          );
        })}
        {sorted.map((record) => {
          const kind = recordKind(record.displayName);
          const damaged = record.hidden?.reason === "damaged";
          const canRestore = !damaged || record.available;
          const place =
            record.folderIds
              .map((id) => folderNameById.get(id))
              .filter(Boolean)
              .join(", ") || rootName;
          return (
            <article
              className="file-row"
              key={record.id}
              aria-label={translateNow("interface.hidden.record", {
                name: record.displayName,
              })}
            >
              <span className="trash-marker">
                <Icon name="hidden" />
              </span>
              <div className="file-name">
                <span className={`document-icon ${kind.icon}`}>
                  <Icon name={kind.icon} />
                </span>
                <span className="name-copy">
                  <strong>{record.displayName}</strong>
                  <small>
                    {formatBytes(record.plaintextSize)} · {kind.label}
                    {damaged &&
                      (record.available
                        ? " · " + translateNow("interface.hidden.fileBack")
                        : " · " +
                          (leftOutIds?.has(record.id)
                            ? translateNow("interface.hidden.videoLeftOut")
                            : translateNow("interface.hidden.fileMissing")))}
                  </small>
                </span>
              </div>
              <span className="column">{place}</span>
              <span className="column hidden-date">
                {record.hidden
                  ? new Date(record.hidden.atMs).toLocaleDateString()
                  : ""}
              </span>
              {canRestore ? (
                <button
                  className="restore-button"
                  type="button"
                  aria-label={translateNow("interface.hidden.restore", {
                    name: record.displayName,
                  })}
                  disabled={busy || readOnly}
                  onClick={() => onRestore(record)}
                >
                  {translateNow("interface.HiddenDocuments.restore")}
                </button>
              ) : (
                <span />
              )}
            </article>
          );
        })}
        {records.length === 0 && hiddenFolders.length === 0 && (
          <div className="empty-state">
            <Icon name="hidden" />
            <strong>
              {translateNow("interface.HiddenDocuments.nothingIsHidden")}
            </strong>
            <span>
              {translateNow(
                "interface.HiddenDocuments.documentsYouHideAreListedHere",
              )}
            </span>
          </div>
        )}
      </div>
    </main>
  );
}
