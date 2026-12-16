import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  MICROPHONE_RESUME_WAIT_MS,
  MICROPHONE_TEST_BITS_PER_SECOND,
  MICROPHONE_TEST_MS,
  pcmOf,
  startMicrophoneTest,
  type NativePlayback,
} from "./microphoneTest";

class FakeRecorder extends EventTarget {
  static made: FakeRecorder[] = [];
  static isTypeSupported(type: string): boolean {
    return type === "audio/webm;codecs=opus";
  }
  state: "inactive" | "recording" = "inactive";
  mimeType = "audio/webm;codecs=opus";
  stops = 0;
  constructor(
    readonly stream: { tracks: unknown[] },
    readonly options?: { mimeType?: string; audioBitsPerSecond?: number },
  ) {
    super();
    FakeRecorder.made.push(this);
  }
  start() {
    this.state = "recording";
  }
  stop() {
    this.stops += 1;
    if (this.state === "inactive") return;
    this.state = "inactive";
    this.dispatchEvent(new Event("stop"));
  }
  give(text: string) {
    this.dispatchEvent(
      Object.assign(new Event("dataavailable"), { data: new Blob([text]) }),
    );
  }
}
class FakeStream {
  constructor(readonly tracks: unknown[]) {}
}
const decoded = {} as AudioBuffer;
const playback = {
  buffer: null as AudioBuffer | null,
  onended: null as (() => void) | null,
  connect: vi.fn(),
  disconnect: vi.fn(),
  start: vi.fn(),
  stop: vi.fn(),
};
class FakeContext extends EventTarget {
  state = "running";
  destination = {};
  resume = vi.fn(async () => {});
  close = vi.fn(async () => {});
  decodeAudioData = vi.fn(async (_bytes: ArrayBuffer) => decoded);
  createBufferSource = vi.fn(() => playback);
  // Where the web view can route Web Audio to an output (Chromium); see NoSinkContext.
  setSinkId = vi.fn(async (_id: string) => {});
  constructor() {
    super();
    context = this;
  }
}
// A web view that cannot (WebKit): no setSinkId at all.
class NoSinkContext extends FakeContext {
  constructor() {
    super();
    delete (this as { setSinkId?: unknown }).setSinkId;
  }
}
let context: FakeContext;

const track = (
  readyState: "live" | "ended" = "live",
  sampleRate: number | null = 48_000,
) => ({
  kind: "audio",
  readyState,
  stop: vi.fn(),
  // null: a track that does not say its rate.
  getSettings: () => (sampleRate === null ? {} : { sampleRate }),
});
const videoTrack = () => ({ kind: "video", readyState: "live", stop: vi.fn() });
function streamOf(audio: ReturnType<typeof track>[]) {
  return {
    getAudioTracks: () => audio,
    getVideoTracks: () => [videoTrack()],
    getTracks: () => audio,
  } as unknown as MediaStream;
}

let events: { phases: string[]; done: boolean[] };
function begin(audio = [track()]) {
  const stream = streamOf(audio);
  const test = startMicrophoneTest(stream, {
    phase: (phase) => events.phases.push(phase),
    done: (ok) => events.done.push(ok),
  });
  return { test, audio, recorder: FakeRecorder.made.at(-1)! };
}

beforeEach(() => {
  vi.useFakeTimers();
  FakeRecorder.made = [];
  vi.clearAllMocks();
  playback.buffer = null;
  playback.onended = null;
  events = { phases: [], done: [] };
  vi.stubGlobal("MediaRecorder", FakeRecorder);
  vi.stubGlobal("MediaStream", FakeStream);
  vi.stubGlobal("AudioContext", FakeContext);
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("the microphone test", () => {
  it("records about three seconds from the microphone track only, then plays it back once", async () => {
    const { test, audio, recorder } = begin();
    expect(test).not.toBeNull();
    // The clip is made from the stream's sound tracks, never its picture, in a sound-only type.
    expect(recorder.stream.tracks).toEqual(audio);
    expect(recorder.options).toEqual({
      mimeType: "audio/webm;codecs=opus",
      audioBitsPerSecond: 192_000,
    });
    expect(recorder.state).toBe("recording");
    expect(events.phases).toEqual(["recording"]);
    recorder.give("first");
    recorder.give("second");
    // Nothing ends it early, and it ends by itself at about three seconds.
    vi.advanceTimersByTime(MICROPHONE_TEST_MS - 1);
    expect(recorder.state).toBe("recording");
    vi.advanceTimersByTime(1);
    expect(recorder.state).toBe("inactive");
    await vi.waitFor(() => expect(playback.start).toHaveBeenCalledTimes(1));
    expect(events.phases).toEqual(["recording", "playing"]);
    expect(context.resume).toHaveBeenCalledTimes(1);
    const [[bytes]] = context.decodeAudioData.mock.calls;
    expect(new TextDecoder().decode(bytes)).toBe("firstsecond");
    expect(playback.buffer).toBe(decoded);
    expect(playback.connect).toHaveBeenCalledWith(context.destination);
    playback.onended!();
    expect(playback.buffer).toBeNull();
    expect(playback.disconnect).toHaveBeenCalledOnce();
    expect(context.close).toHaveBeenCalledOnce();
    expect(events.done).toEqual([true]);
    // The preview's tracks are the preview's: the test never stops one.
    for (const each of audio) expect(each.stop).not.toHaveBeenCalled();
    // Told twice, nothing more happens.
    test!.stop();
    expect(events.done).toEqual([true]);
    expect(context.close).toHaveBeenCalledOnce();
    expect(test!.captureRate).toBe(48_000);
    expect(recorder.options?.audioBitsPerSecond).toBe(
      MICROPHONE_TEST_BITS_PER_SECOND,
    );
  });

  it("says nothing of a rate the track does not report, and reports a low one as it is", () => {
    expect(begin([track("live", null)]).test!.captureRate).toBeUndefined();
    expect(begin([track("live", 16_000)]).test!.captureRate).toBe(16_000);
  });

  it("stops on request while recording, makes no address and ignores a late piece", () => {
    const { test, recorder } = begin();
    recorder.give("heard");
    test!.stop();
    expect(recorder.state).toBe("inactive");
    expect(events.done).toEqual([true]);
    // A piece the recorder hands over after the stop is dropped, and nothing is played.
    recorder.give("late");
    vi.advanceTimersByTime(MICROPHONE_TEST_MS * 2);
    expect(context.createBufferSource).not.toHaveBeenCalled();
    expect(events.phases).toEqual(["recording"]);
  });

  it("stops and disconnects playback when cancelled, ignoring a late end", async () => {
    const { test, recorder } = begin();
    recorder.give("heard");
    recorder.stop();
    await vi.waitFor(() => expect(playback.start).toHaveBeenCalledOnce());
    const lateEnd = playback.onended!;
    test!.stop();
    expect(playback.stop).toHaveBeenCalledOnce();
    expect(playback.disconnect).toHaveBeenCalledOnce();
    expect(playback.buffer).toBeNull();
    expect(context.close).toHaveBeenCalledOnce();
    lateEnd();
    expect(events.done).toEqual([true]);
  });

  it("cannot play a late decode after cancellation", async () => {
    const { test, recorder } = begin();
    let release!: (value: AudioBuffer) => void;
    context.decodeAudioData.mockImplementation(
      () =>
        new Promise((resolve) => {
          release = resolve;
        }),
    );
    recorder.give("heard");
    recorder.stop();
    await vi.waitFor(() => expect(release).toBeDefined());
    test!.stop();
    release(decoded);
    await Promise.resolve();
    expect(events.phases).toEqual(["recording"]);
    expect(context.createBufferSource).not.toHaveBeenCalled();
    expect(context.close).toHaveBeenCalledOnce();
    expect(events.done).toEqual([true]);
  });

  it("closes the output and reports a failure when decoding fails", async () => {
    const { recorder } = begin();
    context.decodeAudioData.mockRejectedValue(
      new Error("FAKE unsupported clip"),
    );
    recorder.give("heard");
    recorder.stop();
    await vi.waitFor(() => expect(events.done).toEqual([false]));
    expect(context.close).toHaveBeenCalledOnce();
    expect(playback.start).not.toHaveBeenCalled();
  });

  it("releases the decoded samples if the output cannot start", async () => {
    playback.start.mockImplementationOnce(() => {
      throw new Error("FAKE output refused");
    });
    const { recorder } = begin();
    recorder.give("heard");
    recorder.stop();
    await vi.waitFor(() => expect(events.done).toEqual([false]));
    expect(playback.buffer).toBeNull();
    expect(playback.disconnect).toHaveBeenCalledOnce();
    expect(context.close).toHaveBeenCalledOnce();
    expect(events.phases).toEqual(["recording"]);
  });

  // The clip's bytes arrive at once, so only microtasks and the fake clock move the test along:
  // `vi.waitFor` advances fake time on its own, which would spend the wait for the output.
  const flush = async () => {
    for (let turn = 0; turn < 30; turn++) await Promise.resolve();
  };
  const decodeWithoutWaiting = async (recorder: FakeRecorder) => {
    vi.spyOn(Blob.prototype, "arrayBuffer").mockResolvedValue(
      new ArrayBuffer(4),
    );
    recorder.give("heard");
    recorder.stop();
    await flush();
  };

  it("ends a captured test if the device leaves playback suspended", async () => {
    vi.stubGlobal(
      "AudioContext",
      class extends FakeContext {
        state = "suspended";
        resume = vi.fn(() => new Promise<void>(() => {}));
      },
    );
    const { recorder } = begin();
    await decodeWithoutWaiting(recorder);
    vi.advanceTimersByTime(MICROPHONE_RESUME_WAIT_MS);
    await flush();
    expect(events.done).toEqual([false]);
    expect(context.createBufferSource).not.toHaveBeenCalled();
    expect(context.close).toHaveBeenCalledOnce();
  });

  it("waits for the output to start when it settles after the clip is decoded", async () => {
    let allow!: () => void;
    vi.stubGlobal(
      "AudioContext",
      class extends FakeContext {
        state = "suspended";
        resume = vi.fn(
          () =>
            new Promise<void>((resolve) => {
              allow = () => {
                this.state = "running";
                resolve();
              };
            }),
        );
      },
    );
    const { recorder } = begin();
    await decodeWithoutWaiting(recorder);
    // Decoded, and the output is still starting: not judged yet.
    expect(context.decodeAudioData).toHaveBeenCalledOnce();
    expect(events.done).toEqual([]);
    expect(events.phases).toEqual(["recording"]);
    expect(context.close).not.toHaveBeenCalled();
    allow();
    await flush();
    expect(playback.start).toHaveBeenCalledOnce();
    expect(events.phases).toEqual(["recording", "playing"]);
    playback.onended!();
    expect(events.done).toEqual([true]);
  });

  it("gives a pending output only a short wait before it ends the test", async () => {
    vi.stubGlobal(
      "AudioContext",
      class extends FakeContext {
        state = "suspended";
        resume = vi.fn(() => new Promise<void>(() => {}));
      },
    );
    const { recorder } = begin();
    await decodeWithoutWaiting(recorder);
    vi.advanceTimersByTime(MICROPHONE_RESUME_WAIT_MS - 1);
    await flush();
    expect(events.done).toEqual([]);
    vi.advanceTimersByTime(1);
    await flush();
    expect(events.done).toEqual([false]);
    expect(playback.start).not.toHaveBeenCalled();
    expect(context.close).toHaveBeenCalledOnce();
  });

  it("stops the recorder when the device refuses to resume audio", async () => {
    vi.stubGlobal(
      "AudioContext",
      class extends FakeContext {
        resume = vi.fn(async () => {
          throw new Error("FAKE resume refused");
        });
      },
    );
    const { recorder } = begin();
    await vi.waitFor(() => expect(events.done).toEqual([false]));
    expect(recorder.state).toBe("inactive");
    expect(context.close).toHaveBeenCalledOnce();
    expect(context.createBufferSource).not.toHaveBeenCalled();
  });

  it("reports a recorder error or an empty clip and closes the output", () => {
    const first = begin();
    first.recorder.dispatchEvent(new Event("error"));
    expect(context.close).toHaveBeenCalledOnce();
    expect(first.recorder.state).toBe("inactive");
    const second = begin();
    vi.advanceTimersByTime(MICROPHONE_TEST_MS);
    expect(second.recorder.state).toBe("inactive");
    expect(events.done).toEqual([false, false]);
    expect(context.close).toHaveBeenCalledOnce();
    expect(playback.start).not.toHaveBeenCalled();
  });

  it("starts nothing when the device cannot record or has no live microphone", () => {
    expect(begin([track("ended")]).test).toBeNull();
    expect(begin([]).test).toBeNull();
    expect(FakeRecorder.made).toEqual([]);
    vi.stubGlobal("MediaRecorder", undefined);
    expect(
      startMicrophoneTest(streamOf([track()]), {
        phase: () => undefined,
        done: () => undefined,
      }),
    ).toBeNull();
    // A recorder that cannot be made, or started, leaves nothing behind.
    class Refusing extends FakeRecorder {
      constructor() {
        super({ tracks: [] });
        throw new Error("FAKE: cannot record this");
      }
    }
    vi.stubGlobal("MediaRecorder", Refusing);
    expect(begin().test).toBeNull();
    expect(events.phases).toEqual([]);
  });

  it("lets the device choose the type when it names none, and keeps it all in memory", async () => {
    vi.stubGlobal(
      "MediaRecorder",
      class extends FakeRecorder {
        static isTypeSupported = () => false;
      },
    );
    const store = vi.spyOn(Storage.prototype, "setItem");
    const send = vi.spyOn(window, "fetch").mockResolvedValue(new Response());
    const logs = [
      vi.spyOn(console, "log"),
      vi.spyOn(console, "warn"),
      vi.spyOn(console, "error"),
    ];
    const { recorder } = begin();
    // No type named: the device chooses, still at the full bitrate.
    expect(recorder.options).toEqual({ audioBitsPerSecond: 192_000 });
    recorder.give("heard");
    vi.advanceTimersByTime(MICROPHONE_TEST_MS);
    await vi.waitFor(() => expect(playback.start).toHaveBeenCalledOnce());
    playback.onended!();
    // Not stored, not sent, not logged.
    expect(store).not.toHaveBeenCalled();
    expect(send).not.toHaveBeenCalled();
    for (const log of logs) expect(log).not.toHaveBeenCalled();
  });
});

describe("the microphone test played by the app", () => {
  /** A decoded clip as Web Audio gives it: float channels. */
  const buffer = (channels: number[][], sampleRate = 48_000) =>
    ({
      numberOfChannels: channels.length,
      length: channels[0].length,
      sampleRate,
      getChannelData: (index: number) => Float32Array.from(channels[index]),
    }) as unknown as AudioBuffer;
  const bytesOf = (text: string) =>
    [...atob(text)].map((character) => character.charCodeAt(0));
  const textOf = (bytes: number[]) => btoa(String.fromCharCode(...bytes));

  it("turns a decoded clip into 16-bit little-endian PCM, interleaved, for at most two channels", () => {
    const mono = pcmOf(buffer([[0, 0.5, -0.5, 1, -1, 2]]));
    expect(mono).toMatchObject({ sampleRate: 48_000, channels: 1 });
    // 0.5 is 16384 (0x4000), -0.5 is -16384 (0xC000), 1 is 32767 (0x7FFF), -1 is -32768 (0x8000),
    // and a value past full scale is clamped.
    expect(bytesOf(mono.pcm)).toEqual([
      0x00, 0x00, 0x00, 0x40, 0x00, 0xc0, 0xff, 0x7f, 0x00, 0x80, 0xff, 0x7f,
    ]);
    const stereo = pcmOf(
      buffer(
        [
          [0.5, 0.5],
          [-0.5, -0.5],
          [1, 1],
        ],
        44_100,
      ),
    );
    // A third channel is left out; the others alternate, left then right.
    expect(stereo).toMatchObject({ sampleRate: 44_100, channels: 2 });
    expect(bytesOf(stereo.pcm)).toEqual([
      0x00, 0x40, 0x00, 0xc0, 0x00, 0x40, 0x00, 0xc0,
    ]);
    // A long clip does not overflow the call that builds its text.
    const long = pcmOf(buffer([new Array(100_000).fill(0.25)]));
    expect(bytesOf(long.pcm)).toHaveLength(200_000);
  });

  function beginNative(native: NativePlayback) {
    const test = startMicrophoneTest(
      streamOf([track()]),
      {
        phase: (phase) => events.phases.push(phase),
        done: (ok) => events.done.push(ok),
      },
      null,
      native,
    );
    context.decodeAudioData.mockResolvedValue(buffer([[0, 0.5, -0.5, 1]]));
    return { test, recorder: FakeRecorder.made.at(-1)! };
  }

  it("hands the decoded clip to the app instead of playing it, and finishes when the app says it ended", async () => {
    let ended!: () => void;
    const native = {
      play: vi.fn(
        () =>
          new Promise<void>((resolve) => {
            ended = resolve;
          }),
      ),
      stop: vi.fn(),
    };
    const { recorder } = beginNative(native);
    recorder.give("heard");
    recorder.stop();
    await vi.waitFor(() => expect(native.play).toHaveBeenCalledOnce());
    expect(native.play).toHaveBeenCalledWith({
      sampleRate: 48_000,
      channels: 1,
      pcm: textOf([0, 0, 0x00, 0x40, 0x00, 0xc0, 0xff, 0x7f]),
    });
    expect(events.phases).toEqual(["recording", "playing"]);
    // The page played nothing itself.
    expect(context.createBufferSource).not.toHaveBeenCalled();
    expect(events.done).toEqual([]);
    ended();
    await vi.waitFor(() => expect(events.done).toEqual([true]));
    // The clip is over: nothing is asked to stop.
    expect(native.stop).not.toHaveBeenCalled();
  });

  it("asks the app to stop when the test is stopped while it plays, and ignores the app's late answer", async () => {
    let ended!: () => void;
    const native = {
      play: vi.fn(
        () =>
          new Promise<void>((resolve) => {
            ended = resolve;
          }),
      ),
      stop: vi.fn(),
    };
    const { test, recorder } = beginNative(native);
    recorder.give("heard");
    recorder.stop();
    await vi.waitFor(() => expect(native.play).toHaveBeenCalledOnce());
    test!.stop();
    expect(native.stop).toHaveBeenCalledOnce();
    expect(events.done).toEqual([true]);
    ended();
    await Promise.resolve();
    expect(events.done).toEqual([true]);
    // Stopped again: still once.
    test!.stop();
    expect(native.stop).toHaveBeenCalledOnce();
  });

  it("says the test did not work when the app could not play the clip", async () => {
    const native = {
      play: vi.fn(async () => {
        throw new Error("FAKE refusal");
      }),
      stop: vi.fn(),
    };
    const { recorder } = beginNative(native);
    recorder.give("heard");
    recorder.stop();
    await vi.waitFor(() => expect(events.done).toEqual([false]));
    expect(context.createBufferSource).not.toHaveBeenCalled();
  });

  it("stops the app's playback when the test ends for another reason (the dialog closing)", async () => {
    const native = {
      play: vi.fn(() => new Promise<void>(() => {})),
      stop: vi.fn(),
    };
    const { test, recorder } = beginNative(native);
    recorder.give("heard");
    recorder.stop();
    await vi.waitFor(() => expect(native.play).toHaveBeenCalledOnce());
    test!.stop();
    expect(native.stop).toHaveBeenCalledOnce();
  });
});

describe("the microphone test's speaker", () => {
  let moved: number;
  function beginOn(speaker: string | null) {
    const test = startMicrophoneTest(
      streamOf([track()]),
      {
        phase: (phase) => events.phases.push(phase),
        done: (ok) => events.done.push(ok),
        speakerChanged: () => {
          moved += 1;
        },
      },
      speaker,
    );
    return { test, recorder: FakeRecorder.made.at(-1)! };
  }
  /** Lets the clip play: the recorder hands it over and stops. */
  async function play(recorder: FakeRecorder) {
    recorder.give("heard");
    recorder.stop();
    await vi.waitFor(() => expect(playback.start).toHaveBeenCalledOnce());
  }
  beforeEach(() => {
    moved = 0;
  });

  it("names the chosen output before asking for playback, both at the click", async () => {
    const { recorder } = beginOn("FAKE-speaker-2");
    expect(context.setSinkId).toHaveBeenCalledWith("FAKE-speaker-2");
    // Named first, then resumed, in the same call as the click (user activation).
    expect(context.setSinkId.mock.invocationCallOrder[0]).toBeLessThan(
      context.resume.mock.invocationCallOrder[0],
    );
    await play(recorder);
    expect(events.phases).toEqual(["recording", "playing"]);
  });

  it("plays on the system's default when no speaker was chosen, naming nothing", async () => {
    const { recorder } = beginOn(null);
    expect(context.setSinkId).not.toHaveBeenCalled();
    await play(recorder);
  });

  it("plays on the default, quietly, where the web view cannot route sound", async () => {
    vi.stubGlobal("AudioContext", NoSinkContext);
    const { recorder } = beginOn("FAKE-speaker-2");
    await play(recorder);
    expect(events.done).toEqual([]);
    expect(moved).toBe(0);
  });

  it("plays on the default, quietly, when the chosen output is gone or refused", async () => {
    vi.stubGlobal(
      "AudioContext",
      class extends FakeContext {
        constructor() {
          super();
          this.setSinkId = vi.fn(async () => {
            throw new Error("NotFoundError");
          });
        }
      },
    );
    const { recorder } = beginOn("FAKE-gone");
    await play(recorder);
    // It played, the test did not fail, and no note was made of it.
    expect(events.phases).toEqual(["recording", "playing"]);
    expect(events.done).toEqual([]);
    expect(moved).toBe(0);
    playback.onended!();
    expect(events.done).toEqual([true]);
  });

  it("says so once when the browser moves the sound during the test, not for its own routing", async () => {
    const { recorder } = beginOn("FAKE-speaker-2");
    // The change that setSinkId itself causes, just after it settles: not reported.
    await vi.advanceTimersByTimeAsync(10);
    context.dispatchEvent(new Event("sinkchange"));
    expect(moved).toBe(0);
    // A later one (a headset pulled out) is reported.
    await vi.advanceTimersByTimeAsync(600);
    context.dispatchEvent(new Event("sinkchange"));
    expect(moved).toBe(1);
    // After the test ends, nothing more is said.
    await play(recorder);
    playback.onended!();
    context.dispatchEvent(new Event("sinkchange"));
    expect(moved).toBe(1);
  });

  it("reports a move of the system's default output too, when no speaker was chosen", async () => {
    beginOn(null);
    context.dispatchEvent(new Event("sinkchange"));
    expect(moved).toBe(1);
  });
});

// Ends the code above did not reach (microphoneTest.ts l.201, l.231 and l.284-286): the recorder
// refusing to start, and the patient's stop landing while the clip is read or while the output is
// still starting. A stop is the end: nothing is decoded or played after it.
describe("the microphone test stopped part-way, or refused at the start", () => {
  const flush = async () => {
    for (let turn = 0; turn < 30; turn++) await Promise.resolve();
  };

  it("starts nothing, and closes the output it opened, when the recorder will not start", () => {
    vi.stubGlobal(
      "MediaRecorder",
      class extends FakeRecorder {
        start(): void {
          throw new Error("FAKE refused");
        }
      },
    );
    const { test } = begin();
    expect(test).toBeNull();
    expect(events.phases).toEqual([]);
    expect(events.done).toEqual([]);
    expect(context.close).toHaveBeenCalledOnce();
  });

  it("decodes nothing when it is stopped while the clip is being read", async () => {
    let read!: (bytes: ArrayBuffer) => void;
    vi.spyOn(Blob.prototype, "arrayBuffer").mockImplementation(
      () => new Promise((done) => (read = done)),
    );
    const { test, recorder } = begin();
    recorder.give("heard");
    recorder.stop();
    expect(read).toBeDefined();
    test!.stop();
    read(new ArrayBuffer(4));
    await flush();
    expect(context.decodeAudioData).not.toHaveBeenCalled();
    expect(events.phases).toEqual(["recording"]);
    expect(events.done).toEqual([true]);
  });

  it("plays nothing when it is stopped while the output is still starting", async () => {
    vi.stubGlobal(
      "AudioContext",
      class extends FakeContext {
        resume = vi.fn(() => new Promise<void>(() => {}));
      },
    );
    vi.spyOn(Blob.prototype, "arrayBuffer").mockResolvedValue(
      new ArrayBuffer(4),
    );
    const { test, recorder } = begin();
    recorder.give("heard");
    recorder.stop();
    await flush();
    expect(context.decodeAudioData).toHaveBeenCalledOnce();
    test!.stop();
    vi.advanceTimersByTime(MICROPHONE_RESUME_WAIT_MS);
    await flush();
    expect(context.createBufferSource).not.toHaveBeenCalled();
    expect(events.phases).toEqual(["recording"]);
    expect(events.done).toEqual([true]);
  });
});
