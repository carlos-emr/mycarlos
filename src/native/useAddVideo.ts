import { useCallback, useEffect, useRef, useState } from "react";
import {
  vaultErrorMessage,
  type VaultBridge,
  type VideoImportProgress,
  type VideoRefusal,
} from "../vault";

/** The part of the bridge adding a video uses. */
export type AddVideoBridge = Pick<
  VaultBridge,
  | "pickImportVideo"
  | "importPickedVideo"
  | "videoImportProgress"
  | "videoImportCancel"
>;

/** How the last import ended. */
export type AddVideoOutcome =
  | { kind: "added" | "duplicate" | "cancelled" }
  | { kind: "refused"; reason: VideoRefusal }
  | { kind: "failed"; text: string };

/** What the screens use: the state of the one import, and its two actions. */
export interface AddVideoApi {
  /** The bridge can add a video. */
  canAdd: boolean;
  /** Picks a video and adds it to the person's records, in these folders. */
  start(profileId: string, folderIds: string[]): Promise<void>;
  /** Adds a video the Add menu's "Import a file" already picked (it was the whole pick), with the same progress, Cancel
   * and answer as `start`. */
  addPicked(
    pickId: string,
    profileId: string,
    folderIds: string[],
  ): Promise<void>;
  /** Stops the import at its next read; nothing is stored. */
  cancel(): void;
  /** Forgets everything: the vault locked, so what an import left (a "locked" failure, a stale
   * "added") must not show after the next unlock. An import still running is let go: whatever it
   * ends with is ignored. */
  reset(): void;
  working: boolean;
  cancelling: boolean;
  progress: VideoImportProgress | null;
  outcome: AddVideoOutcome | null;
}

/** How often the progress is asked while a video is being added. */
const POLL_MS = 400;

/** Whether this bridge can add a video (an older bridge, and a fake, may not). */
export function canAddVideo(bridge: Partial<AddVideoBridge>): boolean {
  return (
    typeof bridge.pickImportVideo === "function" &&
    typeof bridge.importPickedVideo === "function"
  );
}

/**
 * Whether the library's import takes a video too (one picker for PDFs, pictures and videos): where
 * a video can be added at all (never on an iPhone) and the bridge has that picker. The Add menu's
 * label and the dropped-file notice say what it takes from this.
 */
export function importCanTakeVideo(
  platform: string | null | undefined,
  addVideo: { canAdd: boolean } | undefined,
  bridge: { pickImportAny?: unknown },
): boolean {
  return (
    platform !== "ios" &&
    Boolean(addVideo?.canAdd) &&
    typeof bridge.pickImportAny === "function"
  );
}

/**
 * The state of adding a video, kept by whoever calls this hook: put it ABOVE the screens (VaultApp
 * does), so that leaving the library mid-import keeps the progress, the Cancel and the answer, and
 * `onAdded` still fires when the video is in. Nothing here cancels on unmount: the vault's own lock
 * stops an import.
 */
export function useAddVideo({
  bridge,
  onAdded,
}: {
  bridge: Partial<AddVideoBridge>;
  onAdded?: (recordId: string) => void;
}): AddVideoApi {
  const [working, setWorking] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [progress, setProgress] = useState<VideoImportProgress | null>(null);
  const [outcome, setOutcome] = useState<AddVideoOutcome | null>(null);
  const mounted = useRef(true);
  const running = useRef(false);
  const pendingCancel = useRef(false);
  const activePick = useRef<string | null>(null);
  const timer = useRef<ReturnType<typeof setInterval> | null>(null);
  // Counts resets: an import that began before one never touches what came after it.
  const epoch = useRef(0);
  // The latest bridge and callback, read when they are needed (a render in between must not
  // restart the work).
  const bridgeRef = useRef(bridge);
  const addedRef = useRef(onAdded);
  bridgeRef.current = bridge;
  addedRef.current = onAdded;

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      if (timer.current) clearInterval(timer.current);
    };
  }, []);

  const stopPolling = () => {
    if (timer.current) clearInterval(timer.current);
    timer.current = null;
  };

  // `chosen` is a pick the Add menu's "Import a file" already made (a video in its combined picker); without it the video
  // picker opens.
  const begin = useCallback(
    async (profileId: string, folderIds: string[], chosen?: string) => {
      const current = bridgeRef.current;
      if (
        running.current ||
        (!chosen && !current.pickImportVideo) ||
        !current.importPickedVideo
      )
        return;
      running.current = true;
      pendingCancel.current = false;
      activePick.current = null;
      const mine = epoch.current;
      const mineStill = () => mounted.current && epoch.current === mine;
      setOutcome(null);
      setCancelling(false);
      setProgress(null);
      setWorking(true);
      try {
        const pickId =
          chosen ?? (await current.pickImportVideo!(profileId, folderIds));
        // A lock while the picker was open: this pick belongs to the session that ended.
        if (epoch.current !== mine) return;
        if (pendingCancel.current) {
          if (mounted.current) setOutcome({ kind: "cancelled" });
          return;
        }
        if (!pickId) return;
        activePick.current = pickId;
        if (current.videoImportProgress && epoch.current === mine) {
          timer.current = setInterval(() => {
            void bridgeRef.current
              .videoImportProgress?.()
              .then((now) => {
                if (mineStill()) setProgress(now);
              })
              .catch(() => undefined);
          }, POLL_MS);
        }
        const result = await current.importPickedVideo(
          pickId,
          profileId,
          folderIds,
        );
        if (epoch.current !== mine) return;
        if (result.result === "imported") {
          // Even if the screen that started it is gone: the library shows the video.
          addedRef.current?.(result.recordId);
          if (mounted.current) setOutcome({ kind: "added" });
        } else if (mounted.current) {
          setOutcome(
            result.result === "refused"
              ? { kind: "refused", reason: result.reason }
              : { kind: result.result },
          );
        }
      } catch (error) {
        if (mineStill())
          setOutcome({ kind: "failed", text: vaultErrorMessage(error) });
      } finally {
        // A reset already cleared everything (and may have started another import): not this one's.
        if (epoch.current === mine) {
          stopPolling();
          activePick.current = null;
          running.current = false;
          if (mounted.current) {
            setWorking(false);
            setCancelling(false);
            setProgress(null);
          }
        }
      }
    },
    [],
  );
  const start = useCallback(
    (profileId: string, folderIds: string[]) => begin(profileId, folderIds),
    [begin],
  );
  const addPicked = useCallback(
    (pickId: string, profileId: string, folderIds: string[]) =>
      begin(profileId, folderIds, pickId),
    [begin],
  );

  const reset = useCallback(() => {
    epoch.current += 1;
    stopPolling();
    running.current = false;
    setWorking(false);
    setCancelling(false);
    setProgress(null);
    setOutcome(null);
  }, []);

  const cancel = useCallback(() => {
    if (!running.current) return;
    pendingCancel.current = true;
    setCancelling(true);
    const pick = activePick.current;
    if (pick)
      void bridgeRef.current.videoImportCancel?.(pick).catch(() => undefined);
  }, []);

  return {
    canAdd: canAddVideo(bridge),
    start,
    addPicked,
    cancel,
    reset,
    working,
    cancelling,
    progress,
    outcome,
  };
}
