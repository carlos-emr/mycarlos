import { useI18n } from "../i18n";
import type { VaultRecord } from "../vault";
import { RecordSource } from "./RecordSource";
import { formatBytes, recordKind } from "./recordPresentation";

/** Read-only document facts. The library can also show the clinic's patient words for filing. */
export function RecordMetadata({
  record,
  placeLabel,
  showClinicPatient = false,
  className = "",
}: {
  record: VaultRecord;
  placeLabel?: string;
  showClinicPatient?: boolean;
  className?: string;
}) {
  const { t } = useI18n();
  return (
    <dl className={`record-metadata ${className}`.trim()}>
      <div>
        <dt>{t("interface.RecordDetails.kind")}</dt>
        <dd>{recordKind(record.displayName).label}</dd>
      </div>
      <div className="native-source-row">
        <dt>{t("library.column.source")}</dt>
        <dd>
          <RecordSource record={record} />
        </dd>
      </div>
      {record.portalHost && (
        <div className="native-portal-row">
          <dt>{t("library.portalAddress")}</dt>
          {/* The whole address, wrapping where it must (#707): a shortened one could hide the
              letters that tell a look-alike portal apart. */}
          <dd className="record-portal-address">{record.portalHost}</dd>
        </div>
      )}
      {showClinicPatient && record.clinicPatient && (
        <div>
          <dt>{t("fileUnder.fromClinic")}</dt>
          <dd>
            {t("fileUnder.words", {
              name: record.clinicPatient.name,
              date: record.clinicPatient.birthDate,
            })}
          </dd>
        </div>
      )}
      <div>
        <dt>{t("library.column.added")}</dt>
        <dd>{new Date(record.importedAtMs).toLocaleString()}</dd>
      </div>
      {record.clinicServiceDate !== undefined && (
        <div>
          <dt>{t("portal.serviceDateLabel")}</dt>
          <dd>{record.clinicServiceDate || t("portal.dateNotRecorded")}</dd>
        </div>
      )}
      <div>
        <dt>{t("interface.RecordDetails.file")}</dt>
        <dd>{formatBytes(record.plaintextSize)}</dd>
      </div>
      {placeLabel && (
        <div>
          <dt>{t("interface.RecordDetails.folder")}</dt>
          <dd>{placeLabel}</dd>
        </div>
      )}
    </dl>
  );
}
