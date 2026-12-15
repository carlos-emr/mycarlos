import type { MessageKey } from "../../i18n";
import type { SendProblem, SentSummary } from "../../vault";

type Translate = (
  key: MessageKey,
  params?: Record<string, string | number>,
) => string;

/** After the message's time ran out, how long the screen waits before saying the clinic has not
 * answered (contract: "after `expires_at` plus a grace period"). */
export const NO_ANSWER_GRACE_MS = 24 * 60 * 60 * 1000;

/**
 * What the sent record says of one message (#282), in the contract's words and no others: never
 * "read", "seen" or "reviewed". The first line is the state; the others are what the app noted:
 * what the portal alone claims after the clinic collected it, an answer that did not verify, and
 * a clinic that never answered.
 */
export function sentWords(
  t: Translate,
  message: SentSummary,
  nowMs: number,
): string[] {
  const lines: string[] = [];
  if (message.status === "refused") {
    lines.push(
      t("interface.send.refused", { reason: message.reason ?? "none" }),
    );
  } else if (message.status === "cancelled") {
    lines.push(
      t("interface.send.cancelled", { reason: message.reason ?? "other" }),
    );
  } else {
    lines.push(t("interface.send.status", { status: message.status }));
  }
  if (message.portalSays) {
    lines.push(t("interface.send.portalSays", { status: message.portalSays }));
  }
  if (message.unverifiedAck) lines.push(t("interface.send.unverifiedAck"));
  if (
    message.status === "collected" &&
    nowMs > message.expiresAtMs + NO_ANSWER_GRACE_MS
  ) {
    lines.push(t("interface.send.noAnswer"));
  }
  return lines;
}

/** Why sending is not offered or did not happen, in plain words. */
export function problemWords(t: Translate, problem: SendProblem): string {
  return t("interface.send.problem", { problem });
}
