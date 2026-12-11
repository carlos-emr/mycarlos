import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
} from "react";
import { Icon, type IconName } from "../Icon";
import { useModalFocus } from "../useModalFocus";
import { useI18n } from "../i18n";

/** Seconds a left or right arrow key skips (the usual player behaviour). It has no button: the
 * buttons skip BIG_SKIP_SECONDS, which the J and L keys do too. */
export const SKIP_SECONDS = 5;
export const BIG_SKIP_SECONDS = 10;
const VOLUME_STEP = 0.1;

/** WebKit's video-only full screen call, which an iPhone's web view has instead of the element API. */
type WebkitVideo = HTMLVideoElement & {
  webkitEnterFullscreen?: () => void;
  webkitExitFullscreen?: () => void;
};

type RoutableVideo = HTMLVideoElement & {
  setSinkId?: (sinkId: string) => Promise<void>;
  sinkId?: string;
};

type SelectableOutputs = MediaDevices & {
  selectAudioOutput?: () => Promise<MediaDeviceInfo>;
};

type Action =
  | "playPause"
  | "back"
  | "forward"
  | "backBig"
  | "forwardBig"
  | "volumeUp"
  | "volumeDown"
  | "mute"
  | "start"
  | "end"
  | "fullscreen";

/** Minutes and seconds (`1:05`), with hours only when there are some (`1:02:05`). A length the
 * player does not know yet shows as `--:--`. */
export function clock(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "--:--";
  const whole = Math.floor(seconds);
  const hours = Math.floor(whole / 3600);
  const minutes = Math.floor((whole % 3600) / 60);
  const rest = String(whole % 60).padStart(2, "0");
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, "0")}:${rest}`
    : `${minutes}:${rest}`;
}

/** The keys and what they do (the buttons under the video do the same and say the key, except the
 * arrows' 5 s skip: those two have no button, and a line under the buttons says them). */
const ACTION_OF_KEY: Record<string, Action | undefined> = {
  " ": "playPause",
  k: "playPause",
  K: "playPause",
  ArrowLeft: "back",
  ArrowRight: "forward",
  j: "backBig",
  J: "backBig",
  l: "forwardBig",
  L: "forwardBig",
  ArrowUp: "volumeUp",
  ArrowDown: "volumeDown",
  m: "mute",
  M: "mute",
  f: "fullscreen",
  F: "fullscreen",
  Home: "start",
  End: "end",
};

/** The key a button shows beside its icon, from its `aria-keyshortcuts` value: the first key named,
 * a letter in capitals (as it is printed on the key), the arrows as arrows. */
function keyHint(shortcut: string): string {
  const key = shortcut.split(" ")[0];
  if (key === "ArrowUp") return "↑";
  if (key === "ArrowDown") return "↓";
  return key.length === 1 ? key.toUpperCase() : key;
}

/** The keys that work while the scrubber has the focus: the player's own, which a range input has no
 * use for. Its arrows, Home and End stay the scrubber's. */
const PLAYER_KEYS_ON_SCRUBBER = new Set([
  " ",
  "k",
  "K",
  "j",
  "J",
  "l",
  "L",
  "m",
  "M",
  "f",
  "F",
]);

/** A stored video, played from the vault's own address (#359). `url` is the
 * `mycarlos-video` address a token makes. It never plays by itself, never
 * repeats, and is torn down (its address dropped, so nothing more is asked of
 * the vault) when the viewer closes or the vault locks, which closes it.
 * `onPlaying` says whether it is playing now: the automatic lock waits only
 * while it is, not while it is paused or only buffering ahead. */
export function VideoViewer({
  name,
  url,
  onPlaying,
  onClose,
}: {
  name: string;
  url: string;
  onPlaying?: (playing: boolean) => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const [failed, setFailed] = useState(false);
  const [muted, setMuted] = useState(false);
  const [volume, setVolume] = useState(1);
  const [outputs, setOutputs] = useState<MediaDeviceInfo[]>([]);
  const [speakerId, setSpeakerId] = useState("");
  const [speakerError, setSpeakerError] = useState(false);
  // Whether the video is playing as the play button sees it: from the element's own play and
  // pause events, so the button's icon is never from counting its own presses.
  const [playing, setPlaying] = useState(false);
  // Where the video is and how long it is, from its own events: the scrubber and the two times
  // beside it draw from these. A length not known yet (or a stream without one) is NaN or Infinity,
  // and the scrubber is then off, with `--:--` for the end.
  const [time, setTime] = useState(0);
  const [length, setLength] = useState(Number.NaN);
  // The picture's own shape (width over height), known once its metadata has loaded: the frame is
  // sized by it on a computer (styles.css), so the picture, the controls and Close fit the window.
  // Before that, or for a file that says none, it is drawn 16:9.
  const [ratio, setRatio] = useState<number | null>(null);
  // Whether the frame is full screen now, and whether this web view can do it at all (the button is
  // not shown where it cannot).
  const [full, setFull] = useState(false);
  const [canFull, setCanFull] = useState(false);
  // A different video starts not playing, whatever the parent does with this component.
  useEffect(() => {
    setPlaying(false);
    setTime(0);
    setLength(Number.NaN);
    setRatio(null);
  }, [url]);
  const dialogRef = useRef<HTMLElement | null>(null);
  const frameRef = useRef<HTMLDivElement | null>(null);
  const closeRef = useRef<HTMLButtonElement | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const playingRef = useRef(false);
  // The player takes the first focus (its Space, arrow and J/L keys work at once, and its own
  // controls are one Tab away); Escape and the Close button still close the viewer.
  useModalFocus(true, dialogRef, onClose, videoRef);

  // Enumerating is a read only capability check: it never opens the microphone or prompts. A
  // browser's chooser is called only from the button press below. Older WebView2 runtimes can still
  // use outputs that were already authorized and are exposed by enumerateDevices.
  useEffect(() => {
    const video = videoRef.current as RoutableVideo | null;
    const devices = navigator.mediaDevices as SelectableOutputs | undefined;
    if (!video?.setSinkId || !devices?.enumerateDevices) return;
    let live = true;
    const refresh = () => {
      void devices
        .enumerateDevices()
        .then((all) => {
          if (!live) return;
          const found = all.filter(
            (device) =>
              device.kind === "audiooutput" &&
              device.deviceId !== "" &&
              device.deviceId !== "default" &&
              device.deviceId !== "communications",
          );
          setOutputs(found);
          const current = video.sinkId ?? "";
          setSpeakerId(
            current === "" ||
              found.some((device) => device.deviceId === current)
              ? current
              : "",
          );
        })
        .catch(() => {
          if (live) setOutputs([]);
        });
    };
    refresh();
    devices.addEventListener?.("devicechange", refresh);
    return () => {
      live = false;
      devices.removeEventListener?.("devicechange", refresh);
    };
  }, []);

  // The latest callback and address, read through refs: the library hands in a
  // new function on every render, and a teardown that depended on it would run
  // (and strip the address) at each one.
  const onPlayingRef = useRef(onPlaying);
  onPlayingRef.current = onPlaying;
  const urlRef = useRef(url);
  urlRef.current = url;

  // Full screen is the standard element API where there is one, and WebKit's own video-only call on
  // an iPhone's web view; with neither, there is no button and the F key does nothing.
  useEffect(() => {
    const video = videoRef.current as WebkitVideo | null;
    setCanFull(
      Boolean(document.fullscreenEnabled) ||
        typeof video?.webkitEnterFullscreen === "function",
    );
    const changed = () =>
      setFull(document.fullscreenElement === frameRef.current);
    document.addEventListener("fullscreenchange", changed);
    return () => document.removeEventListener("fullscreenchange", changed);
  }, []);

  const say = (playing: boolean) => {
    if (playingRef.current === playing) return;
    playingRef.current = playing;
    onPlayingRef.current?.(playing);
  };
  // Closed for any reason: no longer playing, and nothing left attached. It runs
  // once, when the viewer goes away. (React's development double mount runs it
  // too; the address is put back on the next mount, so the player is not left
  // blank.)
  useEffect(() => {
    const video = videoRef.current;
    if (video && !video.getAttribute("src"))
      video.setAttribute("src", urlRef.current);
    return () => {
      if (playingRef.current) {
        playingRef.current = false;
        onPlayingRef.current?.(false);
      }
      if (video) {
        video.pause();
        video.removeAttribute("src");
        video.load();
      }
    };
  }, []);

  // When the video cannot be played the bar and the slim row go away, with whichever control had the
  // focus: it would drop to the page behind the dialog. It goes to Close, the one control left (the
  // picture keeps it if it already had it).
  useEffect(() => {
    if (!failed) return;
    const dialog = dialogRef.current;
    if (dialog && !dialog.contains(document.activeElement))
      closeRef.current?.focus();
  }, [failed]);

  // A lock closes the viewer: nothing of the video stays on the screen. This runs as a layout cleanup,
  // before React removes the picture from the page, because a video that is no longer in the page can
  // no longer be asked to leave full screen. The frame leaves element full screen with its removal, but
  // an iPhone's video-only full screen is the system's own player and is asked to leave explicitly.
  useLayoutEffect(() => {
    const video = videoRef.current as WebkitVideo | null;
    return () => {
      try {
        if (document.fullscreenElement)
          void document.exitFullscreen().catch(() => undefined);
        video?.webkitExitFullscreen?.();
      } catch {
        // Not in full screen, or a web view without the call: nothing to leave.
      }
    };
  }, []);

  /** What a key or its button does to the video: the same function for both, so that they cannot
   * drift apart. */
  const act = (action: Action) => {
    const video = videoRef.current;
    if (!video) return;
    const skip = (seconds: number) => {
      const end = Number.isFinite(video.duration) ? video.duration : Infinity;
      video.currentTime = Math.min(
        Math.max(0, video.currentTime + seconds),
        end,
      );
    };
    switch (action) {
      case "playPause":
        if (video.paused) void video.play().catch(() => undefined);
        else video.pause();
        break;
      case "back":
        skip(-SKIP_SECONDS);
        break;
      case "forward":
        skip(SKIP_SECONDS);
        break;
      case "backBig":
        skip(-BIG_SKIP_SECONDS);
        break;
      case "forwardBig":
        skip(BIG_SKIP_SECONDS);
        break;
      case "volumeUp":
        video.volume = Math.min(1, video.volume + VOLUME_STEP);
        setVolume(video.volume);
        break;
      case "volumeDown":
        video.volume = Math.max(0, video.volume - VOLUME_STEP);
        setVolume(video.volume);
        break;
      case "mute":
        video.muted = !video.muted;
        break;
      case "start":
        video.currentTime = 0;
        break;
      case "end":
        if (Number.isFinite(video.duration)) video.currentTime = video.duration;
        break;
      case "fullscreen": {
        const frame = frameRef.current;
        // WebKit's own video-only full screen, where there is one. It throws until the video's
        // metadata has loaded: that is not "cannot" (the button stays, and works a moment later).
        const nativePlayer = (): boolean => {
          const legacy = video as WebkitVideo;
          if (typeof legacy.webkitEnterFullscreen !== "function") return false;
          try {
            legacy.webkitEnterFullscreen();
          } catch {
            // Before the metadata has loaded: pressed again once it has.
          }
          return true;
        };
        // A web view that says it can and then cannot (an Android web view without its host's
        // full-screen support refuses the request, and has no video-only call): the button goes away
        // rather than do nothing, and the focus stays in the player.
        const cannot = () => {
          if (nativePlayer()) return;
          setCanFull(false);
          video.focus({ preventScroll: true });
        };
        if (document.fullscreenElement)
          void document.exitFullscreen().catch(() => undefined);
        else if (frame?.requestFullscreen)
          void frame.requestFullscreen().catch(cannot);
        else if (!nativePlayer()) cannot();
        break;
      }
    }
  };

  const chooseSystemSpeaker = async () => {
    const video = videoRef.current as RoutableVideo | null;
    const devices = navigator.mediaDevices as SelectableOutputs | undefined;
    if (!video?.setSinkId || !devices?.selectAudioOutput) return;
    try {
      // This call stays directly in the user's click path; the browser owns the chooser and grant.
      const selected = await devices.selectAudioOutput();
      await video.setSinkId(selected.deviceId);
      setSpeakerId(selected.deviceId);
      setSpeakerError(false);
    } catch (error) {
      // Closing or declining the browser chooser is an ordinary cancel. A routing failure leaves
      // the current output in place and is announced without interrupting playback.
      const name = error instanceof DOMException ? error.name : "";
      if (name !== "NotAllowedError" && name !== "AbortError")
        setSpeakerError(true);
    }
  };

  const routeToSpeaker = async (sinkId: string) => {
    const video = videoRef.current as RoutableVideo | null;
    if (!video?.setSinkId) return;
    try {
      await video.setSinkId(sinkId);
      setSpeakerId(sinkId);
      setSpeakerError(false);
    } catch {
      setSpeakerError(true);
    }
  };

  // The shortcuts work wherever the focus is inside the player (the video, the play button or any
  // control), because this runs on the dialog, not on the video; nowhere else, and never while the
  // focus is in a text field (WCAG 2.1.4: they are single keys, scoped to the focused player).
  const key = (event: KeyboardEvent<HTMLElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const target = event.target as HTMLElement;
    // A text field keeps every key. The scrubber (a range input) keeps only the keys it uses itself
    // (the arrows, Home, End, Page Up and Down): Space and the letters are the player's, so they
    // still work after the scrubber was used.
    const onScrubber =
      target instanceof HTMLInputElement && target.type === "range";
    if (
      target.closest("input, textarea, select, [contenteditable]") &&
      !(onScrubber && PLAYER_KEYS_ON_SCRUBBER.has(event.key))
    )
      return;
    // A focused button keeps Space and Enter for its own action (one press, one action).
    if (
      (event.key === " " || event.key === "Enter") &&
      target.closest("button")
    )
      return;
    const action = ACTION_OF_KEY[event.key];
    if (!action) return;
    act(action);
    event.preventDefault();
    event.stopPropagation();
  };

  // Once playing, the keys must have somewhere to land: if the click on Play took the focus out of
  // the player (some web views do, for their own controls), it goes back to the video.
  const keepFocusInPlayer = () => {
    const dialog = dialogRef.current;
    const video = videoRef.current;
    if (dialog && video && !dialog.contains(document.activeElement))
      video.focus({ preventScroll: true });
  };

  type Control = {
    action: Action;
    icon: IconName;
    label: string;
    shortcut: string;
    /** Set only on a toggle that keeps one name: a screen reader says whether it is on. */
    pressed?: boolean;
  };
  // The buttons are icons only, in two rows that each stay one row on a phone: the player bar
  // (play or pause, where the video is, mute, full screen) and a slim row under it (skip, jump,
  // volume). The icon is drawing only (aria-hidden); the label, which names the key, is the button's
  // accessible name and its tooltip (`title`). Play/Pause is a toggle with one name and `aria-pressed`
  // (pressed = playing), its icon the action (Play while paused, Pause while playing). Mute names its
  // action (Mute, then Unmute) and its icon shows the state, as players do: a speaker with sound
  // while it is on, a struck-through one while it is muted.
  const playPause: Control = {
    action: "playPause",
    icon: playing ? "pause" : "play",
    label: t("interface.VideoViewer.playPause"),
    shortcut: "k Space",
    pressed: playing,
  };
  const mute: Control = {
    action: "mute",
    icon: muted ? "volume-off" : "volume",
    label: t(
      muted ? "interface.VideoViewer.unmute" : "interface.VideoViewer.mute",
    ),
    shortcut: "m",
  };
  const fullscreen: Control = {
    action: "fullscreen",
    icon: "fullscreen",
    label: t("interface.VideoViewer.fullscreen"),
    shortcut: "f",
    pressed: full,
  };
  const slim: Control[] = [
    {
      action: "backBig",
      icon: "rewind",
      label: t("interface.VideoViewer.backBig", { seconds: BIG_SKIP_SECONDS }),
      shortcut: "j",
    },
    {
      action: "forwardBig",
      icon: "fast-forward",
      label: t("interface.VideoViewer.forwardBig", {
        seconds: BIG_SKIP_SECONDS,
      }),
      shortcut: "l",
    },
    {
      action: "start",
      icon: "skip-start",
      label: t("interface.VideoViewer.start"),
      shortcut: "Home",
    },
    {
      action: "end",
      icon: "skip-end",
      label: t("interface.VideoViewer.end"),
      shortcut: "End",
    },
    {
      action: "volumeDown",
      icon: "volume-down",
      label: t("interface.VideoViewer.volumeDown"),
      shortcut: "ArrowDown",
    },
    {
      action: "volumeUp",
      icon: "volume-up",
      label: t("interface.VideoViewer.volumeUp"),
      shortcut: "ArrowUp",
    },
  ];
  const iconButton = ({ action, icon, label, shortcut, pressed }: Control) => (
    <button
      key={action}
      className="button video-icon"
      type="button"
      title={label}
      aria-label={label}
      aria-keyshortcuts={shortcut}
      aria-pressed={pressed}
      onClick={() => act(action)}
    >
      <Icon name={icon} />
      {/* The key, shown for a sighted keyboard user, who gets no tooltip until they hover. It is
          drawing only: the accessible name already says the key. Hidden on a phone, which has no
          keyboard, and in a window too narrow for it (styles.css). */}
      <span className="video-key" aria-hidden="true">
        ({keyHint(shortcut)})
      </span>
    </button>
  );
  const known = Number.isFinite(length);
  const scrubTo = (position: number) => {
    const video = videoRef.current;
    if (!video || !known) return;
    video.currentTime = Math.min(Math.max(0, position), length);
    setTime(video.currentTime);
  };
  const scrubByKey = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    let seconds: number;
    switch (event.key) {
      case "ArrowLeft":
      case "ArrowDown":
        seconds = -1;
        break;
      case "ArrowRight":
      case "ArrowUp":
        seconds = 1;
        break;
      default:
        return;
    }
    // Keep the one-second arrow increment on a scrubber that accepts exact media times.
    event.preventDefault();
    scrubTo(event.currentTarget.valueAsNumber + seconds);
  };

  return (
    <div className="dialog-backdrop" role="presentation" onMouseDown={onClose}>
      <section
        ref={dialogRef}
        className="record-dialog photo-viewer video-viewer"
        role="dialog"
        aria-modal="true"
        aria-labelledby="video-viewer-title"
        // A press on the title, the padding or the hint, which nothing takes the focus on, puts it on
        // the dialog itself (not a tab stop): without this it drops to the page behind, outside the
        // dialog, and the player's keys stop working until a control is focused again.
        tabIndex={-1}
        onMouseDown={(event) => event.stopPropagation()}
        // In the capture phase, so that the player's own controls do not also
        // act on a key this has already handled (a double skip).
        onKeyDownCapture={key}
      >
        <header className="dialog-head">
          <div>
            <span className="eyebrow">{t("interface.VideoViewer.video")}</span>
            <h2 id="video-viewer-title">{name}</h2>
          </div>
        </header>
        <div
          className="video-frame"
          ref={frameRef}
          style={
            ratio
              ? ({ "--video-ratio": String(ratio) } as CSSProperties)
              : undefined
          }
        >
          {/* No autoplay and no loop. The player has no controls of its own: the bar under the
              picture is the player's, and the keys work from the dialog as well. A press on the
              picture plays or pauses, as on every player. */}
          <video
            ref={videoRef}
            className="video-player"
            src={url}
            preload="metadata"
            playsInline
            // Without the player's own controls the picture is not focusable by itself; it takes
            // the first focus, so the keys work at once (Space, the arrows, J and L).
            tabIndex={0}
            aria-label={t("interface.VideoViewer.player", { name })}
            onClick={() => {
              keepFocusInPlayer();
              act("playPause");
            }}
            onTimeUpdate={(event) => setTime(event.currentTarget.currentTime)}
            onSeeking={(event) => setTime(event.currentTarget.currentTime)}
            onSeeked={(event) => setTime(event.currentTarget.currentTime)}
            onLoadedMetadata={(event) => {
              const element = event.currentTarget;
              setLength(element.duration);
              setTime(element.currentTime);
              // A file with no picture (or a made-up element) says 0 by 0: it keeps 16:9.
              if (element.videoWidth > 0 && element.videoHeight > 0)
                setRatio(element.videoWidth / element.videoHeight);
            }}
            onDurationChange={(event) =>
              setLength(event.currentTarget.duration)
            }
            onVolumeChange={(event) => {
              setMuted(event.currentTarget.muted);
              setVolume(event.currentTarget.volume);
            }}
            onPlay={(event) => {
              setTime(event.currentTarget.currentTime);
              setPlaying(true);
              keepFocusInPlayer();
            }}
            onPlaying={() => say(true)}
            onPause={() => {
              setPlaying(false);
              say(false);
            }}
            onEnded={(event) => {
              const duration = event.currentTarget.duration;
              if (Number.isFinite(duration)) {
                setLength(duration);
                setTime(duration);
              }
              setPlaying(false);
              say(false);
            }}
            // Waiting for data is not playing; `playing` says so again when it
            // goes on. (Not `stalled`: it can fire while the video still plays
            // from what it has buffered.)
            onWaiting={() => say(false)}
            onError={() => {
              say(false);
              setFailed(true);
            }}
          />
          {!failed && (
            // The player bar: play or pause, how far in, the scrubber, how long, mute, full
            // screen. It is inside the frame so that it stays with the picture in full screen.
            <div
              className="video-bar"
              role="group"
              aria-label={t("interface.VideoViewer.controls")}
            >
              {iconButton(playPause)}
              <span className="video-time" aria-hidden="true">
                {clock(time)}
              </span>
              <input
                className="video-scrub"
                type="range"
                min={0}
                max={known ? length : 0}
                step="any"
                value={known ? Math.min(time, length) : 0}
                disabled={!known}
                aria-label={t("interface.VideoViewer.position")}
                aria-valuetext={t("interface.VideoViewer.positionText", {
                  now: clock(time),
                  total: clock(length),
                })}
                onKeyDown={scrubByKey}
                onChange={(event) => scrubTo(event.currentTarget.valueAsNumber)}
              />
              <span className="video-time video-time-total" aria-hidden="true">
                {clock(length)}
              </span>
              {iconButton(mute)}
              {canFull && iconButton(fullscreen)}
            </div>
          )}
        </div>
        {failed ? (
          <p className="camera-failure" role="alert">
            {t("interface.VideoViewer.thisVideoCouldNotBePlayed")}
          </p>
        ) : (
          // The keys, as buttons that say their key: each does what its key does.
          <>
            <div
              className="video-slim"
              role="group"
              aria-label={t("interface.VideoViewer.moreControls")}
            >
              <label className="video-volume video-volume-wide">
                <span className="sr-only">
                  {t("interface.VideoViewer.volume")}
                </span>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.01}
                  value={volume}
                  aria-label={t("interface.VideoViewer.volume")}
                  aria-valuetext={`${Math.round(volume * 100)}%`}
                  onChange={(event) => {
                    const video = videoRef.current;
                    if (!video) return;
                    video.volume = Number(event.currentTarget.value);
                    setVolume(video.volume);
                  }}
                />
              </label>
              {slim.map(iconButton)}
            </div>
            <div className="video-volume-compact">
              <label className="video-volume">
                <span className="sr-only">
                  {t("interface.VideoViewer.volume")}
                </span>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.01}
                  value={volume}
                  aria-label={t("interface.VideoViewer.volume")}
                  aria-valuetext={`${Math.round(volume * 100)}%`}
                  onChange={(event) => {
                    const video = videoRef.current;
                    if (!video) return;
                    video.volume = Number(event.currentTarget.value);
                    setVolume(video.volume);
                  }}
                />
              </label>
            </div>
            {typeof (videoRef.current as RoutableVideo | null)?.setSinkId ===
              "function" &&
              (typeof (navigator.mediaDevices as SelectableOutputs | undefined)
                ?.selectAudioOutput === "function" ||
                outputs.length > 0) && (
                <div
                  className="video-output-row"
                  role="group"
                  aria-label={t("interface.VideoViewer.chooseSpeaker")}
                >
                  {typeof (
                    navigator.mediaDevices as SelectableOutputs | undefined
                  )?.selectAudioOutput === "function" ? (
                    <button
                      className="video-speaker-choice"
                      type="button"
                      onClick={() => void chooseSystemSpeaker()}
                    >
                      {t("interface.VideoViewer.chooseSpeaker")}
                    </button>
                  ) : (
                    <label className="video-speaker-choice">
                      <span>{t("interface.VideoViewer.chooseSpeaker")}</span>
                      <select
                        aria-label={t("interface.VideoViewer.chooseSpeaker")}
                        value={speakerId}
                        onChange={(event) =>
                          void routeToSpeaker(event.currentTarget.value)
                        }
                      >
                        <option value="">
                          {t("interface.RecordDialog.systemDefaultDevice")}
                        </option>
                        {outputs.map((device, index) => (
                          <option key={device.deviceId} value={device.deviceId}>
                            {device.label ||
                              t("interface.RecordDialog.unnamedSpeaker", {
                                number: index + 1,
                              })}
                          </option>
                        ))}
                      </select>
                    </label>
                  )}
                  {speakerError && (
                    <span role="status" className="video-speaker-error">
                      {t("interface.VideoViewer.speakerUnavailable")}
                    </span>
                  )}
                </div>
              )}
            {/* The arrow keys skip too, but have no button: this says so. */}
            <p className="video-key-hint">
              {t("interface.VideoViewer.arrowKeys", {
                seconds: SKIP_SECONDS,
              })}
            </p>
          </>
        )}
        <footer className="dialog-actions">
          <button
            ref={closeRef}
            className="button primary"
            type="button"
            onClick={onClose}
          >
            {t("photo.close")}
          </button>
        </footer>
      </section>
    </div>
  );
}
