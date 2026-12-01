/** The microphone test of the video recorder: a short clip from the microphone the preview already
 * has open (so it is the one chosen in the list, with the permission already given), played back
 * once, so the patient hears what the microphone picks up.
 *
 * MEMORY ONLY. The clip stays in memory from capture through playback. Nothing is
 * written to the vault or the disk, nothing is sent, nothing goes to a log or the history, and
 * everything is dropped (the pieces emptied, the playback disconnected, the audio context closed) when the
 * playback ends, when the patient stops it, on an error, and when the dialog closes or a real
 * recording begins (the caller stops the test then). It never stops a track of the stream: the
 * preview and a later recording keep them.
 *
 * UNVERIFIED ON PHONES. Playback goes through Web Audio (`decodeAudioData`, then a buffer source),
 * because the installed app's media policy refuses a `blob:` audio source. It runs in Chromium
 * (Playwright) in CI. Check it on the Android and iPhone builds: whether the web view starts the
 * output after the click (`resume()`), and whether Safari can decode the type `MediaRecorder` gives
 * it. A device that cannot ends the test as "did not work", never as silence. */

/** About three seconds of sound is enough to hear the microphone and short enough to repeat. */
export const MICROPHONE_TEST_MS = 3000;

/** How long the clip waits, once decoded, for the output the click asked for to start. */
export const MICROPHONE_RESUME_WAIT_MS = 1000;

/**
 * The clip is encoded at a high bitrate, so that what comes back is the microphone and not the
 * encoder: 192 kbps Opus (Opus always runs at 48 kHz) is transparent for a voice, far above the
 * 32 to 64 kbps a speech clip needs. A recorder's default, or the 96 kbps AAC of the real
 * recording, would hide or add to what the patient is trying to judge. The sample rate is the
 * capture's (`CAPTURE_SAMPLE_RATE` in mediaDevices.ts asks the microphone for 48 kHz), not an
 * option of the recorder.
 */
export const MICROPHONE_TEST_BITS_PER_SECOND = 192_000;

export type MicrophoneTestPhase = "recording" | "playing";

export interface MicrophoneTest {
  /** Ends the test now, wherever it is, and drops the clip. Safe to call again. */
  stop: () => void;
  /** The rate the microphone really captures at, in hertz, as its track reports it (a headset in
   * call mode, for one, gives 16 000 or 8 000), or `undefined` when the track does not say. */
  captureRate: number | undefined;
}

/** The first type this device records for sound only; none named lets the device choose. */
function soundOnlyType(): string | undefined {
  const supported = (type: string) =>
    typeof MediaRecorder.isTypeSupported === "function" &&
    MediaRecorder.isTypeSupported(type);
  return ["audio/webm;codecs=opus", "audio/ogg;codecs=opus", "audio/mp4"].find(
    supported,
  );
}

/**
 * Playing the clip on a chosen output by the app itself, where the web view cannot route Web Audio
 * (WKWebView on a Mac has no `AudioContext.setSinkId`). The recorded clip is decoded here, as
 * always, and its samples go to the native side as 16-bit PCM: played once there, in memory only.
 */
export interface NativePlayback {
  /** Plays the clip once; resolves when it ended or was stopped, rejects when it could not play. */
  play(clip: {
    sampleRate: number;
    channels: number;
    pcm: string;
  }): Promise<void>;
  /** Ends it now. */
  stop(): void;
}

/** A decoded clip as the native side takes it: at most two channels, 16-bit little-endian PCM,
 * interleaved, in base64. */
export function pcmOf(buffer: AudioBuffer): {
  sampleRate: number;
  channels: number;
  pcm: string;
} {
  const channels = Math.max(1, Math.min(2, buffer.numberOfChannels));
  const bytes = new Uint8Array(buffer.length * channels * 2);
  const view = new DataView(bytes.buffer);
  for (let channel = 0; channel < channels; channel++) {
    const samples = buffer.getChannelData(channel);
    for (let frame = 0; frame < buffer.length; frame++) {
      const value = Math.max(-1, Math.min(1, samples[frame]));
      view.setInt16(
        (frame * channels + channel) * 2,
        Math.round(value < 0 ? value * 32768 : value * 32767),
        true,
      );
    }
  }
  let text = "";
  // In slices: one call with the whole array would overflow the argument limit.
  for (let at = 0; at < bytes.length; at += 0x8000)
    text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return { sampleRate: buffer.sampleRate, channels, pcm: btoa(text) };
}

/**
 * Starts the test on the microphone track(s) of `stream`. `phase` is told "recording" and then
 * "playing"; `done` is told once, with whether it went well, when it is over for any reason (the
 * patient's stop counts as well). Returns `null`, having started nothing, when the device cannot
 * record sound or the stream has no live microphone.
 *
 * `speaker` is the output the clip is played on (the browser's output id), where the web view can
 * route Web Audio (`AudioContext.setSinkId`); null, or a web view that cannot, plays it on the
 * system's default. An output that is gone or refused is not an error: the clip plays on the
 * default, and nothing is said. Only when the browser itself moves the sound to another output
 * during the test (a pulled headset) is `on.speakerChanged` told, so the patient is not left
 * wondering where it went.
 */
export function startMicrophoneTest(
  stream: MediaStream,
  on: {
    phase: (phase: MicrophoneTestPhase) => void;
    done: (ok: boolean) => void;
    speakerChanged?: () => void;
  },
  speaker: string | null = null,
  native: NativePlayback | null = null,
): MicrophoneTest | null {
  if (typeof MediaRecorder === "undefined") return null;
  const tracks = stream
    .getAudioTracks()
    .filter((track) => track.readyState === "live");
  if (tracks.length === 0) return null;

  const pieces: Blob[] = [];
  let recorder: MediaRecorder;
  let context: AudioContext;
  try {
    const mimeType = soundOnlyType();
    // A stream of the sound tracks only: the clip has no picture, and stopping the recorder does
    // not stop the tracks it was given.
    recorder = new MediaRecorder(new MediaStream(tracks), {
      ...(mimeType ? { mimeType } : {}),
      audioBitsPerSecond: MICROPHONE_TEST_BITS_PER_SECOND,
    });
    context = new AudioContext();
  } catch {
    return null;
  }
  let finished = false;
  let timer: number | undefined;
  let source: AudioBufferSourceNode | undefined;
  // The clip is playing through the native side (see NativePlayback), which is told to end it.
  let nativePlaying = false;
  // The request to start the output, asked at the click. It never rejects: a refusal ends the test.
  let resumed: Promise<void> = Promise.resolve();
  const drop = () => {
    window.clearTimeout(timer);
    pieces.length = 0;
    if (nativePlaying) {
      nativePlaying = false;
      native?.stop();
    }
    if (source) {
      source.onended = null;
      // Starting or connecting the source can fail before it becomes stoppable.
      try {
        source.stop();
      } catch {
        // An unstarted source has nothing to stop.
      }
      source.disconnect();
      source.buffer = null;
      source = undefined;
    }
    void context.close().catch(() => {});
  };
  const finish = (ok: boolean) => {
    if (finished) return;
    finished = true;
    drop();
    if (recorder.state !== "inactive") {
      try {
        recorder.stop();
      } catch {
        // Already stopped: nothing is left to end.
      }
    }
    on.done(ok);
  };

  recorder.addEventListener("dataavailable", (event) => {
    // A piece that arrives after the test ended is dropped, not kept.
    const data = (event as BlobEvent).data;
    if (!finished && data && data.size > 0) pieces.push(data);
  });
  recorder.addEventListener("error", () => finish(false));
  recorder.addEventListener("stop", async () => {
    window.clearTimeout(timer);
    if (finished) return;
    if (pieces.length === 0) {
      finish(false);
      return;
    }
    try {
      const clip = new Blob(pieces);
      pieces.length = 0;
      const bytes = await clip.arrayBuffer();
      if (finished) return;
      const decoded = await context.decodeAudioData(bytes);
      if (finished) return;
      if (native) {
        // The app plays it on the chosen output; the context here only decoded it.
        nativePlaying = true;
        on.phase("playing");
        // Once the app has answered, the clip is over (or never began): nothing is left to stop.
        native.play(pcmOf(decoded)).then(
          () => {
            nativePlaying = false;
            finish(true);
          },
          () => {
            nativePlaying = false;
            finish(false);
          },
        );
        return;
      }
      // resume() was asked at the click and may still be settling when the decode ends: wait for
      // it, but only briefly, because a device that denies playback can leave it pending for ever.
      let waiting: number | undefined;
      await Promise.race([
        resumed,
        new Promise<void>((done) => {
          waiting = window.setTimeout(done, MICROPHONE_RESUME_WAIT_MS);
        }),
      ]);
      window.clearTimeout(waiting);
      if (finished) return;
      if (context.state !== "running") {
        finish(false);
        return;
      }
      // Play once at the device's normal gain, directly to its output.
      source = context.createBufferSource();
      source.buffer = decoded;
      source.connect(context.destination);
      source.onended = () => finish(true);
      source.start();
      on.phase("playing");
    } catch {
      finish(false);
    }
  });

  try {
    // Name the output first, then request playback, both while the microphone-test click still
    // has user activation. A refusal (the output is gone) is quiet: the default plays.
    const route = (
      context as AudioContext & {
        setSinkId?: (id: string) => Promise<void>;
      }
    ).setSinkId;
    let routed = speaker === null;
    const asked =
      speaker !== null && typeof route === "function"
        ? route
            .call(context, speaker)
            .catch(() => {})
            .then(() => {
              // The change event of our own setSinkId may arrive just after its promise: it is
              // ignored for a moment, so only a change the patient did not ask for is said. The
              // half second is a guess, not a measured figure (the order of the promise and the
              // event is not pinned on every web view): the worst case is one note missed, for a
              // sound that moved within half a second of the test's start, or one note too many
              // on a web view that fires the event later than that. Check it on a real device.
              window.setTimeout(() => {
                routed = true;
              }, 500);
            })
        : Promise.resolve();
    // The browser moving the sound later (not our own choice just made) is the one thing said.
    context.addEventListener("sinkchange", () => {
      if (routed && !finished) on.speakerChanged?.();
    });
    resumed = Promise.all([asked, context.resume()]).then(
      () => undefined,
      () => finish(false),
    );
    recorder.start();
  } catch {
    finished = true;
    drop();
    return null;
  }
  on.phase("recording");
  timer = window.setTimeout(() => {
    if (recorder.state === "recording") recorder.stop();
  }, MICROPHONE_TEST_MS);
  const rate = tracks[0].getSettings?.().sampleRate;
  return { stop: () => finish(true), captureRate: rate };
}
