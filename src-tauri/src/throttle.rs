//! A gentle wait after repeated wrong secrets: when unlocking, when opening
//! the vault with its recovery key, and when opening a backup. Every try
//! already costs a slow key derivation; this only slows guessing through the
//! app on this device. A copy of the vault, or a backup, can be guessed at
//! elsewhere without it.
//!
//! The counts are kept in a small file beside the vault, so that closing and
//! reopening myCarlos does not start them again. It holds only how many wrong
//! tries there were and when the last one was; whoever can change files in
//! the app's folder can remove it, which only undoes the wait.

use crate::vault::{atomic_bytes, read_bounded_regular_file};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

/// How a try went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A passphrase or recovery key that does not open it.
    Wrong,
    /// It opened, and it is the only vault this device has: whoever did it has the vault anyway,
    /// so the counts are cleared.
    Right,
    /// It opened, and the device holds other vaults too. Opening this one gives no access to the
    /// others, so the wrong tries that were counted stay (they may well have been guesses at
    /// another vault's passphrase), and only this try's own count is taken back, as for
    /// [`Outcome::Neither`] (#562 review F1). The wait then only ends with time ([`FORGIVE_MS`]).
    RightWithOthers,
    /// Something else: a typo in a key's check characters, a storage error.
    Neither,
}

/// A try under way, as `begin` counted it: when the wrong try before it
/// was, when it began, and how many clears the count had then.
#[derive(Clone, Copy, Debug)]
pub struct Try {
    before: u64,
    at: u64,
    clears: u64,
    /// The count as it was stored before this try was added (not what still stood: taking the
    /// try back must not forgive the same quiet time a second time).
    failures_before: u32,
    /// The count this try left. Tries begun in the same millisecond share `at`, so the time alone
    /// cannot tell whether another has counted since; the count can.
    failures_after: u32,
}

/// What a secret was tried for. Each is counted apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attempt {
    Unlock,
    RecoveryKey,
    Backup,
    /// The key or passphrase of a person's handover file (#695). Apart from `Backup`: a right
    /// handover secret says nothing of guesses at a backup's.
    Handover,
}

/// Wrong tries in a row before any wait.
pub const FREE_TRIES: u32 = 5;
/// How much each further wrong try adds to the wait.
const STEP_MS: u64 = 5_000;
/// The longest wait.
pub const LONGEST_WAIT_MS: u64 = 60_000;
/// The counts file is a few dozen bytes; anything much larger is not it.
const MAX_FILE_BYTES: usize = 4 * 1024;
/// How long without a wrong try forgives one wrong try that is still counted. The device holds a
/// count that a right passphrase cannot clear once there are several vaults (a right one for
/// vault B says nothing of guesses at vault A), so time is what lets an owner who mistyped start
/// again. It is far longer than the longest wait: a guess every minute only ever climbs.
pub const FORGIVE_MS: u64 = 15 * 60 * 1000;

/// The wait before the next try after `failures` wrong ones in a row: none
/// for the first few, then 5 seconds more for each, up to a minute.
pub fn wait_after(failures: u32) -> u64 {
    if failures < FREE_TRIES {
        return 0;
    }
    (u64::from(failures - FREE_TRIES + 1) * STEP_MS).min(LONGEST_WAIT_MS)
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Count {
    failures: u32,
    last_failure_ms: u64,
    /// How many times the count was cleared. Another copy of myCarlos open
    /// at the same time shares the file, and a count cleared more often
    /// than the other copy knows of is the newer one.
    clears: u64,
}

impl Count {
    /// The wrong tries that still count at `now_ms`: one is forgiven for every [`FORGIVE_MS`]
    /// since the last one. Not stored: only a new wrong try writes it down, from this value.
    fn standing(&self, now_ms: u64) -> u32 {
        let forgiven = now_ms.saturating_sub(self.last_failure_ms) / FORGIVE_MS;
        self.failures
            .saturating_sub(u32::try_from(forgiven).unwrap_or(u32::MAX))
    }

    /// This run's count and the file's, taken together: whichever was
    /// cleared since the other wins; otherwise the higher count and the
    /// later time, so that no copy's wrong tries are lost, nor this run's
    /// when the file could not be written. A time in the file past `now_ms`
    /// is from before the clock was set back: this run's own time, already
    /// brought back to then, is kept over it, even when the file could not
    /// take it.
    fn with(self, kept: Count, now_ms: u64) -> Count {
        match self.clears.cmp(&kept.clears) {
            Ordering::Less => kept,
            Ordering::Greater => self,
            Ordering::Equal => Count {
                failures: self.failures.max(kept.failures),
                last_failure_ms: if kept.last_failure_ms > now_ms && self != Count::default() {
                    self.last_failure_ms
                } else {
                    self.last_failure_ms.max(kept.last_failure_ms)
                },
                clears: self.clears,
            },
        }
    }

    /// Cleared, unless there is nothing to clear.
    fn clear(&mut self) {
        if self.failures != 0 || self.last_failure_ms != 0 {
            *self = Count {
                clears: self.clears.wrapping_add(1),
                ..Count::default()
            };
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Counts {
    unlock: Count,
    recovery_key: Count,
    backup: Count,
    /// Absent from a file written before #695: read as no wrong tries.
    handover: Count,
}

impl Counts {
    fn of(&mut self, attempt: Attempt) -> &mut Count {
        match attempt {
            Attempt::Unlock => &mut self.unlock,
            Attempt::RecoveryKey => &mut self.recovery_key,
            Attempt::Backup => &mut self.backup,
            Attempt::Handover => &mut self.handover,
        }
    }

    fn with(self, kept: Counts, now_ms: u64) -> Counts {
        Counts {
            unlock: self.unlock.with(kept.unlock, now_ms),
            recovery_key: self.recovery_key.with(kept.recovery_key, now_ms),
            backup: self.backup.with(kept.backup, now_ms),
            handover: self.handover.with(kept.handover, now_ms),
        }
    }
}

/// Where the DEVICE's wrong-try counts are kept (#357): `attempts.json` directly in the app's local
/// data folder, beside the vault registry, and not inside `vault-home`. With several vaults the wait
/// is about the device, not one vault, and `vault-home` is the folder a vault backup tool may copy:
/// restoring it must not reset (or restore an old) wait.
pub fn counts_path(data_dir: &Path) -> PathBuf {
    data_dir.join("attempts.json")
}

/// Where the counts were kept before #357: inside Main's `vault-home`.
fn legacy_counts_path(data_dir: &Path) -> PathBuf {
    data_dir.join("vault-home").join("attempts.json")
}

/// Brings the counts from the old place to the new one, once: copies a readable old file, never
/// deletes it, and never replaces a file already at the new place (that one is newer; the write
/// itself refuses to overwrite, so a copy of myCarlos started at the same moment cannot lose its
/// counts to this one). A file that is missing, not a plain file, too big or not counts is not
/// copied, which only starts the count again (the counts are a gentle wait, not a secret). Failures
/// are ignored for the same reason.
///
/// **Downgrade limit:** an older build used after this one keeps writing the OLD file, which this
/// build no longer reads; going back to this build later finds the new file (older counts) and does
/// not copy again. So a downgrade and an upgrade can restore an old, shorter wait. It only undoes a
/// gentle wait on the same device, never opens a vault.
pub fn migrate_counts(data_dir: &Path) {
    let new = counts_path(data_dir);
    if std::fs::symlink_metadata(&new).is_ok() {
        return;
    }
    let Ok(data) = read_bounded_regular_file(&legacy_counts_path(data_dir), MAX_FILE_BYTES) else {
        return;
    };
    let Ok(counts) = serde_json::from_slice::<Counts>(&data) else {
        return;
    };
    if let Ok(bytes) = serde_json::to_vec(&counts) {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        // DisallowOverwrite: the rename fails rather than replace a file that appeared meanwhile.
        let _ = atomicwrites::AtomicFile::new(&new, atomicwrites::DisallowOverwrite)
            .write_with_options(|file| std::io::Write::write_all(file, &bytes), options);
    }
}

pub struct AttemptThrottle {
    /// Where the counts are kept; `None` keeps them for this run only.
    path: Option<PathBuf>,
    /// This run's counts, as last read or changed.
    counts: Mutex<Counts>,
}

impl AttemptThrottle {
    /// Reads nothing yet: the file is read each time the counts are needed,
    /// not while the app starts.
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            counts: Mutex::new(Counts::default()),
        }
    }

    /// How many milliseconds are left before `attempt` may be tried again,
    /// if it must wait.
    pub fn wait(&self, attempt: Attempt, now_ms: u64) -> Option<u64> {
        let mut counts = self.lock(now_ms);
        self.left(&mut counts, attempt, now_ms)
    }

    /// Starts a try at `attempt`, unless it must wait: it is counted as
    /// wrong at once, under the same lock as the check, so that tries sent
    /// together cannot all pass the check before any is counted. `settle`
    /// then says how it went.
    pub fn begin(&self, attempt: Attempt, now_ms: u64) -> Result<Try, u64> {
        let mut counts = self.lock(now_ms);
        if let Some(left) = self.left(&mut counts, attempt, now_ms) {
            return Err(left);
        }
        let count = counts.of(attempt);
        // From what still stands: the forgiveness time has earned is taken off before this try is
        // added, so a long quiet spell is not lost by the next wrong try.
        let failures = count.standing(now_ms).saturating_add(1);
        let started = Try {
            before: count.last_failure_ms,
            at: now_ms,
            clears: count.clears,
            failures_before: count.failures,
            failures_after: failures,
        };
        count.failures = failures;
        count.last_failure_ms = now_ms;
        self.keep(&counts);
        Ok(started)
    }

    /// How a try started by `begin` went: a wrong secret stays counted, the
    /// right one clears the count, and anything else (a typo, a storage
    /// error) is taken back off it, with the time of the wrong try before
    /// it, unless a later try has counted since. A count cleared since the
    /// try began no longer holds it, and is left alone.
    pub fn settle(&self, attempt: Attempt, started: Try, outcome: Outcome, now_ms: u64) {
        match outcome {
            Outcome::Wrong => {}
            Outcome::Right => self.succeeded(attempt, now_ms),
            Outcome::RightWithOthers | Outcome::Neither => {
                let mut counts = self.lock(now_ms);
                let count = counts.of(attempt);
                if count.clears != started.clears {
                    return;
                }
                if count.last_failure_ms == started.at && count.failures == started.failures_after {
                    // No later try has counted (not even one begun in the same millisecond, which
                    // would have raised the count): the count is put back as it was stored.
                    count.failures = started.failures_before;
                    count.last_failure_ms = started.before;
                } else if count.last_failure_ms.saturating_sub(started.at) < FORGIVE_MS {
                    count.failures = count.failures.saturating_sub(1);
                }
                // Otherwise a later try began a quarter of an hour or more after this one, when
                // forgiveness had already taken this try's count off the stored one (`begin` adds
                // to what still stands). Taking it off again would take off the later try's.
                // Conservative: only the latest wrong try's time is kept, so with two later tries
                // the first of them close to this one, this try's count can stay one too many. That
                // errs toward more waiting, never toward an extra guess.
                self.keep(&counts);
            }
        }
    }

    /// A wrong secret was given for `attempt`.
    #[cfg(test)]
    pub fn failed(&self, attempt: Attempt, now_ms: u64) {
        let mut counts = self.lock(now_ms);
        let count = counts.of(attempt);
        count.failures = count.failures.saturating_add(1);
        count.last_failure_ms = now_ms;
        self.keep(&counts);
    }

    /// The vault the counts were about is gone or replaced (created, erased
    /// or restored): its counts go with it. A backup's count stays.
    pub fn forget_vault(&self, now_ms: u64) {
        let mut counts = self.lock(now_ms);
        let before = *counts;
        counts.unlock.clear();
        counts.recovery_key.clear();
        if *counts != before {
            self.keep(&counts);
        }
    }

    /// The wait left for `attempt`. A clock set back behind the last wrong
    /// try moves that try to now, so that the wait counts down from now,
    /// rather than never. A clock before 1970 reads as 0 and is not known:
    /// there is no wait then, rather than one that never ends.
    fn left(&self, counts: &mut Counts, attempt: Attempt, now_ms: u64) -> Option<u64> {
        if now_ms == 0 {
            return None;
        }
        let count = counts.of(attempt);
        if now_ms < count.last_failure_ms {
            count.last_failure_ms = now_ms;
            self.keep(counts);
        }
        let count = *counts.of(attempt);
        let until = count
            .last_failure_ms
            .saturating_add(wait_after(count.standing(now_ms)));
        let left = until.saturating_sub(now_ms);
        (left > 0).then_some(left)
    }

    /// The right secret was given for `attempt`, and this is the only vault the device holds
    /// ([`Outcome::Right`]; with others it is [`Outcome::RightWithOthers`], which clears nothing).
    /// Opening the vault, by its passphrase or its recovery key, clears both counts: whoever did it
    /// has the vault anyway.
    pub fn succeeded(&self, attempt: Attempt, now_ms: u64) {
        let mut counts = self.lock(now_ms);
        let before = *counts;
        match attempt {
            Attempt::Unlock | Attempt::RecoveryKey => {
                counts.unlock.clear();
                counts.recovery_key.clear();
            }
            Attempt::Backup => counts.backup.clear(),
            Attempt::Handover => counts.handover.clear(),
        }
        if *counts != before {
            self.keep(&counts);
        }
    }

    /// The counts, with the file's as it is now: another copy of myCarlos
    /// open at the same time may have changed it. A file that cannot be
    /// read (missing, damaged, a link, or not a plain file) leaves this
    /// run's counts as they are.
    fn lock(&self, now_ms: u64) -> MutexGuard<'_, Counts> {
        let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(kept) = self.read() {
            *counts = counts.with(kept, now_ms);
        }
        counts
    }

    fn read(&self) -> Option<Counts> {
        let data = read_bounded_regular_file(self.path.as_ref()?, MAX_FILE_BYTES).ok()?;
        serde_json::from_slice(&data).ok()
    }

    /// Written as the vault's own files are: private to the user, staged
    /// beside and renamed over, and the folder synced where the system
    /// allows, so that neither a torn write nor a power cut brings back an
    /// earlier count. A failure to write keeps the counts for this run only.
    fn keep(&self, counts: &Counts) {
        let Some(path) = &self.path else {
            return;
        };
        if let Ok(data) = serde_json::to_vec(counts) {
            let _ = atomic_bytes(path, &data);
        }
    }
}

#[cfg(test)]
// Tests remove files on purpose, to simulate damage and loss (#71).
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use std::fs;

    fn kept(path: &std::path::Path) -> Counts {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn the_first_few_wrong_tries_wait_for_nothing_then_a_little_more_each() {
        for failures in 0..FREE_TRIES {
            assert_eq!(wait_after(failures), 0);
        }
        assert_eq!(wait_after(5), 5_000);
        assert_eq!(wait_after(6), 10_000);
        assert_eq!(wait_after(16), LONGEST_WAIT_MS);
        assert_eq!(wait_after(u32::MAX), LONGEST_WAIT_MS);
    }

    #[test]
    fn a_wait_counts_from_the_last_wrong_try_and_ends() {
        let throttle = AttemptThrottle::new(None);
        for _ in 0..FREE_TRIES {
            assert_eq!(throttle.wait(Attempt::Unlock, 1_000), None);
            throttle.failed(Attempt::Unlock, 1_000);
        }
        assert_eq!(throttle.wait(Attempt::Unlock, 1_000), Some(5_000));
        assert_eq!(throttle.wait(Attempt::Unlock, 4_000), Some(2_000));
        assert_eq!(throttle.wait(Attempt::Unlock, 6_000), None);
        // Other secrets are counted apart.
        assert_eq!(throttle.wait(Attempt::Backup, 1_000), None);
        assert_eq!(throttle.wait(Attempt::RecoveryKey, 1_000), None);
    }

    #[test]
    fn handover_tries_are_counted_apart_from_a_backups() {
        let throttle = AttemptThrottle::new(None);
        for _ in 0..FREE_TRIES {
            throttle.failed(Attempt::Handover, 1_000);
            throttle.failed(Attempt::Backup, 1_000);
        }
        assert_eq!(throttle.wait(Attempt::Handover, 1_000), Some(5_000));
        // A right handover secret clears its own count, not a backup's guesses (#695).
        throttle.succeeded(Attempt::Handover, 2_000);
        assert_eq!(throttle.wait(Attempt::Handover, 2_000), None);
        assert_eq!(throttle.wait(Attempt::Backup, 2_000), Some(4_000));
    }

    #[test]
    fn a_counts_file_from_before_handovers_were_counted_still_reads() {
        let backup = serde_json::to_value(Count::default()).unwrap();
        let old = serde_json::json!({ "unlock": backup, "recoveryKey": backup, "backup": backup });
        let counts: Counts = serde_json::from_value(old).unwrap();
        assert_eq!(counts, Counts::default());
    }

    #[test]
    fn a_clock_set_back_counts_the_wait_down_from_then() {
        let throttle = AttemptThrottle::new(None);
        for _ in 0..FREE_TRIES {
            throttle.failed(Attempt::Backup, 1_000_000);
        }
        // Set back minutes: the wait is as long as the count calls for, and
        // then over, not stuck until the clock catches up.
        assert_eq!(throttle.wait(Attempt::Backup, 10_000), Some(5_000));
        assert_eq!(throttle.wait(Attempt::Backup, 12_000), Some(3_000));
        assert_eq!(throttle.wait(Attempt::Backup, 15_000), None);
    }

    #[test]
    fn a_clock_set_back_is_not_undone_by_a_file_that_could_not_be_written() {
        // The file still holds a time from before the clock went back, as
        // when it could not take the time this run brought back to then.
        let kept = Count {
            failures: 6,
            last_failure_ms: 1_000_000,
            clears: 0,
        };
        let brought_back = Count {
            last_failure_ms: 5_000,
            ..kept
        };
        assert_eq!(brought_back.with(kept, 6_000).last_failure_ms, 5_000);
        // A run that knows nothing yet takes the file's time, and brings it
        // back itself.
        assert_eq!(Count::default().with(kept, 6_000), kept);
        // With the clock right, the later time wins as before.
        assert_eq!(
            brought_back.with(kept, 2_000_000).last_failure_ms,
            1_000_000
        );
    }

    #[test]
    fn a_try_that_began_before_a_clear_does_not_uncount_one_after_it() {
        let throttle = AttemptThrottle::new(None);
        let early = throttle.begin(Attempt::Unlock, 1_000).unwrap();
        throttle.succeeded(Attempt::Unlock, 1_000);
        throttle.begin(Attempt::Unlock, 2_000).unwrap();
        // The early try turns out neither: the later one stays counted.
        throttle.settle(Attempt::Unlock, early, Outcome::Neither, 2_000);
        let mut counts = throttle.lock(2_000);
        assert_eq!(counts.of(Attempt::Unlock).failures, 1);
    }

    #[test]
    fn a_wrong_try_begun_in_the_same_millisecond_stays_counted() {
        for others in [Outcome::Neither, Outcome::RightWithOthers] {
            // Two tries, the wrong one second, in either order of settling.
            for wrong_settles_first in [true, false] {
                let throttle = AttemptThrottle::new(None);
                let other = throttle.begin(Attempt::RecoveryKey, 1_000).unwrap();
                let wrong = throttle.begin(Attempt::RecoveryKey, 1_000).unwrap();
                if wrong_settles_first {
                    throttle.settle(Attempt::RecoveryKey, wrong, Outcome::Wrong, 1_000);
                    throttle.settle(Attempt::RecoveryKey, other, others, 1_000);
                } else {
                    throttle.settle(Attempt::RecoveryKey, other, others, 1_000);
                    throttle.settle(Attempt::RecoveryKey, wrong, Outcome::Wrong, 1_000);
                }
                let mut counts = throttle.lock(1_000);
                assert_eq!(counts.of(Attempt::RecoveryKey).failures, 1, "{others:?}");
            }
            // Three in one millisecond: the two others taken back, the wrong one still counted.
            let throttle = AttemptThrottle::new(None);
            let first = throttle.begin(Attempt::RecoveryKey, 1_000).unwrap();
            let second = throttle.begin(Attempt::RecoveryKey, 1_000).unwrap();
            let wrong = throttle.begin(Attempt::RecoveryKey, 1_000).unwrap();
            throttle.settle(Attempt::RecoveryKey, wrong, Outcome::Wrong, 1_000);
            throttle.settle(Attempt::RecoveryKey, second, others, 1_000);
            throttle.settle(Attempt::RecoveryKey, first, others, 1_000);
            let mut counts = throttle.lock(1_000);
            assert_eq!(counts.of(Attempt::RecoveryKey).failures, 1, "{others:?}");
        }
        // Tries that were all neither, in one millisecond, still leave nothing counted.
        let throttle = AttemptThrottle::new(None);
        let first = throttle.begin(Attempt::Unlock, 1_000).unwrap();
        let second = throttle.begin(Attempt::Unlock, 1_000).unwrap();
        throttle.settle(Attempt::Unlock, second, Outcome::Neither, 1_000);
        throttle.settle(Attempt::Unlock, first, Outcome::Neither, 1_000);
        let mut counts = throttle.lock(1_000);
        assert_eq!(
            (
                counts.of(Attempt::Unlock).failures,
                counts.of(Attempt::Unlock).last_failure_ms
            ),
            (0, 0)
        );
    }

    #[test]
    fn a_clock_that_cannot_be_read_does_not_shut_the_patient_out() {
        let throttle = AttemptThrottle::new(None);
        for _ in 0..FREE_TRIES + 3 {
            throttle.failed(Attempt::Unlock, 1_000);
        }
        // Before 1970 the clock reads as 0, and would never move on.
        assert_eq!(throttle.wait(Attempt::Unlock, 0), None);
        assert!(throttle.begin(Attempt::Unlock, 0).is_ok());
        assert!(throttle.wait(Attempt::Unlock, 1_000).is_some());
    }

    #[test]
    fn tries_sent_together_are_each_counted_before_they_run() {
        let throttle = AttemptThrottle::new(None);
        // Five begun at once, none settled yet: the sixth must wait.
        let mut begun = Vec::new();
        for _ in 0..FREE_TRIES {
            begun.push(throttle.begin(Attempt::Unlock, 1_000).unwrap());
        }
        assert!(matches!(throttle.begin(Attempt::Unlock, 1_000), Err(5_000)));
        // A try that was neither right nor wrong is taken back off.
        throttle.settle(Attempt::Unlock, begun[0], Outcome::Neither, 1_000);
        let right = throttle.begin(Attempt::Unlock, 1_000).unwrap();
        throttle.settle(Attempt::Unlock, right, Outcome::Right, 1_000);
        assert_eq!(throttle.wait(Attempt::Unlock, 1_000), None);
    }

    #[test]
    fn a_try_neither_right_nor_wrong_does_not_start_the_wait_again() {
        let throttle = AttemptThrottle::new(None);
        for _ in 0..FREE_TRIES {
            throttle.failed(Attempt::RecoveryKey, 1_000);
        }
        // The wait ends at 6 seconds; a typo at 7 must not start another.
        assert_eq!(throttle.wait(Attempt::RecoveryKey, 7_000), None);
        let typo = throttle.begin(Attempt::RecoveryKey, 7_000).unwrap();
        throttle.settle(Attempt::RecoveryKey, typo, Outcome::Neither, 7_000);
        assert_eq!(throttle.wait(Attempt::RecoveryKey, 7_000), None);
    }

    #[test]
    fn a_new_or_replaced_vault_starts_its_counts_again() {
        let throttle = AttemptThrottle::new(None);
        for attempt in [Attempt::Unlock, Attempt::RecoveryKey, Attempt::Backup] {
            for _ in 0..FREE_TRIES {
                throttle.failed(attempt, 1_000);
            }
        }
        throttle.forget_vault(1_000);
        assert_eq!(throttle.wait(Attempt::Unlock, 1_000), None);
        assert_eq!(throttle.wait(Attempt::RecoveryKey, 1_000), None);
        assert_eq!(throttle.wait(Attempt::Backup, 1_000), Some(5_000));
    }

    #[test]
    fn opening_the_vault_clears_its_counts_and_leaves_the_backups() {
        let throttle = AttemptThrottle::new(None);
        for attempt in [Attempt::Unlock, Attempt::RecoveryKey, Attempt::Backup] {
            for _ in 0..FREE_TRIES {
                throttle.failed(attempt, 1_000);
            }
        }
        throttle.succeeded(Attempt::RecoveryKey, 1_000);
        assert_eq!(throttle.wait(Attempt::Unlock, 1_000), None);
        assert_eq!(throttle.wait(Attempt::RecoveryKey, 1_000), None);
        assert_eq!(throttle.wait(Attempt::Backup, 1_000), Some(5_000));
        throttle.succeeded(Attempt::Backup, 1_000);
        assert_eq!(throttle.wait(Attempt::Backup, 1_000), None);
    }

    #[test]
    fn the_counts_move_beside_the_registry_once_and_the_old_file_stays() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        let old = data.join("vault-home").join("attempts.json");
        fs::create_dir_all(old.parent().unwrap()).unwrap();
        let before = AttemptThrottle::new(Some(old.clone()));
        for _ in 0..FREE_TRIES + 1 {
            before.failed(Attempt::Unlock, 1_000);
        }
        migrate_counts(data);
        // The device's counts are now beside the registry, with the same wrong tries.
        assert_eq!(counts_path(data), data.join("attempts.json"));
        assert_eq!(kept(&counts_path(data)).unlock.failures, 6);
        let moved = AttemptThrottle::new(Some(counts_path(data)));
        assert_eq!(moved.wait(Attempt::Unlock, 1_000), Some(10_000));
        // The old file is not deleted (nothing is, by the app), and a second call changes nothing.
        assert!(old.exists());
        moved.failed(Attempt::Unlock, 2_000);
        migrate_counts(data);
        assert_eq!(kept(&counts_path(data)).unlock.failures, 7);
    }

    #[test]
    fn an_old_file_that_is_not_counts_or_not_a_plain_file_is_not_moved_and_a_new_file_wins() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        let old = data.join("vault-home").join("attempts.json");
        fs::create_dir_all(old.parent().unwrap()).unwrap();
        // Not counts.
        fs::write(&old, b"scribble").unwrap();
        migrate_counts(data);
        assert!(!counts_path(data).exists());
        // Too big.
        fs::write(&old, vec![b' '; MAX_FILE_BYTES + 1]).unwrap();
        migrate_counts(data);
        assert!(!counts_path(data).exists());
        // A link in the old place.
        #[cfg(unix)]
        {
            let target = data.join("elsewhere.json");
            fs::write(&target, br#"{"unlock":{"failures":9}}"#).unwrap();
            fs::remove_file(&old).unwrap();
            std::os::unix::fs::symlink(&target, &old).unwrap();
            migrate_counts(data);
            assert!(!counts_path(data).exists());
            fs::remove_file(&old).unwrap();
        }
        // A file already at the new place is newer and is left alone.
        fs::write(&old, br#"{"unlock":{"failures":9}}"#).unwrap();
        fs::write(counts_path(data), br#"{"unlock":{"failures":2}}"#).unwrap();
        migrate_counts(data);
        assert_eq!(kept(&counts_path(data)).unlock.failures, 2);
    }

    #[test]
    fn closing_and_reopening_does_not_start_the_count_again() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("attempts.json");
        let throttle = AttemptThrottle::new(Some(path.clone()));
        for _ in 0..FREE_TRIES + 1 {
            throttle.failed(Attempt::Unlock, 1_000);
        }
        drop(throttle);
        let reopened = AttemptThrottle::new(Some(path.clone()));
        assert_eq!(reopened.wait(Attempt::Unlock, 1_000), Some(10_000));
        // It holds counts and times only, and only its owner can read it.
        assert_eq!(kept(&path).unlock.failures, 6);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // A file that does not read starts from nothing, rather than failing.
        fs::write(&path, b"not json").unwrap();
        assert_eq!(
            AttemptThrottle::new(Some(path)).wait(Attempt::Unlock, 1_000),
            None
        );
    }

    #[test]
    fn the_right_secret_clears_the_count_on_disk_too() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("attempts.json");
        let throttle = AttemptThrottle::new(Some(path.clone()));
        for _ in 0..FREE_TRIES {
            throttle.failed(Attempt::Unlock, 1_000);
        }
        let right = throttle.begin(Attempt::Unlock, 7_000).unwrap();
        throttle.settle(Attempt::Unlock, right, Outcome::Right, 7_000);
        let on_disk = kept(&path).unlock;
        assert_eq!((on_disk.failures, on_disk.last_failure_ms), (0, 0));
        assert_eq!(
            AttemptThrottle::new(Some(path)).wait(Attempt::Unlock, 7_000),
            None
        );
    }

    #[test]
    fn two_copies_open_at_once_neither_lose_nor_bring_back_a_count() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("attempts.json");
        let first = AttemptThrottle::new(Some(path.clone()));
        let second = AttemptThrottle::new(Some(path.clone()));
        // The second knew of no tries; its own does not write over the
        // first's five.
        for _ in 0..FREE_TRIES {
            first.failed(Attempt::Unlock, 1_000);
        }
        second.failed(Attempt::Unlock, 1_000);
        assert_eq!(kept(&path).unlock.failures, FREE_TRIES + 1);
        assert_eq!(first.wait(Attempt::Unlock, 1_000), Some(10_000));
        // Cleared in one, cleared in the other: the second's six do not
        // come back with its next try.
        first.succeeded(Attempt::Unlock, 1_000);
        assert_eq!(second.wait(Attempt::Unlock, 1_000), None);
        second.failed(Attempt::Unlock, 2_000);
        assert_eq!(kept(&path).unlock.failures, 1);
        assert_eq!(first.wait(Attempt::Unlock, 2_000), None);
    }

    #[test]
    fn counts_that_cannot_be_written_last_for_the_run() {
        let temp = tempfile::tempdir().unwrap();
        // No vault home yet: the file cannot be written.
        let throttle = AttemptThrottle::new(Some(temp.path().join("none").join("attempts.json")));
        for _ in 0..FREE_TRIES {
            throttle.failed(Attempt::Unlock, 1_000);
        }
        assert_eq!(throttle.wait(Attempt::Unlock, 1_000), Some(5_000));
    }

    #[cfg(unix)]
    #[test]
    fn only_a_plain_file_is_read_and_a_fifo_does_not_hang_the_app() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("attempts.json");
        // A link to counts elsewhere is not followed.
        let elsewhere = temp.path().join("elsewhere.json");
        let writer = AttemptThrottle::new(Some(elsewhere.clone()));
        for _ in 0..FREE_TRIES {
            writer.failed(Attempt::Unlock, 1_000);
        }
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        assert_eq!(
            AttemptThrottle::new(Some(path.clone())).wait(Attempt::Unlock, 1_000),
            None
        );
        // A FIFO in its place is not opened for a read that never ends.
        fs::remove_file(&path).unwrap();
        assert!(std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success());
        assert_eq!(
            AttemptThrottle::new(Some(path.clone())).wait(Attempt::Unlock, 1_000),
            None
        );
        // Nor is an oversized file.
        fs::remove_file(&path).unwrap();
        fs::write(&path, vec![b' '; MAX_FILE_BYTES + 1]).unwrap();
        assert_eq!(
            AttemptThrottle::new(Some(path)).wait(Attempt::Unlock, 1_000),
            None
        );
    }

    // ---- several vaults (#562 review F1): a right passphrase for one vault clears nothing ------

    /// A try that opened a vault when the device holds others: the wrong tries stay counted, the
    /// try itself is not one of them.
    #[test]
    fn a_right_secret_among_several_vaults_clears_nothing_and_does_not_count_itself() {
        let throttle = AttemptThrottle::new(None);
        for _ in 0..FREE_TRIES {
            throttle.failed(Attempt::Unlock, 1_000);
        }
        // The next try is held off by the wait, whoever types the passphrase.
        assert!(throttle.begin(Attempt::Unlock, 2_000).is_err());
        // After the wait, a right passphrase for another vault is let through...
        let right = throttle.begin(Attempt::Unlock, 7_000).unwrap();
        throttle.settle(Attempt::Unlock, right, Outcome::RightWithOthers, 7_000);
        // ...and leaves the five wrong tries (and when the last was) as they were.
        let counts = *throttle.counts.lock().unwrap();
        assert_eq!(
            (counts.unlock.failures, counts.unlock.last_failure_ms),
            (FREE_TRIES, 1_000)
        );
        // So the very next wrong try is the sixth, not the first: the wait is back.
        throttle.failed(Attempt::Unlock, 7_000);
        assert_eq!(throttle.wait(Attempt::Unlock, 7_000), Some(10_000));
    }

    /// The attack in the review: five guesses at A, a right passphrase for B, again and again. The
    /// wait must never fall back to nothing however many right ones come between.
    #[test]
    fn guesses_at_one_vault_are_not_forgiven_by_opening_another_again_and_again() {
        let throttle = AttemptThrottle::new(None);
        let start = 1_000;
        let mut now = start;
        // A try that waits out whatever wait is running, as a patient attacker does.
        let patiently = |now: &mut u64| loop {
            match throttle.begin(Attempt::Unlock, *now) {
                Ok(started) => return started,
                Err(left) => *now += left,
            }
        };
        for _round in 0..6 {
            for _ in 0..FREE_TRIES {
                let guess = patiently(&mut now);
                throttle.settle(Attempt::Unlock, guess, Outcome::Wrong, now);
            }
            // Vault B's own passphrase: a right one, which opens B and says nothing of A.
            let right = patiently(&mut now);
            throttle.settle(Attempt::Unlock, right, Outcome::RightWithOthers, now);
        }
        // Thirty guesses were made. Before the fix the right passphrase cleared the count each
        // round, so every round had five free guesses and the whole run took no time at all. Now
        // the count only grows: guess k waits (k - 5) steps up to a minute, so 30 guesses cost
        // 5 + 10 + ... + 60 seconds, then a minute each: over twenty minutes.
        assert_eq!(
            throttle.counts.lock().unwrap().unlock.failures,
            6 * FREE_TRIES
        );
        assert!(
            now - start >= 1_200_000,
            "the guesses were made to wait: {} ms",
            now - start
        );
    }

    /// The owner who is alone on the device keeps what they had: a right passphrase clears.
    #[test]
    fn a_right_secret_on_a_device_with_one_vault_still_clears_the_counts() {
        let throttle = AttemptThrottle::new(None);
        for _ in 0..FREE_TRIES + 3 {
            throttle.failed(Attempt::Unlock, 1_000);
        }
        let right = throttle.begin(Attempt::Unlock, 100_000).unwrap();
        throttle.settle(Attempt::Unlock, right, Outcome::Right, 100_000);
        let counts = *throttle.counts.lock().unwrap();
        assert_eq!(
            (counts.unlock.failures, counts.unlock.last_failure_ms),
            (0, 0)
        );
    }

    #[test]
    fn a_wrong_try_is_forgiven_for_every_quiet_quarter_of_an_hour() {
        let throttle = AttemptThrottle::new(None);
        for _ in 0..FREE_TRIES + 2 {
            throttle.failed(Attempt::Unlock, 1_000);
        }
        // Seven wrong tries: the wait after the last is 15 seconds.
        assert_eq!(throttle.wait(Attempt::Unlock, 1_000), Some(15_000));
        // One quarter of an hour on, six still stand; two quarters on, five: a new try is let
        // through, and is the sixth at most.
        let later = 1_000 + 2 * FORGIVE_MS;
        assert_eq!(throttle.wait(Attempt::Unlock, later), None);
        let begun = throttle.begin(Attempt::Unlock, later).unwrap();
        let counts = *throttle.counts.lock().unwrap();
        // The count written down is what stood plus this try (7 - 2 + 1), not 8.
        assert_eq!(counts.unlock.failures, 6);
        // Taken back (a typo), it is put back as it was written, not forgiven a second time.
        throttle.settle(Attempt::Unlock, begun, Outcome::Neither, later);
        let counts = *throttle.counts.lock().unwrap();
        assert_eq!(
            (counts.unlock.failures, counts.unlock.last_failure_ms),
            (FREE_TRIES + 2, 1_000)
        );
    }

    #[test]
    fn a_try_left_open_past_a_forgiveness_step_does_not_take_a_later_tries_count_off() {
        let throttle = AttemptThrottle::new(None);
        let early = throttle.begin(Attempt::Unlock, 1_000).unwrap();
        // The first try is still open when, a quarter of an hour on, forgiveness has taken its
        // count off and a second try begins and is counted.
        let later_at = 1_000 + FORGIVE_MS;
        let _later = throttle.begin(Attempt::Unlock, later_at).unwrap();
        assert_eq!(throttle.counts.lock().unwrap().unlock.failures, 1);
        throttle.settle(Attempt::Unlock, early, Outcome::Neither, later_at + 1);
        // The second try's wrong count stands: it is not taken off a second time.
        assert_eq!(throttle.counts.lock().unwrap().unlock.failures, 1);
    }

    #[test]
    fn a_try_left_open_less_than_a_forgiveness_step_is_still_taken_back_off() {
        let throttle = AttemptThrottle::new(None);
        let early = throttle.begin(Attempt::Unlock, 1_000).unwrap();
        let _later = throttle
            .begin(Attempt::Unlock, 1_000 + FORGIVE_MS - 1)
            .unwrap();
        assert_eq!(throttle.counts.lock().unwrap().unlock.failures, 2);
        throttle.settle(Attempt::Unlock, early, Outcome::Neither, 1_000 + FORGIVE_MS);
        assert_eq!(throttle.counts.lock().unwrap().unlock.failures, 1);
    }

    #[test]
    fn a_long_quiet_spell_forgives_everything_and_never_underflows() {
        let throttle = AttemptThrottle::new(None);
        for _ in 0..FREE_TRIES + 15 {
            throttle.failed(Attempt::Unlock, 1_000);
        }
        assert_eq!(throttle.wait(Attempt::Unlock, 1_000), Some(LONGEST_WAIT_MS));
        // A year on: nothing stands, and a clock far ahead is no trouble.
        let year = 1_000 + 365 * 24 * 60 * 60 * 1000;
        assert_eq!(throttle.wait(Attempt::Unlock, year), None);
        throttle.begin(Attempt::Unlock, u64::MAX).unwrap();
        assert_eq!(throttle.counts.lock().unwrap().unlock.failures, 1);
    }

    /// The wait is not shortened by time inside it: forgiveness is a quarter of an hour apiece, and
    /// the longest wait is a minute.
    #[test]
    fn forgiveness_never_shortens_a_wait_that_is_running() {
        let throttle = AttemptThrottle::new(None);
        for _ in 0..FREE_TRIES + 15 {
            throttle.failed(Attempt::Unlock, 1_000);
        }
        assert_eq!(throttle.wait(Attempt::Unlock, 1_000), Some(LONGEST_WAIT_MS));
        assert_eq!(
            throttle.wait(Attempt::Unlock, 1_000 + LONGEST_WAIT_MS - 1),
            Some(1)
        );
        const {
            assert!(LONGEST_WAIT_MS < FORGIVE_MS);
        }
    }
}
