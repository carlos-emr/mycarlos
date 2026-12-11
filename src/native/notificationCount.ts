/**
 * What the Notifications bell counts: the things that wait for the patient.
 *
 * - **Needs you**: each reminder the library used to show at the top of the records (the person
 *   details to add, the backup to make, the recovery key to set up) counts once.
 * - **New from your clinic**: each document that is new on this device counts once, so the bell
 *   agrees with the "{N} new from your clinic" line and with the New tags.
 *
 * Nothing here is a name or a document title: only numbers, so the bell is safe on a screen that
 * others can see.
 */
export interface WaitingThings {
  /** The person-details reminder is showing. */
  detailsReminder: boolean;
  /** The backup reminder is showing. */
  backupReminder: boolean;
  /** The vault has no recovery key yet (and can be changed). */
  recoveryKeyMissing: boolean;
  /** Clinic documents that are new on this device. */
  newDocuments: number;
}

/** How many reminders need the patient (not counting new documents). */
export function needsYouCount(waiting: WaitingThings): number {
  return (
    Number(waiting.detailsReminder) +
    Number(waiting.backupReminder) +
    Number(waiting.recoveryKeyMissing)
  );
}

/** The number on the bell: reminders plus new documents, never negative. */
export function notificationCount(waiting: WaitingThings): number {
  return needsYouCount(waiting) + Math.max(0, waiting.newDocuments);
}
