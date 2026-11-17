//! The start of a model helper that warms its summary prefix (design v2 §6, addendum v3 B, step
//! 4b): the control line, the saved prefix's sealed memfd (Linux) or pipe (Windows) for "in", the
//! pipe the helper hands its warm prefix back through for "out", and the wait for `ready`.
//!
//! Ordering (M1, N1): no request byte is written before `ready`. The wait for `ready` (and, for
//! "out", for the pipe's end) is the hello loop's: bounded by the warm-stage limit and looking
//! every `CANCEL_POLL` whether the start is still wanted, so a lock or a cancel stops the helper
//! exactly as during a load. The save message is read on its own thread, bounded, and only one
//! message is taken: anything after it, or past the bound, means no save.

use super::*;
use crate::model_helper::{
    saved_prefix, Control, PrefixControl, PrefixMode, PrefixSource, CONTRACT,
};

/// Whether a start speaks the control line and waits for `ready` (the real helper and its stub
/// do; the test fakes do not), and which summary prefix it warms.
#[derive(Debug, Clone, Default)]
pub(crate) struct ControlPlan {
    pub(crate) prefix: Option<PrefixPlan>,
}

/// The summary prefix to warm at start.
#[derive(Debug, Clone)]
pub(crate) struct PrefixPlan {
    pub(crate) lang: String,
    pub(crate) max_sentences: u32,
    /// "in": the helper's message for a saved prefix, opened by the vault just now.
    pub(crate) saved: Option<Arc<Vec<u8>>>,
    /// "out": hand the warm prefix back for the app to keep.
    pub(crate) save: bool,
    /// The longest wait for `ready` after the hello.
    pub(crate) warm_limit: Duration,
}

impl PrefixPlan {
    fn mode(&self) -> PrefixMode {
        if self.saved.is_some() {
            PrefixMode::In
        } else if self.save {
            PrefixMode::Out
        } else {
            PrefixMode::Warm
        }
    }
}

/// How a start's warm stage went, for `model_runtime` to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PrefixOutcome {
    /// `ready` came: where the prefix came from, the first reason a saved one was not used, and
    /// in "out" mode the one message the helper handed back (if whole).
    Ready {
        source: PrefixSource,
        reject: Option<String>,
        saved: Option<Vec<u8>>,
    },
    /// The start failed before `ready` (exit, crash, limit, a refused line). `had_saved`: a saved
    /// prefix was given, so the caller deletes it and starts once more without one (N2).
    FailedBeforeReady { had_saved: bool },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Ready {
    ready: String,
    prefix_source: PrefixSource,
    #[serde(default)]
    cache_reject: Option<String>,
}

/// The app's ends of a start's prefix descriptors, and what the child gets.
#[derive(Default)]
pub(super) struct PrefixLink {
    /// "out": the read end, kept here.
    pub(super) out_read: Option<Box<dyn Read + Send>>,
    /// Linux: what the child gets as descriptors 4 ("in": the sealed memfd) and 5 ("out": the
    /// pipe's write end). This process's copies are closed right after the spawn.
    #[cfg(unix)]
    pub(super) child_in: Option<std::os::fd::OwnedFd>,
    #[cfg(unix)]
    pub(super) child_out: Option<std::os::fd::OwnedFd>,
    /// Windows: the pipe end duplicated into the suspended child, and for "in" the end the app
    /// writes the payload into after the child resumes (S-B).
    #[cfg(windows)]
    pub(super) child_end: Option<std::os::windows::io::OwnedHandle>,
    #[cfg(windows)]
    pub(super) in_write: Option<std::io::PipeWriter>,
}

/// The control line for `plan` (with the child's handle value on Windows).
pub(super) fn control_line(plan: &ControlPlan, handle: Option<u64>) -> String {
    Control {
        control: CONTRACT.to_owned(),
        prefix: plan.prefix.as_ref().map(|prefix| PrefixControl {
            lang: prefix.lang.clone(),
            max_sentences: prefix.max_sentences,
            mode: prefix.mode(),
            handle: if prefix.mode() == PrefixMode::Warm {
                None
            } else {
                handle
            },
        }),
    }
    .line()
}

/// Makes the descriptors (Linux) or pipe (Windows) `plan` needs.
pub(super) fn prepare(plan: &ControlPlan) -> std::io::Result<PrefixLink> {
    let mut link = PrefixLink::default();
    let Some(prefix) = &plan.prefix else {
        return Ok(link);
    };
    match prefix.mode() {
        PrefixMode::Warm => {}
        #[cfg(target_os = "linux")]
        PrefixMode::In => {
            let message = prefix
                .saved
                .as_deref()
                .map(Vec::as_slice)
                .unwrap_or_default();
            link.child_in = Some(sealed_copy(message)?);
        }
        #[cfg(target_os = "linux")]
        PrefixMode::Out => {
            let (read, write) = cloexec_pipe()?;
            link.out_read = Some(Box::new(std::fs::File::from(read)));
            link.child_out = Some(write);
        }
        #[cfg(windows)]
        PrefixMode::In => {
            let (read, write) = std::io::pipe()?;
            link.child_end = Some(read.into());
            link.in_write = Some(write);
        }
        #[cfg(windows)]
        PrefixMode::Out => {
            let (read, write) = std::io::pipe()?;
            link.child_end = Some(write.into());
            link.out_read = Some(Box::new(read));
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        _ => return Err(std::io::Error::from(std::io::ErrorKind::Unsupported)),
    }
    Ok(link)
}

/// A memfd holding `message`, sealed against every change, at offset 0 (the child shares the
/// offset with this copy).
#[cfg(target_os = "linux")]
fn sealed_copy(message: &[u8]) -> std::io::Result<std::os::fd::OwnedFd> {
    use std::io::{Seek, Write as _};
    use std::os::fd::{FromRawFd, OwnedFd};
    // SAFETY: a constant NUL-terminated name and flags; the descriptor is owned below.
    let fd = unsafe {
        libc::memfd_create(
            c"mycarlos-prefix".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: just made, owned by nobody else.
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    file.write_all(message)?;
    file.rewind()?;
    let all = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
    // SAFETY: a valid memfd made with sealing allowed.
    if unsafe {
        libc::fcntl(
            std::os::fd::AsRawFd::as_raw_fd(&file),
            libc::F_ADD_SEALS,
            all,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(OwnedFd::from(file))
}

/// A pipe whose both ends close on exec here (the child's copy is made by `dup2` in `bound`).
#[cfg(target_os = "linux")]
fn cloexec_pipe() -> std::io::Result<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
    use std::os::fd::{FromRawFd, OwnedFd};
    let mut fds = [0; 2];
    // SAFETY: a valid two-element out-array.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: both just made, owned by nobody else.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// Reads exactly one hand-back message from `read`: a u64 length within the bound, the bytes,
/// then the end of the pipe. `None` for no message (a save abandoned), a short or long one, or
/// anything after it.
fn read_one_message(mut read: Box<dyn Read + Send>) -> Option<Vec<u8>> {
    let mut length = [0u8; 8];
    read.read_exact(&mut length).ok()?;
    let length = u64::from_le_bytes(length);
    if length == 0 || length > saved_prefix::MAX_MESSAGE_BYTES as u64 {
        return None;
    }
    let mut message = Vec::with_capacity(length as usize);
    (&mut read).take(length).read_to_end(&mut message).ok()?;
    if message.len() as u64 != length {
        return None;
    }
    // Then the end: nothing after the one message is read or accepted.
    let mut after = [0u8; 1];
    matches!(read.read(&mut after), Ok(0)).then_some(message)
}

/// After the hello: waits for `ready` (and in "out" mode for the one message and the pipe's
/// end), bounded by the warm limit, looking every `CANCEL_POLL` whether the start is still
/// wanted. Nothing is written to the helper meanwhile.
pub(super) fn wait_ready(
    sidecar: &mut Sidecar,
    plan: &ControlPlan,
    out_read: Option<Box<dyn Read + Send>>,
    wanted: &dyn Fn() -> bool,
    outcome: &mut Option<PrefixOutcome>,
) -> Result<(), RunnerError> {
    let had_saved = plan
        .prefix
        .as_ref()
        .is_some_and(|prefix| prefix.saved.is_some());
    let limit = plan
        .prefix
        .as_ref()
        .map_or(Duration::from_secs(60), |prefix| prefix.warm_limit);
    let failed = |sidecar: &mut Sidecar, outcome: &mut Option<PrefixOutcome>, why: &str| {
        sidecar.stop();
        *outcome = Some(PrefixOutcome::FailedBeforeReady { had_saved });
        RunnerError::Start(why.to_owned())
    };
    let message = out_read.map(|read| {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(read_one_message(read));
        });
        receiver
    });
    let deadline = Instant::now() + limit;
    let ready = loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(failed(sidecar, outcome, "no ready in time"));
        }
        match sidecar.lines.recv_timeout(CANCEL_POLL.min(deadline - now)) {
            Ok(Ok(line)) => break line,
            Ok(Err(_)) => return Err(failed(sidecar, outcome, "cannot read its ready")),
            Err(RecvTimeoutError::Timeout) if !wanted() => {
                sidecar.stop();
                return Err(RunnerError::Cancelled);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(failed(sidecar, outcome, "ended before its ready"))
            }
        }
    };
    let Ok(ready) = serde_json::from_str::<Ready>(&ready) else {
        return Err(failed(sidecar, outcome, "ready not understood"));
    };
    if ready.ready != CONTRACT {
        return Err(failed(sidecar, outcome, "unknown ready"));
    }
    let saved = match message {
        None => None,
        Some(receiver) => loop {
            let now = Instant::now();
            if now >= deadline {
                // The save is abandoned; the start itself is fine.
                break None;
            }
            match receiver.recv_timeout(CANCEL_POLL.min(deadline - now)) {
                Ok(message) => break message,
                Err(RecvTimeoutError::Timeout) if !wanted() => {
                    sidecar.stop();
                    return Err(RunnerError::Cancelled);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break None,
            }
        },
    };
    *outcome = Some(PrefixOutcome::Ready {
        source: ready.prefix_source,
        reject: ready.cache_reject.map(|reject| cut(&reject, 32)),
        saved,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(bytes: Vec<u8>) -> Box<dyn Read + Send> {
        Box::new(std::io::Cursor::new(bytes))
    }

    #[test]
    fn exactly_one_bounded_message_is_taken_from_the_pipe() {
        let message = b"FAKE saved prefix".to_vec();
        let mut whole = (message.len() as u64).to_le_bytes().to_vec();
        whole.extend_from_slice(&message);
        assert_eq!(read_one_message(boxed(whole.clone())), Some(message));
        // Nothing (a save abandoned), a short message, trailing bytes, a zero or huge length.
        assert_eq!(read_one_message(boxed(Vec::new())), None);
        assert_eq!(
            read_one_message(boxed(whole[..whole.len() - 1].to_vec())),
            None
        );
        let mut longer = whole.clone();
        longer.push(0);
        assert_eq!(read_one_message(boxed(longer)), None);
        assert_eq!(read_one_message(boxed(0u64.to_le_bytes().to_vec())), None);
        assert_eq!(
            read_one_message(boxed(u64::MAX.to_le_bytes().to_vec())),
            None
        );
    }

    #[test]
    fn the_control_line_names_the_mode_and_a_handle_only_for_in_and_out() {
        let plan = |saved: bool, save: bool| ControlPlan {
            prefix: Some(PrefixPlan {
                lang: "en".to_owned(),
                max_sentences: 10,
                saved: saved.then(|| Arc::new(b"FAKE".to_vec())),
                save,
                warm_limit: Duration::from_secs(1),
            }),
        };
        let read = |line: String| serde_json::from_str::<Control>(&line).unwrap();
        assert_eq!(
            read(control_line(&ControlPlan::default(), Some(7))).prefix,
            None
        );
        let warm = read(control_line(&plan(false, false), Some(7)))
            .prefix
            .unwrap();
        assert_eq!((warm.mode, warm.handle), (PrefixMode::Warm, None));
        let into = read(control_line(&plan(true, false), Some(7)))
            .prefix
            .unwrap();
        assert_eq!((into.mode, into.handle), (PrefixMode::In, Some(7)));
        let out = read(control_line(&plan(false, true), None)).prefix.unwrap();
        assert_eq!((out.mode, out.handle), (PrefixMode::Out, None));
        // No document words, ever: only the locale and the cap.
        assert!(
            control_line(&plan(true, false), None).len() < crate::model_helper::MAX_CONTROL_BYTES
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_saved_prefix_goes_over_as_a_fully_sealed_memfd_read_from_its_start() {
        use std::os::fd::AsRawFd;
        let fd = sealed_copy(b"FAKE saved prefix").unwrap();
        let file = std::fs::File::from(fd);
        assert!(crate::model_runtime::sealed(&file));
        // SAFETY: lseek on a valid descriptor only reads its offset.
        assert_eq!(
            unsafe { libc::lseek(file.as_raw_fd(), 0, libc::SEEK_CUR) },
            0
        );
        let mut bytes = Vec::new();
        (&file).read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"FAKE saved prefix");
    }
}
