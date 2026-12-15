import { t as translateNow } from "../i18n";
import type { PatientProfile } from "../vault";

/** The name a person's top-level folder shows: with one person, "My records", as before; with
 * several, the person's name. The sidebar, the move and folder choices, the details and the
 * reader all name it through this, so they say the same (#713). */
export const personFolderName = (
  person: PatientProfile,
  people: PatientProfile[],
) =>
  people.length > 1 ? person.displayName : translateNow("sidebar.myRecords");

/** The same, for the person with this id; "My records" where it is none of them. */
export const topLevelName = (
  profileId: string | null | undefined,
  people: PatientProfile[],
) => {
  const person = people.find((candidate) => candidate.id === profileId);
  return person
    ? personFolderName(person, people)
    : translateNow("sidebar.myRecords");
};
