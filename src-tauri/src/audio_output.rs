//! Choosing the speaker the microphone test plays on, where the web view cannot (#636 follow-up).
//!
//! Chromium's web views (WebView2, Android's WebView) route Web Audio to a chosen output with
//! `AudioContext.setSinkId`; WebKit's (macOS, iOS, WebKitGTK) have no such call. On macOS the page
//! therefore asks this module for the list of outputs and hands it the recorded test clip to play on
//! the chosen one. Linux (cpal's ALSA backend needs the ALSA development headers in the build) and
//! iOS are not done here.
//!
//! Scope: the microphone test only. A stored video still plays on the default output.
//!
//! Memory only, like the test itself. The clip arrives as 16-bit PCM in the command's argument, is
//! played once and dropped; nothing is written to disk, to the vault or to a log, and no device name is
//! logged. Everything that does not touch the sound hardware (the argument's checks, the decoding of
//! the clip, the conversion to a device's rate and channels, the list, the stop switch) is here as
//! plain code with a fake backend in the tests; only `cpal_backend` talks to CoreAudio, on macOS.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine as _;
use serde::{Deserialize, Serialize};

/// The longest clip played, in frames (the test records about three seconds).
pub const MAX_CLIP_FRAMES: usize = 48_000 * 10;
/// Mono or stereo: the page sends at most two channels.
pub const MAX_CHANNELS: u16 = 2;
pub const MIN_SAMPLE_RATE: u32 = 8_000;
pub const MAX_SAMPLE_RATE: u32 = 192_000;
/// The most outputs listed.
const MAX_OUTPUTS: usize = 32;
/// The most channels of a device the clip is spread over (the clip has one or two).
// Only the macOS backend converts for a device, so other targets would warn that this is never used.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const MAX_DEVICE_CHANNELS: u16 = 8;
/// The longest name or id kept, in characters.
const MAX_TEXT: usize = 200;

/// One sound output as the speaker list shows it. `id` is opaque to the page: it hands it back to
/// play on that output.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutput {
    pub id: String,
    pub name: String,
}
// A device name can be a personal label ("Jamie's earbuds"): a release build prints only the type.
redact_debug!(AudioOutput);

/// The clip to play and where: `pcm` is the sound as 16-bit little-endian PCM, interleaved, in
/// base64 (the page decoded the recorded clip with Web Audio, which WebKit has).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlayClipRequest {
    pub output_id: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub pcm: String,
}

/// Why a request was refused before any sound was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipError {
    Empty,
    TooLong,
    BadRate,
    BadChannels,
    BadOutput,
    BadPcm,
}

/// Why a play did not play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayError {
    /// The output is not there (any more).
    NoSuchOutput,
    /// The device refused or failed.
    // Only the macOS backend plays on a device, so no other target ever builds this.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Device,
}

/// A clip, checked and decoded: interleaved samples in -1.0..=1.0.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

/// What plays and lists: the platform's backend, or a fake in a test.
pub trait OutputBackend {
    fn outputs(&self) -> Vec<AudioOutput>;
    /// Plays `clip` once on the output named `output_id`, returning when it ended, was stopped
    /// (`stop.requested()` became true) or failed.
    fn play(&self, output_id: &str, clip: &Clip, stop: &StopSignal) -> Result<(), PlayError>;
}

/// Which clip is the current one. Every clip that starts, and every stop, moves the generation on;
/// a playing clip holds the generation it started with and ends when the current one is another.
/// A counter, not a flag: a flag set and cleared by the next clip can be missed by the clip it was
/// meant to end (it polls), whereas a generation that moved on never moves back.
pub struct Player {
    generation: AtomicU64,
}

impl Player {
    pub const fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
        }
    }

    /// Starts a clip: any clip playing now is no longer the current one, and ends.
    fn begin(&self) -> StopSignal<'_> {
        let mine = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        StopSignal { player: self, mine }
    }

    /// Ends the clip playing now, if any. Nothing is left set for the next clip.
    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

/// What a playing clip watches: true once another clip started or a stop was asked for.
// Only a backend that plays on a device (macOS) polls it, so other targets never read its fields.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct StopSignal<'a> {
    player: &'a Player,
    mine: u64,
}

impl StopSignal<'_> {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn requested(&self) -> bool {
        self.player.generation.load(Ordering::SeqCst) != self.mine
    }
}

/// The app's one player: one clip at a time.
static PLAYER: Player = Player::new();

/// Ends a clip that is playing now, if any. Safe to call when nothing plays.
pub fn stop_clip() {
    PLAYER.stop();
}

/// The outputs, cleaned: no empty id or name, no repeat of an id, a bounded number of bounded names.
pub fn list_outputs(backend: &dyn OutputBackend) -> Vec<AudioOutput> {
    let mut seen = std::collections::BTreeSet::new();
    let mut outputs = Vec::new();
    for output in backend.outputs() {
        let id: String = output.id.chars().take(MAX_TEXT).collect();
        let name: String = output.name.trim().chars().take(MAX_TEXT).collect();
        if id.is_empty() || name.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        outputs.push(AudioOutput { id, name });
        if outputs.len() == MAX_OUTPUTS {
            break;
        }
    }
    outputs
}

/// Checks the request and decodes its sound. Nothing is allocated for a request over the limit.
pub fn decode_clip(request: &PlayClipRequest) -> Result<Clip, ClipError> {
    if request.output_id.is_empty() || request.output_id.chars().count() > MAX_TEXT {
        return Err(ClipError::BadOutput);
    }
    if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&request.sample_rate) {
        return Err(ClipError::BadRate);
    }
    if request.channels == 0 || request.channels > MAX_CHANNELS {
        return Err(ClipError::BadChannels);
    }
    let max_bytes = MAX_CLIP_FRAMES * usize::from(MAX_CHANNELS) * 2;
    // The longest base64 text of `max_bytes` bytes, padding included.
    if request.pcm.len() > max_bytes.div_ceil(3) * 4 {
        return Err(ClipError::TooLong);
    }
    if request.pcm.is_empty() {
        return Err(ClipError::Empty);
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(request.pcm.as_bytes())
        .map_err(|_| ClipError::BadPcm)?;
    let frame_bytes = usize::from(request.channels) * 2;
    if bytes.is_empty() {
        return Err(ClipError::Empty);
    }
    if bytes.len() % frame_bytes != 0 {
        return Err(ClipError::BadPcm);
    }
    if bytes.len() / frame_bytes > MAX_CLIP_FRAMES {
        return Err(ClipError::TooLong);
    }
    // The length is a whole number of frames, so the pairs leave no remainder.
    let samples = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32768.0)
        .collect();
    Ok(Clip {
        sample_rate: request.sample_rate,
        channels: request.channels,
        samples,
    })
}

/// The clip as a device wants it: at the device's rate (linear interpolation, enough for a voice
/// test) and with its channels (mono is copied to every channel, stereo goes to the first two, any
/// other channels are silent; stereo to one channel is the average). A device with more than
/// [`MAX_DEVICE_CHANNELS`] channels (or none) is refused with an empty result: 10 s at 192 kHz in
/// 32 channels would be some 250 MB of samples for a voice check that needs two.
// Only the macOS backend converts for a device (the tests call it everywhere).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn convert_for_device(clip: &Clip, rate: u32, channels: u16) -> Vec<f32> {
    let in_channels = usize::from(clip.channels);
    if channels == 0 || channels > MAX_DEVICE_CHANNELS {
        return Vec::new();
    }
    let out_channels = usize::from(channels);
    let in_frames = clip.samples.len() / in_channels.max(1);
    if in_frames == 0 || rate == 0 {
        return Vec::new();
    }
    let out_frames = ((in_frames as u64 * u64::from(rate)) / u64::from(clip.sample_rate)) as usize;
    let frame_at = |index: usize, channel: usize| -> f32 {
        clip.samples[index.min(in_frames - 1) * in_channels + channel]
    };
    let mut out = Vec::with_capacity(out_frames * out_channels);
    for frame in 0..out_frames {
        let position = frame as f64 * f64::from(clip.sample_rate) / f64::from(rate);
        let base = position.floor() as usize;
        let fraction = (position - base as f64) as f32;
        let at = |channel: usize| -> f32 {
            let first = frame_at(base, channel);
            let second = frame_at(base + 1, channel);
            first + (second - first) * fraction
        };
        for channel in 0..out_channels {
            let value = match (in_channels, out_channels) {
                (1, _) => at(0),
                (2, 1) => (at(0) + at(1)) / 2.0,
                (2, _) if channel < 2 => at(channel),
                _ => 0.0,
            };
            out.push(value);
        }
    }
    out
}

/// Plays a request on `backend`: checked and decoded first, one at a time (a new clip ends the one
/// playing), and returning when the clip ended, was stopped or failed.
pub fn play_clip(
    backend: &dyn OutputBackend,
    request: &PlayClipRequest,
) -> Result<(), PlayClipError> {
    play_clip_on(&PLAYER, backend, request)
}

/// [`play_clip`] on a given player (a test uses its own, so parallel tests do not end each other's
/// clips).
pub fn play_clip_on(
    player: &Player,
    backend: &dyn OutputBackend,
    request: &PlayClipRequest,
) -> Result<(), PlayClipError> {
    let clip = decode_clip(request).map_err(PlayClipError::Refused)?;
    // This clip becomes the current one, which ends any clip still playing.
    let signal = player.begin();
    backend
        .play(&request.output_id, &clip, &signal)
        .map_err(PlayClipError::Failed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayClipError {
    Refused(ClipError),
    Failed(PlayError),
}

#[cfg(target_os = "macos")]
pub use cpal_backend::CpalOutputs as PlatformOutputs;

/// Where there is no backend (every platform but macOS for now): no outputs, and nothing plays.
#[cfg(not(target_os = "macos"))]
pub struct PlatformOutputs;

#[cfg(not(target_os = "macos"))]
impl OutputBackend for PlatformOutputs {
    fn outputs(&self) -> Vec<AudioOutput> {
        Vec::new()
    }
    fn play(&self, _: &str, _: &Clip, _: &StopSignal) -> Result<(), PlayError> {
        Err(PlayError::NoSuchOutput)
    }
}

/// CoreAudio through cpal. Verified only by compiling in the macOS CI job and by a real Mac: the
/// sound route cannot be proved on another platform.
#[cfg(target_os = "macos")]
mod cpal_backend {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{Device, FromSample, SampleFormat, SizedSample, StreamConfig};

    use super::{convert_for_device, AudioOutput, Clip, OutputBackend, PlayError, StopSignal};

    pub struct CpalOutputs;

    impl OutputBackend for CpalOutputs {
        fn outputs(&self) -> Vec<AudioOutput> {
            let host = cpal::default_host();
            let Ok(devices) = host.output_devices() else {
                return Vec::new();
            };
            devices
                .filter_map(|device| {
                    let id = device.id().ok()?.to_string();
                    let name = device.description().ok()?.name().to_owned();
                    Some(AudioOutput { id, name })
                })
                .collect()
        }

        fn play(&self, output_id: &str, clip: &Clip, stop: &StopSignal) -> Result<(), PlayError> {
            let host = cpal::default_host();
            let id: cpal::DeviceId = output_id.parse().map_err(|_| PlayError::NoSuchOutput)?;
            let device = host.device_by_id(&id).ok_or(PlayError::NoSuchOutput)?;
            let supported = device
                .default_output_config()
                .map_err(|_| PlayError::Device)?;
            let format = supported.sample_format();
            let config: StreamConfig = supported.into();
            let samples = convert_for_device(clip, config.sample_rate, config.channels);
            if samples.is_empty() {
                return Err(PlayError::Device);
            }
            match format {
                SampleFormat::F32 => run::<f32>(&device, config, samples, stop),
                SampleFormat::I16 => run::<i16>(&device, config, samples, stop),
                SampleFormat::I32 => run::<i32>(&device, config, samples, stop),
                SampleFormat::U16 => run::<u16>(&device, config, samples, stop),
                _ => Err(PlayError::Device),
            }
        }
    }

    /// Builds a stream on `device`, plays `samples` once, and waits until they have been handed to the
    /// device, `stop` is set or a limit (the clip's length and a second) has passed.
    fn run<T>(
        device: &Device,
        config: StreamConfig,
        samples: Vec<f32>,
        stop: &StopSignal,
    ) -> Result<(), PlayError>
    where
        T: SizedSample + FromSample<f32> + Send + 'static,
    {
        let seconds = samples.len() as f64
            / (f64::from(config.sample_rate) * f64::from(config.channels.max(1)));
        let limit = Duration::from_secs_f64(seconds + 1.0);
        let finished = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&finished);
        let mut position = 0_usize;
        let stream = device
            .build_output_stream(
                config,
                move |out: &mut [T], _| {
                    for slot in out.iter_mut() {
                        match samples.get(position) {
                            Some(value) => {
                                *slot = T::from_sample(*value);
                                position += 1;
                            }
                            None => {
                                *slot = T::from_sample(0.0_f32);
                                signal.store(true, Ordering::SeqCst);
                            }
                        }
                    }
                },
                |_error| {
                    // A device that goes away mid-clip ends it through the limit; its name is
                    // never logged.
                },
                None,
            )
            .map_err(|_| PlayError::Device)?;
        stream.play().map_err(|_| PlayError::Device)?;
        let started = Instant::now();
        while !finished.load(Ordering::SeqCst) && !stop.requested() && started.elapsed() < limit {
            std::thread::sleep(Duration::from_millis(20));
        }
        // The last samples are still in the device's buffer.
        if finished.load(Ordering::SeqCst) && !stop.requested() {
            std::thread::sleep(Duration::from_millis(150));
        }
        drop(stream);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A fake backend with a fixed list that records what it was asked to play.
    struct Fake {
        outputs: Vec<AudioOutput>,
        played: Mutex<Vec<(String, usize)>>,
        fail: Option<PlayError>,
    }

    impl Fake {
        fn new(outputs: &[(&str, &str)]) -> Self {
            Self {
                outputs: outputs
                    .iter()
                    .map(|(id, name)| AudioOutput {
                        id: (*id).to_owned(),
                        name: (*name).to_owned(),
                    })
                    .collect(),
                played: Mutex::new(Vec::new()),
                fail: None,
            }
        }
    }

    impl OutputBackend for Fake {
        fn outputs(&self) -> Vec<AudioOutput> {
            self.outputs.clone()
        }
        fn play(&self, output_id: &str, clip: &Clip, _: &StopSignal) -> Result<(), PlayError> {
            if let Some(error) = self.fail {
                return Err(error);
            }
            if !self.outputs.iter().any(|output| output.id == output_id) {
                return Err(PlayError::NoSuchOutput);
            }
            self.played
                .lock()
                .unwrap()
                .push((output_id.to_owned(), clip.samples.len()));
            Ok(())
        }
    }

    fn pcm(samples: &[i16]) -> String {
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    fn request(samples: &[i16]) -> PlayClipRequest {
        PlayClipRequest {
            output_id: "FAKE:speakers".to_owned(),
            sample_rate: 48_000,
            channels: 1,
            pcm: pcm(samples),
        }
    }

    #[test]
    fn given_a_fake_device_list_when_listed_then_each_output_appears_once_with_its_name() {
        let fake = Fake::new(&[
            ("a", "FAKE Built-in speakers"),
            ("b", "FAKE Headphones"),
            ("a", "FAKE Built-in speakers again"),
            ("", "FAKE no id"),
            ("c", "   "),
        ]);
        let list = list_outputs(&fake);
        assert_eq!(
            list.iter()
                .map(|o| (o.id.as_str(), o.name.as_str()))
                .collect::<Vec<_>>(),
            vec![("a", "FAKE Built-in speakers"), ("b", "FAKE Headphones")]
        );
    }

    #[test]
    fn given_many_outputs_when_listed_then_the_list_is_bounded() {
        let many: Vec<(String, String)> = (0..100)
            .map(|n| (format!("id{n}"), format!("FAKE {n}")))
            .collect();
        let pairs: Vec<(&str, &str)> = many.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        assert_eq!(list_outputs(&Fake::new(&pairs)).len(), MAX_OUTPUTS);
    }

    #[test]
    fn given_an_output_on_the_wire_when_serialized_then_the_fields_are_camel_case() {
        let json = serde_json::to_value(AudioOutput {
            id: "x".into(),
            name: "FAKE".into(),
        })
        .unwrap();
        assert_eq!(json, serde_json::json!({"id": "x", "name": "FAKE"}));
    }

    #[test]
    fn given_a_request_with_an_unknown_key_when_parsed_then_it_is_refused() {
        let ok = serde_json::json!({"outputId":"o","sampleRate":48000,"channels":1,"pcm":""});
        assert!(serde_json::from_value::<PlayClipRequest>(ok).is_ok());
        let extra =
            serde_json::json!({"outputId":"o","sampleRate":48000,"channels":1,"pcm":"","name":"x"});
        assert!(serde_json::from_value::<PlayClipRequest>(extra).is_err());
        let snake = serde_json::json!({"output_id":"o","sample_rate":48000,"channels":1,"pcm":""});
        assert!(serde_json::from_value::<PlayClipRequest>(snake).is_err());
    }

    #[test]
    fn given_16_bit_pcm_when_decoded_then_the_samples_are_scaled_to_unit_range() {
        let clip = decode_clip(&request(&[0, 16384, -16384, 32767, -32768])).unwrap();
        assert_eq!(clip.sample_rate, 48_000);
        assert_eq!(clip.channels, 1);
        assert_eq!(clip.samples[0], 0.0);
        assert_eq!(clip.samples[1], 0.5);
        assert_eq!(clip.samples[2], -0.5);
        assert!((clip.samples[3] - 0.999_97).abs() < 1e-4);
        assert_eq!(clip.samples[4], -1.0);
    }

    #[test]
    fn given_a_bad_request_when_decoded_then_it_is_refused_with_its_reason() {
        let good = request(&[1, 2, 3, 4]);
        let with = |change: &dyn Fn(&mut PlayClipRequest)| {
            let mut r = PlayClipRequest {
                output_id: good.output_id.clone(),
                sample_rate: good.sample_rate,
                channels: good.channels,
                pcm: good.pcm.clone(),
            };
            change(&mut r);
            decode_clip(&r).unwrap_err()
        };
        assert_eq!(with(&|r| r.output_id.clear()), ClipError::BadOutput);
        assert_eq!(
            with(&|r| r.output_id = "x".repeat(MAX_TEXT + 1)),
            ClipError::BadOutput
        );
        assert_eq!(with(&|r| r.sample_rate = 100), ClipError::BadRate);
        assert_eq!(with(&|r| r.sample_rate = 1_000_000), ClipError::BadRate);
        assert_eq!(with(&|r| r.channels = 0), ClipError::BadChannels);
        assert_eq!(with(&|r| r.channels = 3), ClipError::BadChannels);
        assert_eq!(with(&|r| r.pcm.clear()), ClipError::Empty);
        assert_eq!(
            with(&|r| r.pcm = "!!not base64!!".into()),
            ClipError::BadPcm
        );
        // An odd number of bytes for a mono 16-bit clip, and a stereo clip with half a frame.
        assert_eq!(
            with(&|r| r.pcm = base64::engine::general_purpose::STANDARD.encode([1u8, 2, 3])),
            ClipError::BadPcm
        );
        assert_eq!(
            with(&|r| {
                r.channels = 2;
                r.pcm = pcm(&[1, 2, 3]);
            }),
            ClipError::BadPcm
        );
    }

    #[test]
    fn given_a_clip_over_the_limit_when_decoded_then_it_is_refused_before_it_is_decoded() {
        let long = "A".repeat(MAX_CLIP_FRAMES * usize::from(MAX_CHANNELS) * 4);
        let mut r = request(&[1]);
        r.pcm = long;
        assert_eq!(decode_clip(&r).unwrap_err(), ClipError::TooLong);
        // Just over the frame limit for mono (within the base64 text limit for stereo).
        let frames = MAX_CLIP_FRAMES + 1;
        let mut r = request(&vec![0i16; frames]);
        assert_eq!(decode_clip(&r).unwrap_err(), ClipError::TooLong);
        r.pcm = pcm(&vec![0i16; MAX_CLIP_FRAMES]);
        assert!(decode_clip(&r).is_ok());
    }

    #[test]
    fn given_a_mono_clip_when_converted_to_stereo_at_the_same_rate_then_each_frame_is_copied() {
        let clip = Clip {
            sample_rate: 48_000,
            channels: 1,
            samples: vec![0.1, 0.2, 0.3],
        };
        assert_eq!(
            convert_for_device(&clip, 48_000, 2),
            vec![0.1, 0.1, 0.2, 0.2, 0.3, 0.3]
        );
    }

    #[test]
    fn given_a_stereo_clip_when_converted_then_channels_map_by_position() {
        let clip = Clip {
            sample_rate: 48_000,
            channels: 2,
            samples: vec![0.2, 0.4, 0.6, 0.8],
        };
        let average = convert_for_device(&clip, 48_000, 1);
        assert_eq!(average.len(), 2);
        assert!((average[0] - 0.3).abs() < 1e-6 && (average[1] - 0.7).abs() < 1e-6);
        assert_eq!(
            convert_for_device(&clip, 48_000, 2),
            vec![0.2, 0.4, 0.6, 0.8]
        );
        // A device with more channels: the first two carry the sound, the rest are silent.
        assert_eq!(
            convert_for_device(&clip, 48_000, 4),
            vec![0.2, 0.4, 0.0, 0.0, 0.6, 0.8, 0.0, 0.0]
        );
    }

    #[test]
    fn given_a_different_device_rate_when_converted_then_the_length_scales_and_the_shape_is_kept() {
        let ramp: Vec<f32> = (0..480).map(|n| n as f32 / 480.0).collect();
        let clip = Clip {
            sample_rate: 48_000,
            channels: 1,
            samples: ramp,
        };
        let down = convert_for_device(&clip, 24_000, 1);
        assert_eq!(down.len(), 240);
        assert!(down.windows(2).all(|pair| pair[1] >= pair[0]));
        let up = convert_for_device(&clip, 96_000, 1);
        assert_eq!(up.len(), 960);
        assert!(up.windows(2).all(|pair| pair[1] >= pair[0]));
        assert_eq!(
            convert_for_device(
                &Clip {
                    sample_rate: 8000,
                    channels: 1,
                    samples: Vec::new()
                },
                48_000,
                2
            ),
            Vec::<f32>::new()
        );
    }

    #[test]
    fn given_a_chosen_output_when_played_then_the_backend_gets_that_output_and_the_whole_clip() {
        let fake = Fake::new(&[
            ("FAKE:speakers", "FAKE Speakers"),
            ("FAKE:headphones", "FAKE Headphones"),
        ]);
        let mut r = request(&[1, 2, 3, 4]);
        r.output_id = "FAKE:headphones".into();
        play_clip(&fake, &r).unwrap();
        assert_eq!(
            fake.played.lock().unwrap().as_slice(),
            &[("FAKE:headphones".to_owned(), 4)]
        );
    }

    #[test]
    fn given_an_output_that_is_gone_or_a_device_that_fails_when_played_then_the_reason_is_reported()
    {
        let fake = Fake::new(&[("FAKE:speakers", "FAKE Speakers")]);
        let mut gone = request(&[1, 2]);
        gone.output_id = "FAKE:unplugged".into();
        assert_eq!(
            play_clip(&fake, &gone),
            Err(PlayClipError::Failed(PlayError::NoSuchOutput))
        );
        let mut broken = Fake::new(&[("FAKE:speakers", "FAKE Speakers")]);
        broken.fail = Some(PlayError::Device);
        assert_eq!(
            play_clip(&broken, &request(&[1, 2])),
            Err(PlayClipError::Failed(PlayError::Device))
        );
        assert_eq!(
            play_clip(
                &fake,
                &PlayClipRequest {
                    channels: 5,
                    ..request(&[1])
                }
            ),
            Err(PlayClipError::Refused(ClipError::BadChannels))
        );
    }

    #[test]
    fn given_a_stop_when_nothing_plays_then_it_is_harmless_and_the_next_clip_still_plays() {
        stop_clip();
        let fake = Fake::new(&[("FAKE:speakers", "FAKE Speakers")]);
        play_clip(&fake, &request(&[1, 2, 3])).unwrap();
        assert_eq!(fake.played.lock().unwrap().len(), 1);
    }

    /// A backend whose clip plays until it is told to stop, and says that it was.
    struct Blocking {
        started: std::sync::atomic::AtomicBool,
        ended_by_stop: std::sync::atomic::AtomicBool,
    }

    impl OutputBackend for Blocking {
        fn outputs(&self) -> Vec<AudioOutput> {
            Vec::new()
        }
        fn play(&self, _: &str, _: &Clip, stop: &StopSignal) -> Result<(), PlayError> {
            self.started.store(true, Ordering::SeqCst);
            while !stop.requested() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            self.ended_by_stop.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    fn blocking() -> Blocking {
        Blocking {
            started: std::sync::atomic::AtomicBool::new(false),
            ended_by_stop: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn wait_until(what: &std::sync::atomic::AtomicBool) {
        let begun = std::time::Instant::now();
        while !what.load(Ordering::SeqCst) {
            assert!(
                begun.elapsed() < std::time::Duration::from_secs(5),
                "timed out"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn given_a_clip_playing_when_another_is_played_then_the_first_ends_and_the_second_plays() {
        let player = Player::new();
        let first = blocking();
        let second = Fake::new(&[("FAKE:speakers", "FAKE Speakers")]);
        std::thread::scope(|scope| {
            let playing = scope.spawn(|| play_clip_on(&player, &first, &request(&[1, 2, 3])));
            wait_until(&first.started);
            play_clip_on(&player, &second, &request(&[4, 5, 6])).unwrap();
            assert_eq!(playing.join().unwrap(), Ok(()));
        });
        assert!(first.ended_by_stop.load(Ordering::SeqCst));
        assert_eq!(second.played.lock().unwrap().len(), 1);
    }

    #[test]
    fn given_a_clip_playing_when_stopped_then_it_ends_and_the_next_clip_is_not_stopped() {
        let player = Player::new();
        let first = blocking();
        std::thread::scope(|scope| {
            let playing = scope.spawn(|| play_clip_on(&player, &first, &request(&[1, 2, 3])));
            wait_until(&first.started);
            player.stop();
            assert_eq!(playing.join().unwrap(), Ok(()));
        });
        assert!(first.ended_by_stop.load(Ordering::SeqCst));
        // A stop leaves nothing set: the next clip starts and is not ended at once.
        let next = Fake::new(&[("FAKE:speakers", "FAKE Speakers")]);
        let signal_check = player.begin();
        assert!(!signal_check.requested());
        play_clip_on(&player, &next, &request(&[1, 2])).unwrap();
        assert_eq!(next.played.lock().unwrap().len(), 1);
    }

    #[test]
    fn given_a_device_with_too_many_channels_when_converted_then_nothing_is_made() {
        let clip = Clip {
            sample_rate: 48_000,
            channels: 1,
            samples: vec![0.5; 4800],
        };
        assert!(convert_for_device(&clip, 192_000, MAX_DEVICE_CHANNELS + 1).is_empty());
        assert!(convert_for_device(&clip, 192_000, 32).is_empty());
        assert!(convert_for_device(&clip, 192_000, 0).is_empty());
        assert_eq!(
            convert_for_device(&clip, 48_000, MAX_DEVICE_CHANNELS).len(),
            4800 * usize::from(MAX_DEVICE_CHANNELS)
        );
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn given_a_platform_with_no_backend_when_listed_then_there_are_no_outputs() {
        assert!(list_outputs(&PlatformOutputs).is_empty());
        assert_eq!(
            play_clip(&PlatformOutputs, &request(&[1, 2])),
            Err(PlayClipError::Failed(PlayError::NoSuchOutput))
        );
    }
}
