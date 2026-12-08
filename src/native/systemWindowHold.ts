import { createContext, useContext } from "react";

/** Holds the vault's automatic lock while a system window or question this app opened covers
 * the page, as the vault does under a file picker (#676): the page is hidden under it, and that
 * must not lock the vault. The promise is the native call that opened it; the hold ends when it
 * settles, and a page still hidden then locks as usual.
 *
 * VaultApp provides its own `track`. Outside it (tests, a page with no vault) nothing is held. */
export type SystemWindowHold = <T>(opened: Promise<T>) => Promise<T>;

export const SystemWindowHoldContext = createContext<SystemWindowHold>(
  (opened) => opened,
);

export function useSystemWindowHold(): SystemWindowHold {
  return useContext(SystemWindowHoldContext);
}
