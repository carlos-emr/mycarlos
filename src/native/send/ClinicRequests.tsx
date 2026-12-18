import { useCallback, useEffect, useId, useRef, useState } from "react";
import { formatDate, useI18n } from "../../i18n";
import {
  vaultErrorMessage,
  type ClinicSend,
  type RequestCard,
  type SendablePdf,
  type SendReply,
  type SentList,
  type VaultBridge,
} from "../../vault";
import { formatBytes } from "../recordPresentation";
import { problemWords, sentWords } from "./sendWords";

type Step =
  | { kind: "list" }
  | { kind: "pick"; clinic: ClinicSend; request: RequestCard }
  | {
      kind: "review";
      clinic: ClinicSend;
      request: RequestCard;
      file: SendablePdf;
    };

/**
 * Requests from a clinic and what the patient sent (#282, slice 1): the clinic-signed request
 * cards, one PDF the patient added themselves picked for an answer, a review with the fixed
 * emergency notice, Send, and the sent record in the contract's words.
 *
 * - **Dark until the clinic offers it.** Nothing is shown while no linked clinic offers sending
 *   (its portal answers that it does not, the default) and nothing was ever sent: no heading, no
 *   empty state.
 * - **Only verified words.** A request that does not open on this device or verify against the
 *   clinic's pinned keys is never shown; the card says how many were left out.
 * - **The page never holds a file, a key or a portal answer**: it sees ids, names and sizes, and
 *   the native side reads, seals and sends.
 * - **Buttons, not menus**, and each step moves the focus to its own heading.
 */
export function ClinicRequests({
  bridge,
  linked,
  readOnly = false,
  busy = false,
}: {
  bridge: VaultBridge;
  /** Whether a clinic has approved this device: without one, no portal is asked anything. */
  linked: boolean;
  readOnly?: boolean;
  busy?: boolean;
}) {
  const { t, locale } = useI18n();
  const headingId = useId();
  const stepHeading = useRef<HTMLHeadingElement | null>(null);
  const panelHeading = useRef<HTMLHeadingElement | null>(null);
  const [clinics, setClinics] = useState<ClinicSend[] | null>(null);
  const [sent, setSent] = useState<SentList | null>(null);
  const [pdfs, setPdfs] = useState<SendablePdf[] | null>(null);
  const [step, setStep] = useState<Step>({ kind: "list" });
  const [sending, setSending] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [resumable, setResumable] = useState<string | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const alive = useRef(true);
  useEffect(
    () => () => {
      alive.current = false;
    },
    [],
  );

  const load = useCallback(async () => {
    if (!linked || !bridge.sendClinics || !bridge.sentMessages) return;
    const [nextClinics, nextSent] = await Promise.allSettled([
      bridge.sendClinics(),
      bridge.sentMessages(),
    ]);
    if (!alive.current) return;
    setNowMs(Date.now());
    if (nextClinics.status === "fulfilled") setClinics(nextClinics.value);
    if (nextSent.status === "fulfilled") setSent(nextSent.value);
  }, [bridge, linked]);

  useEffect(() => {
    void load();
  }, [load]);

  const go = (next: Step) => {
    setStep(next);
    // After the step has drawn, its heading is where the patient is (the panel's own heading
    // for the list).
    window.requestAnimationFrame(() =>
      (next.kind === "list" ? panelHeading : stepHeading).current?.focus(),
    );
  };

  if (!linked || !bridge.sendClinics || !bridge.sentMessages) return null;
  const offering = (clinics ?? []).filter(
    (clinic) => clinic.problem !== "notOffered",
  );
  const messages = sent?.messages ?? [];
  if (offering.length === 0 && messages.length === 0 && !notice) return null;

  const disabled = busy || readOnly || sending;

  const pick = async (clinic: ClinicSend, request: RequestCard) => {
    setNotice(null);
    setResumable(null);
    try {
      const list = (await bridge.sendablePdfs?.()) ?? [];
      if (!alive.current) return;
      setPdfs(list);
      go({ kind: "pick", clinic, request });
    } catch (error) {
      setNotice(vaultErrorMessage(error));
    }
  };

  const finish = (reply: SendReply) => {
    if (reply.problem === null) {
      setNotice(t("interface.send.sent"));
    } else {
      setNotice(problemWords(t, reply.problem));
    }
    setResumable(
      reply.problem === "unreachable" && reply.status === "sending"
        ? reply.messageId
        : null,
    );
    go({ kind: "list" });
    void load();
  };

  const send = async (step: Extract<Step, { kind: "review" }>) => {
    if (!bridge.sendToClinic) return;
    setSending(true);
    setNotice(null);
    try {
      const reply = await bridge.sendToClinic(
        step.clinic.linkId,
        step.request.requestRef,
        step.file.recordId,
      );
      if (alive.current) finish(reply);
    } catch (error) {
      if (alive.current) {
        setNotice(vaultErrorMessage(error));
        go({ kind: "list" });
      }
    } finally {
      if (alive.current) setSending(false);
    }
  };

  const resume = async (messageId: string) => {
    if (!bridge.resumeSend) return;
    setSending(true);
    setNotice(null);
    try {
      const reply = await bridge.resumeSend(messageId);
      if (alive.current) finish(reply);
    } catch (error) {
      if (alive.current) setNotice(vaultErrorMessage(error));
    } finally {
      if (alive.current) setSending(false);
    }
  };

  const date = (ms: number) => formatDate(ms, { dateStyle: "medium" }, locale);

  return (
    <section className="send-panel" aria-labelledby={headingId}>
      <h2 id={headingId} ref={panelHeading} tabIndex={-1}>
        {t("interface.send.heading")}
      </h2>
      <p role="status" className="send-notice">
        {sending ? t("interface.send.sending") : (notice ?? "")}
      </p>
      {resumable && !sending && (
        <button
          type="button"
          className="button"
          disabled={disabled}
          onClick={() => void resume(resumable)}
        >
          {t("interface.send.tryAgain")}
        </button>
      )}

      {step.kind === "list" && (
        <>
          {offering.map((clinic) => (
            <div className="send-clinic" key={clinic.linkId}>
              <h3>{clinic.clinicName}</h3>
              {clinic.problem && (
                <p className="send-problem">
                  {problemWords(t, clinic.problem)}
                </p>
              )}
              {clinic.unreadable > 0 && (
                <p className="send-problem">
                  {t("interface.send.unreadable", { count: clinic.unreadable })}
                </p>
              )}
              <ul className="send-requests">
                {clinic.requests.map((request) => (
                  <li className="send-card" key={request.requestRef}>
                    <p className="send-card-asks">
                      {t("interface.send.asks", { provider: request.provider })}
                    </p>
                    <p className="send-card-need">{request.need}</p>
                    <p>{t("interface.send.why", { why: request.why })}</p>
                    {request.open ? (
                      <>
                        <p>
                          {t("interface.send.until", {
                            date: date(request.expiresAtMs),
                          })}
                        </p>
                        <p>
                          {t("interface.send.oneFile", {
                            size: formatBytes(request.maxBytes),
                          })}
                        </p>
                        <button
                          type="button"
                          className="button primary"
                          disabled={disabled}
                          aria-label={t("interface.send.sendFileNamed", {
                            need: request.need,
                          })}
                          onClick={() => void pick(clinic, request)}
                        >
                          {t("interface.send.sendFile")}
                        </button>
                      </>
                    ) : (
                      <p className="send-problem">
                        {t("interface.send.closed")}
                      </p>
                    )}
                  </li>
                ))}
              </ul>
            </div>
          ))}
          {messages.length > 0 && (
            <div className="send-sent">
              <h3>{t("interface.send.sentHeading")}</h3>
              <ul>
                {messages.map((message) => (
                  <li className="send-sent-item" key={message.messageId}>
                    <p className="send-sent-file">
                      {message.files.map((file) => file.name).join(", ")}
                      {message.clinicName ? ` · ${message.clinicName}` : ""}
                      {` · ${date(message.queuedAtMs)}`}
                    </p>
                    {sentWords(t, message, nowMs).map((line) => (
                      <p key={line}>{line}</p>
                    ))}
                  </li>
                ))}
              </ul>
              {sent && sent.pruned > 0 && (
                <p>{t("interface.send.pruned", { count: sent.pruned })}</p>
              )}
            </div>
          )}
          <button
            type="button"
            className="button"
            disabled={busy || sending}
            onClick={() => void load()}
          >
            {t("interface.send.checkAgain")}
          </button>
        </>
      )}

      {step.kind === "pick" && (
        <div className="send-step">
          <h3 ref={stepHeading} tabIndex={-1}>
            {t("interface.send.pickHeading")}
          </h3>
          <p className="send-card-need">{step.request.need}</p>
          {pdfs && pdfs.length === 0 && <p>{t("interface.send.pickNone")}</p>}
          <ul className="send-files">
            {(pdfs ?? []).map((file) => {
              const tooLarge = file.size > step.request.maxBytes;
              return (
                <li key={file.recordId}>
                  <button
                    type="button"
                    className="button send-file"
                    disabled={disabled || tooLarge}
                    onClick={() =>
                      go({
                        kind: "review",
                        clinic: step.clinic,
                        request: step.request,
                        file,
                      })
                    }
                  >
                    <span className="send-file-name">{file.name}</span>
                    <span>
                      {formatBytes(file.size)}
                      {tooLarge ? ` · ${t("interface.send.pickTooLarge")}` : ""}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
          <button
            type="button"
            className="button"
            onClick={() => go({ kind: "list" })}
          >
            {t("interface.send.back")}
          </button>
        </div>
      )}

      {step.kind === "review" && (
        <div className="send-step">
          <h3 ref={stepHeading} tabIndex={-1}>
            {t("interface.send.reviewHeading")}
          </h3>
          <ul className="send-review">
            <li>
              {t("interface.send.to", { clinic: step.clinic.clinicName })}
            </li>
            <li>
              {t("interface.send.askedBy", { provider: step.request.provider })}
            </li>
            <li>{t("interface.send.file", { name: step.file.name })}</li>
            <li>{t("interface.send.fileType")}</li>
            <li>
              {t("interface.send.fileSize", {
                size: formatBytes(step.file.size),
              })}
            </li>
          </ul>
          <p className="send-emergency" role="note">
            {t("interface.send.emergency")}
          </p>
          <div className="send-actions">
            <button
              type="button"
              className="button primary"
              disabled={disabled}
              onClick={() => void send(step)}
            >
              {t("interface.send.send")}
            </button>
            <button
              type="button"
              className="button"
              disabled={sending}
              onClick={() =>
                go({ kind: "pick", clinic: step.clinic, request: step.request })
              }
            >
              {t("interface.send.back")}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
