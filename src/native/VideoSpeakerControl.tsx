import { useEffect, useId, useRef, useState, type RefObject } from "react";
import { useI18n } from "../i18n";

type Output = Pick<MediaDeviceInfo, "deviceId" | "label">;
type OutputDevices = MediaDevices & {
  selectAudioOutput?: () => Promise<MediaDeviceInfo>;
};

export function VideoSpeakerControl({
  videoRef,
}: {
  videoRef: RefObject<HTMLVideoElement | null>;
}) {
  const { t } = useI18n();
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const pending = useRef(false);
  const [open, setOpen] = useState(false);
  const [systemPicker, setSystemPicker] = useState(false);
  const [outputs, setOutputs] = useState<Output[]>([]);
  const [current, setCurrent] = useState<Output>({ deviceId: "", label: "" });
  const [error, setError] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const video = videoRef.current;
    const devices = navigator.mediaDevices as OutputDevices | undefined;
    if (typeof video?.setSinkId !== "function" || !devices) return;
    setSystemPicker(typeof devices.selectAudioOutput === "function");
    if (!devices.enumerateDevices) return;
    let generation = 0;
    const refresh = async () => {
      const request = ++generation;
      try {
        const all = await devices.enumerateDevices();
        if (request !== generation) return;
        const speakers = all.filter(
          (device) =>
            device.kind === "audiooutput" &&
            device.deviceId &&
            device.deviceId !== "default" &&
            device.deviceId !== "communications",
        );
        setOutputs(speakers);
        const sink = video.sinkId || "";
        setCurrent(
          (previous) =>
            speakers.find((speaker) => speaker.deviceId === sink) ??
            (previous.deviceId === sink
              ? previous
              : { deviceId: sink, label: "" }),
        );
      } catch {
        if (request === generation) setOutputs([]);
      }
    };
    void refresh();
    devices.addEventListener?.("devicechange", refresh);
    return () => {
      generation++;
      devices.removeEventListener?.("devicechange", refresh);
    };
  }, [videoRef]);

  if (!systemPicker && !outputs.length && !current.deviceId) return null;
  const defaultLabel = t("interface.RecordDialog.systemDefaultDevice");
  const choices: Output[] = [{ deviceId: "", label: defaultLabel }, ...outputs];
  if (
    current.deviceId &&
    !choices.some((choice) => choice.deviceId === current.deviceId)
  )
    choices.push(current);
  const nameOf = (output: Output, index: number) =>
    output.label ||
    t("interface.RecordDialog.unnamedSpeaker", { number: index });
  const selectedIndex = choices.findIndex(
    (item) => item.deviceId === current.deviceId,
  );
  const selectedName = nameOf(choices[selectedIndex], selectedIndex);

  // Calling the native picker stays in the click handler. Enumeration only reads
  // outputs the webview already exposes and never requests microphone access.
  const choose = async (output?: Output) => {
    const video = videoRef.current;
    if (!video || pending.current) return;
    const devices = navigator.mediaDevices as OutputDevices;
    pending.current = true;
    setBusy(true);
    setError(false);
    try {
      let next = output;
      if (!next) {
        try {
          next = await devices.selectAudioOutput?.();
        } catch (reason) {
          if (
            reason instanceof DOMException &&
            (reason.name === "AbortError" || reason.name === "NotAllowedError")
          )
            return;
          throw reason;
        }
      }
      if (!next || videoRef.current !== video) return;
      await video.setSinkId(next.deviceId);
      if (videoRef.current === video) setCurrent(next);
    } catch {
      if (videoRef.current === video) setError(true);
    } finally {
      pending.current = false;
      if (videoRef.current === video) setBusy(false);
    }
  };

  const closeOnEscape = (event: React.KeyboardEvent) => {
    if (open && event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      trigger.current?.focus();
    }
  };
  return (
    <>
      <button
        className="video-speaker-trigger"
        type="button"
        ref={trigger}
        aria-expanded={open}
        aria-controls={id}
        onClick={() => setOpen(!open)}
        onKeyDown={closeOnEscape}
      >
        <span className="video-speaker-text">
          <span>{t("interface.RecordDialog.speaker")}</span>
          <strong title={selectedName}>{selectedName}</strong>
        </span>
        <span className="video-speaker-chevron" aria-hidden="true" />
      </button>
      <div
        id={id}
        hidden={!open}
        className="video-speaker-panel"
        onKeyDown={closeOnEscape}
      >
        <fieldset aria-busy={busy}>
          <legend>{t("interface.VideoViewer.chooseSpeaker")}</legend>
          {choices.map((item, index) => (
            <label key={item.deviceId}>
              <input
                type="radio"
                name={id}
                checked={item.deviceId === current.deviceId}
                aria-disabled={busy}
                onChange={() => void choose(item)}
              />
              <span>{nameOf(item, index)}</span>
            </label>
          ))}
        </fieldset>
        {systemPicker && (
          <button
            type="button"
            className="button"
            aria-disabled={busy}
            onClick={() => void choose()}
          >
            {t("interface.VideoViewer.chooseSpeaker")}…
          </button>
        )}
        {error && (
          <p role="status">{t("interface.VideoViewer.speakerUnavailable")}</p>
        )}
      </div>
    </>
  );
}
