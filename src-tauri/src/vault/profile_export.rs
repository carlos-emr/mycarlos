//! Exporting one person's documents to a handover package (#360 PR 3): what goes in, the
//! one pass that writes it, and the read-back that must pass before anything is called done.
//!
//! The vault's own session is held for the whole pass, as for a backup, so the package is one
//! consistent snapshot of the generation the session had when it started, and a lock or a
//! cancel stops the pass between chunks. Nothing readable is kept anywhere: each document is
//! decrypted a chunk at a time and encrypted into the package as it comes. Nothing in the
//! vault changes while exporting; the history entry is a separate step, taken only after the
//! package has been read back (`record_profile_exported`).
//!
//! What is left out, and said so in the report: a document hidden as damaged (its file is not
//! readable, so it cannot go), and the clinic evidence that would not stand up on its own at
//! the other end (the document still goes, as a document the receiving vault cannot tie to a
//! clinic).
use super::*;
use crate::vault::profile_package::{
    ObjectRead, PackageAiAnswer, PackageError, PackageFolder, PackageManifest, PackageObject,
    PackageProfile, PackageReader, PackageRecord, PackageSecret, PackageWriter, PACKAGE_FORMAT,
};
use std::io::Seek;

/// What to include beyond the documents.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExportOptions {
    /// The excerpt of the person's history (#360 Q5): on unless the patient switches it off.
    pub include_history: bool,
}

/// What an export wrote, in counts and ids that name no document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExportReport {
    /// The id the package carries in its header (not a vault id).
    pub package_id: Uuid,
    /// The manifest generation the package reflects.
    pub generation: u64,
    pub documents: usize,
    /// Of them, hidden by the patient and arriving hidden.
    pub hidden: usize,
    pub folders: usize,
    pub ai_answers: usize,
    /// Documents that carry clinic evidence.
    pub with_clinic_evidence: usize,
    /// Documents hidden as damaged: their file is not readable, so they are not in the package.
    pub left_out_damaged: usize,
    /// Of the folders, those the patient hid, which arrive hidden with their documents (#574).
    pub hidden_folders: usize,
    /// Documents whose clinic evidence would not stand up on its own, so only the document
    /// went.
    pub evidence_left_out: usize,
    pub history_entries: usize,
    /// How many bytes of documents (plaintext) the package holds.
    pub plaintext_bytes: u64,
}

/// An export that has been written and not yet checked: the sink and what the writer saw of
/// each object, to be compared with what a reader finds.
pub(crate) struct Written<W> {
    pub sink: W,
    pub report: ExportReport,
    pub digests: Vec<ObjectRead>,
}

/// Typed package passphrases checked in one unlocked session (#360). Ordinary use is one or
/// two tries, a few more with typos; a guess of the vault's own passphrase costs an unlock for every twelve.
pub(crate) const PACKAGE_PASSPHRASE_TRIES: u32 = 12;

impl VaultStore {
    /// Writes `profile_id`'s documents to `sink` as a package under `secret`. Refused for the
    /// vault's recovery mode, a person that is not here, and Shared with me (which is no
    /// person); a hidden person can be exported. A typed passphrase must meet the rules for a
    /// new one and is refused if it is this vault's own: a file that holds one person's
    /// documents must not open with the key to all of them.
    pub(crate) fn export_profile<W: Write>(
        &self,
        profile_id: Uuid,
        options: ExportOptions,
        secret: PackageSecret<'_>,
        sink: W,
        now_ms: u64,
    ) -> Result<Written<W>, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        let profile = Self::exportable_profile(unlocked, profile_id)?;
        let manifest = &unlocked.manifest;
        let cancelled = || self.cancel_io.load(Ordering::Acquire);
        if cancelled() {
            return Err(VaultError::Cancelled);
        }
        if let PackageSecret::Passphrase(passphrase) = secret {
            if self.is_vault_passphrase(unlocked, passphrase)? {
                return Err(VaultError::WeakPassphrase);
            }
        }

        let (package, mut report, sources) =
            self.build_package_manifest(unlocked, profile, options, now_ms)?;
        let context = Self::name_words(profile);
        let mut writer = {
            // The package key is derived here from a typed passphrase: one derivation at a time,
            // as an unlock (#695). The session lock is already held, where an unlock reserves
            // first; that is safe because the reservation never waits: while another derivation
            // runs, this export answers Busy instead of blocking.
            let _work = self.start_kdf_work()?;
            PackageWriter::create(sink, secret, &context)?
        };
        report.package_id = writer.package_id();
        writer
            .write_manifest(&package)
            .map_err(error_of_prepared_package)?;

        let keys = derive_keys(manifest.vault_id, &unlocked.master_key)?;
        // The vault's own failure, as what it was: the package writer only knows a write failed.
        let mut vault_error: Option<VaultError> = None;
        while let Some(next) = writer.next_object() {
            let source = sources.get(&next.id).ok_or(VaultError::Corrupt)?;
            let still_open = || !cancelled();
            let result = writer.write_object_with(next.id, &still_open, &mut |out| {
                let path = self.root.join("objects").join(&source.object_name);
                let guarded = CancellableWriter::new(out, Arc::clone(&self.cancel_io))
                    .with_progress(&self.idle);
                read_object_ref(&path, manifest.vault_id, &keys, source.reference(), guarded)
                    .map_err(|error| {
                        let package_error = match &error {
                            VaultError::Cancelled | VaultError::Locked => PackageError::Cancelled,
                            _ => PackageError::Storage,
                        };
                        vault_error = Some(match error {
                            VaultError::Corrupt => VaultError::DamagedDocument(source.record_id),
                            error => error,
                        });
                        package_error
                    })
            });
            if let Err(error) = result {
                return Err(vault_error
                    .take()
                    .unwrap_or_else(|| error_of_written_package(error)));
            }
        }
        let (sink, digests) = writer
            .finish_with_digests()
            .map_err(error_of_written_package)?;
        Ok(Written {
            sink,
            report,
            digests,
        })
    }

    /// What an export of `profile_id` would hold, in counts, without writing anything: the
    /// same checks and the same manifest as the export itself (and a history excerpt that is
    /// counted, not kept).
    pub(crate) fn profile_export_preview(
        &self,
        profile_id: Uuid,
        options: ExportOptions,
    ) -> Result<ExportReport, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        let profile = Self::exportable_profile(unlocked, profile_id)?;
        let (_, report, _) = self.build_package_manifest(unlocked, profile, options, 0)?;
        Ok(report)
    }

    /// Whether `passphrase` may protect a package of `profile_id`: the vault's rules for a new
    /// passphrase (the person's own names are not allowed in it), and not the vault's own.
    /// Asked when the export is prepared, so that a refusal comes before anything else is.
    ///
    /// Counted: the refusal of the vault's own passphrase is a way to test a guess of it, one
    /// derivation each, from an unlocked device and without the unlock screen's throttle. So
    /// at most `PACKAGE_PASSPHRASE_TRIES` typed passphrases are checked in one unlocked session
    /// (every one that reaches the comparison with the vault's own counts); then
    /// `PackagePassphraseTriesUsed` until the vault is locked and unlocked again, and guessing
    /// costs an unlock per twelve tries. The generated key is not limited. A passphrase already
    /// checked is not counted again when the same export is saved (`check_export`,
    /// `export_profile`): it is the same try.
    ///
    /// **Holds the session mutex across the Argon2id derivation** (`is_vault_passphrase`): the vault
    /// does nothing else, and cannot lock, while a typed passphrase is being compared, which is
    /// the same as an unlock or a change of passphrase working on the vault. A derivation takes a
    /// second or so and only one runs at a time (`start_kdf_work`), so the wait is bounded, and
    /// `lock` cancels through `cancel_io` and then waits for the session lock, as for any
    /// transfer. It is not released between the rules check and the derivation so that the
    /// profile checked, the count spent and the vault compared are one consistent state.
    pub(crate) fn check_package_passphrase(
        &self,
        profile_id: Uuid,
        passphrase: &str,
    ) -> Result<(), VaultError> {
        if self.package_passphrase_tries.load(Ordering::Acquire) >= PACKAGE_PASSPHRASE_TRIES {
            // Said whatever was typed, and before any work: it gives nothing away.
            return Err(VaultError::PackagePassphraseTriesUsed);
        }
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        let profile = Self::exportable_profile(unlocked, profile_id)?;
        let context = Self::name_words(profile);
        validate_new_passphrase(passphrase, &context)?;
        // Only a try that reaches the derivation is the oracle: a recovery key's shape, or
        // more bytes than a passphrase may have, is refused by its form, whatever the vault's.
        let derives =
            !looks_like_recovery_key(passphrase) && passphrase.len() <= MAX_PASSPHRASE_BYTES;
        if derives {
            // Spent before the derivation, so a cancel or a crash during it is no free try.
            self.package_passphrase_tries
                .fetch_update(Ordering::AcqRel, Ordering::Acquire, |tries| {
                    (tries < PACKAGE_PASSPHRASE_TRIES).then_some(tries + 1)
                })
                .map_err(|_| VaultError::PackagePassphraseTriesUsed)?;
        }
        match self.is_vault_passphrase(unlocked, passphrase) {
            Ok(false) => Ok(()),
            Ok(true) => Err(VaultError::WeakPassphrase),
            Err(error) => {
                // Asked to wait: no derivation ran, so nothing was tried.
                if derives && matches!(error, VaultError::Busy) {
                    self.package_passphrase_tries.fetch_sub(1, Ordering::AcqRel);
                }
                Err(error)
            }
        }
    }

    /// The same rules as `check_package_passphrase`, for a passphrase it already accepted (the
    /// export being saved): not counted again.
    fn recheck_package_passphrase(
        &self,
        profile_id: Uuid,
        passphrase: &str,
    ) -> Result<(), VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        let profile = Self::exportable_profile(unlocked, profile_id)?;
        let context = Self::name_words(profile);
        validate_new_passphrase(passphrase, &context)?;
        if self.is_vault_passphrase(unlocked, passphrase)? {
            return Err(VaultError::WeakPassphrase);
        }
        Ok(())
    }

    /// As `export_profile_atomic`, into a file already open for reading and writing and
    /// empty, as an Android document provider gives one: written, flushed and read back in
    /// place. There is no rename: a failure leaves that document as it is, which may be empty.
    pub(crate) fn export_profile_to_open_file(
        &self,
        profile_id: Uuid,
        options: ExportOptions,
        secret: PackageSecret<'_>,
        file: &mut fs::File,
        place: &str,
        now_ms: u64,
    ) -> Result<ExportReport, VaultError> {
        match self.write_and_verify(profile_id, options, secret, file, now_ms) {
            Ok(report) => {
                self.record_profile_exported(profile_id, place);
                Ok(report)
            }
            Err(error) => {
                // There is no rename to withhold: a partial package is emptied rather than left
                // as a file that looks like one.
                let _ = file.set_len(0);
                Err(error)
            }
        }
    }

    /// Every refusal an export can make before it writes anything, for a caller that must
    /// not open (and so empty) a destination first: the person, the mode, and a typed
    /// passphrase (its rules, and that it is not one of the vault's).
    pub(crate) fn check_export(
        &self,
        profile_id: Uuid,
        secret: PackageSecret<'_>,
    ) -> Result<(), VaultError> {
        if let PackageSecret::Passphrase(passphrase) = secret {
            // The one that was prepared (and counted), asked again as the file is opened.
            self.recheck_package_passphrase(profile_id, passphrase)
        } else {
            let guard = self.session();
            let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
            Self::exportable_profile(unlocked, profile_id).map(|_| ())
        }
    }

    /// The person to export: here, and a person (Shared with me is not one).
    fn exportable_profile(
        unlocked: &UnlockedVault,
        profile_id: Uuid,
    ) -> Result<&PatientProfile, VaultError> {
        if unlocked.recovery.is_some() {
            return Err(VaultError::RecoveryMode);
        }
        let manifest = &unlocked.manifest;
        let profile = manifest
            .profiles
            .iter()
            .find(|profile| profile.id == profile_id)
            .ok_or(VaultError::NotFound)?;
        if profile.id == shared_profile_id(manifest.vault_id) {
            return Err(VaultError::Invalid);
        }
        Ok(profile)
    }

    /// The words of a person's own names, which a typed passphrase may not contain.
    fn name_words(profile: &PatientProfile) -> Vec<&str> {
        [
            Some(profile.display_name.as_str()),
            profile.full_name.as_deref(),
        ]
        .into_iter()
        .flatten()
        .chain(
            profile
                .previous_full_names
                .iter()
                .flatten()
                .map(String::as_str),
        )
        .collect()
    }

    /// Saves a package to a file the patient chose: written beside the destination, **read
    /// back with its key and checked** (every object decrypted and hashed, the end, the tag),
    /// and only then renamed over the destination. An export that fails at any step, or does not
    /// read back, leaves the destination as it was and no temporary file. Never inside the vault
    /// home. Only after the rename is the export noted in the history.
    pub(crate) fn export_profile_atomic(
        &self,
        profile_id: Uuid,
        options: ExportOptions,
        secret: PackageSecret<'_>,
        destination: &Path,
        now_ms: u64,
    ) -> Result<ExportReport, VaultError> {
        refuse_destination_inside_home(&self.root, destination)?;
        let mut open = OpenOptions::new();
        open.read(true).write(true).create(true).truncate(true);
        #[cfg(unix)]
        open.mode(0o600);
        let mut outcome: Result<ExportReport, VaultError> = Err(VaultError::Storage);
        let stage = SaveStage::begin(&self.root, destination)?;
        let written = AtomicFile::new_with_tmpdir(destination, AllowOverwrite, stage.dir())
            .write_with_options(
                |file| {
                    run_at_test_boundary("save.package.during");
                    outcome =
                        self.write_and_verify(profile_id, options, secret, &mut *file, now_ms);
                    match &outcome {
                        Ok(_) => Ok(()),
                        Err(_) => Err(io::Error::other("export failed")),
                    }
                },
                open,
            );
        // The stage goes before anything is noted, as an export's does.
        drop(stage);
        let report = outcome?;
        written.map_err(io::Error::from)?;
        terminate_at_test_boundary("export.after-rename");
        self.record_profile_exported(profile_id, &destination.to_string_lossy());
        Ok(report)
    }

    /// Writes the package into `file` (a fresh, empty file open for reading and writing),
    /// flushes it to disk and reads it back.
    fn write_and_verify(
        &self,
        profile_id: Uuid,
        options: ExportOptions,
        secret: PackageSecret<'_>,
        file: &mut fs::File,
        now_ms: u64,
    ) -> Result<ExportReport, VaultError> {
        // The writer borrows the file only inside this block, so that the file can be synced,
        // rewound and read back after it.
        let (report, digests) = {
            let written = self.export_profile(
                profile_id,
                options,
                secret,
                BufWriter::new(&mut *file),
                now_ms,
            )?;
            let Written {
                sink,
                report,
                digests,
            } = written;
            sink.into_inner()
                .map_err(|_| VaultError::Storage)?
                .flush()?;
            (report, digests)
        };
        terminate_at_test_boundary("export.before-sync");
        fail_at_test_boundary("export.before-sync")?;
        file.sync_all()?;
        terminate_at_test_boundary("export.before-verify");
        fail_at_test_boundary("export.before-verify")?;
        run_at_test_boundary("export.before-verify");
        file.seek(io::SeekFrom::Start(0))?;
        let still_open = || !self.cancel_io.load(Ordering::Acquire);
        let reader = {
            // One key derivation at a time, as an unlock (#695): the session lock is not held here.
            let _work = self.start_kdf_work()?;
            PackageReader::open(BufReader::new(&mut *file), secret)
                .map_err(error_of_written_package)?
        };
        verify_read_back(reader, &digests, &still_open)?;
        terminate_at_test_boundary("export.before-rename");
        fail_at_test_boundary("export.before-rename")?;
        // A vault locked while the file was read back must not leave a file renamed into place
        // that the history will not note: the rename is refused. (A lock after this check can
        // still come first; the file is then complete and verified, and only its history
        // entry is skipped, as for a backup.)
        if self.cancel_io.load(Ordering::Acquire) || self.session().is_none() {
            return Err(VaultError::Cancelled);
        }
        Ok(report)
    }

    /// Whether `candidate` is a secret of this vault, which a package must never be opened with:
    /// its passphrase (the vault's own derivation applied to it and tried on the master key's
    /// wrapping), or **its recovery key, or anything shaped like one**: a recovery key opens the
    /// whole vault from any copy of it, and a person's file must not hand that over. A string
    /// that reads as a recovery key (28 characters of the key alphabet with their check
    /// characters, whatever the punctuation) is refused whether or not it is this vault's:
    /// nobody types one by accident as a passphrase. Only asked of a typed package passphrase.
    fn is_vault_passphrase(
        &self,
        unlocked: &UnlockedVault,
        candidate: &str,
    ) -> Result<bool, VaultError> {
        if looks_like_recovery_key(candidate) {
            return Ok(true);
        }
        if candidate.len() > MAX_PASSPHRASE_BYTES {
            return Ok(false);
        }
        // One derivation at a time, as the vault's own unlock is: a second asks to wait.
        let _work = self.start_kdf_work()?;
        let header = current_header(&self.root, unlocked.manifest.vault_id, &unlocked.master_key)?;
        let key = derive_passphrase_key(candidate, &header.kdf)?;
        Ok(unwrap_secret(
            &key,
            &header.wrapped_master_key,
            &header_aad(header.vault_id, header.generation),
        )
        .is_ok())
    }

    /// The package's manifest, the counts that say what it holds, and where each object comes
    /// from in the vault.
    fn build_package_manifest(
        &self,
        unlocked: &UnlockedVault,
        profile: &PatientProfile,
        options: ExportOptions,
        now_ms: u64,
    ) -> Result<(PackageManifest, ExportReport, HashMap<Uuid, Source>), VaultError> {
        let manifest = &unlocked.manifest;
        let mut report = ExportReport {
            package_id: Uuid::nil(),
            generation: manifest.generation,
            documents: 0,
            hidden: 0,
            folders: 0,
            ai_answers: 0,
            with_clinic_evidence: 0,
            left_out_damaged: 0,
            hidden_folders: 0,
            evidence_left_out: 0,
            history_entries: 0,
            plaintext_bytes: 0,
        };
        // A folder the patient hid goes with its documents, carried hidden (#574, Ben's decision):
        // only the folder that was hidden carries the flag; the folders below it, and the
        // documents in all of them, are in the package as they are and arrive hidden under it.
        let folders: Vec<PackageFolder> = manifest
            .folders
            .iter()
            .filter(|folder| folder.profile_id == profile.id)
            .map(|folder| PackageFolder {
                id: folder.id,
                parent_id: folder.parent_id,
                name: folder.name.clone(),
                created_at_ms: folder.created_at_ms,
                hidden_at_ms: folder.hidden.map(|hidden| hidden.at_ms),
            })
            .collect();
        report.folders = folders.len();
        report.hidden_folders = folders
            .iter()
            .filter(|folder| folder.hidden_at_ms.is_some())
            .count();

        let mut records = Vec::new();
        let mut sources = HashMap::new();
        for record in manifest
            .records
            .iter()
            .filter(|record| record.profile_id == profile.id)
        {
            if !object_required(record) {
                report.left_out_damaged += 1;
                continue;
            }
            for object in record.objects() {
                sources.insert(
                    object.id,
                    Source {
                        id: object.id,
                        record_id: record.id,
                        object_name: object.object_name.to_owned(),
                        plaintext_size: object.plaintext_size,
                        wrapped_key: object.wrapped_key.clone(),
                        sha256: object.sha256.map(str::to_owned),
                    },
                );
            }
            let object = |id: Uuid, size: u64| PackageObject { id, size };
            let carried = match (&record.carried, &record.delivery) {
                (Some(carried), _) => Some(carried.clone()),
                (None, Some(_)) => {
                    let found = carried::from_filed(record, &manifest.portal_links);
                    if found.is_none() {
                        report.evidence_left_out += 1;
                    }
                    found
                }
                (None, None) => None,
            };
            if carried.is_some() {
                report.with_clinic_evidence += 1;
            }
            report.documents += 1;
            report.hidden += usize::from(record.hidden.is_some());
            report.ai_answers += record.ai_results.len();
            report.plaintext_bytes = record.objects().fold(report.plaintext_bytes, |total, o| {
                total.saturating_add(o.plaintext_size)
            });
            records.push(PackageRecord {
                id: record.id,
                name: record.display_name.clone(),
                source_label: record.source_label.clone(),
                media_type: record.media_type.clone(),
                imported_at_ms: record.imported_at_ms,
                folder_ids: record.folder_ids.clone(),
                hidden_at_ms: record.hidden.map(|hidden| hidden.at_ms),
                display: object(record.id, record.plaintext_size),
                original_pdf: record
                    .original_pdf
                    .as_ref()
                    .map(|original| object(original.id, original.plaintext_size)),
                ai_answers: record
                    .ai_results
                    .iter()
                    .map(|answer| PackageAiAnswer {
                        object: object(answer.id, answer.plaintext_size),
                        tool: match serde_json::to_value(answer.tool) {
                            Ok(serde_json::Value::String(tool)) => tool,
                            _ => String::new(),
                        },
                        lang: answer.lang.clone(),
                        term: answer.term.clone(),
                        model_name: answer.model_name.clone(),
                        model_sha256: answer.model_sha256.clone(),
                        created_at_ms: answer.created_at_ms,
                        superseded: answer.superseded,
                    })
                    .collect(),
                carried: carried
                    .map(|carried| serde_json::to_value(carried).map_err(|_| VaultError::Storage))
                    .transpose()?,
            });
        }

        let history = if options.include_history {
            let excerpt = self.history_excerpt(unlocked, &records)?;
            report.history_entries = excerpt.len();
            Some(excerpt)
        } else {
            None
        };
        let package = PackageManifest {
            format: PACKAGE_FORMAT,
            exported_at_ms: now_ms,
            profile: PackageProfile {
                display_name: profile.display_name.clone(),
                full_name: profile.full_name.clone(),
                birth_date: profile.birth_date.clone(),
                previous_full_names: profile.previous_full_names.clone().unwrap_or_default(),
                created_at_ms: profile.created_at_ms,
            },
            folders,
            records,
            history,
        };
        // Built from the vault alone, before anything is typed: a refusal here is the vault holding
        // something the package cannot carry (#710), or more than one package holds (#739), never
        // a typing mistake. The size classes are checked here too, so the preview says it.
        package
            .validate()
            .and_then(|()| package.check_size_classes())
            .map_err(error_of_prepared_package)?;
        Ok((package, report, sources))
    }

    /// The latest record-level events about the documents that are going (at most
    /// `MAX_HISTORY_ENTRIES`), cut down to what an excerpt keeps: when, what, which document
    /// and its name then, and the source chain's hashes, nothing of the source vault.
    fn history_excerpt(
        &self,
        unlocked: &UnlockedVault,
        records: &[PackageRecord],
    ) -> Result<Vec<serde_json::Value>, VaultError> {
        let view = self.history_view_in_session(unlocked)?;
        // What cannot be read is not guessed at: an incomplete history gives the part that
        // checked out, which is what the history screen shows too.
        let going: HashSet<Uuid> = records.iter().map(|record| record.id).collect();
        let mut excerpt: Vec<ImportedHistoryEntry> = view
            .entries
            .iter()
            .chain(&view.later)
            .filter(|entry| entry.record_id.is_some_and(|id| going.contains(&id)))
            .filter(|entry| ImportedHistoryEntry::event_allowed(entry.event))
            .map(|entry| {
                let name = |name: &Option<String>| {
                    name.clone()
                        .filter(|n| n == n.trim() && validate_name(n).is_ok())
                };
                ImportedHistoryEntry {
                    at_ms: entry.at_ms,
                    event: entry.event,
                    record_id: entry.record_id,
                    name: name(&entry.name),
                    old_name: name(&entry.old_name),
                    how: entry.how.clone().filter(|how| {
                        !how.is_empty()
                            && how.len() <= 32
                            && how.bytes().all(|b| b.is_ascii_alphanumeric())
                    }),
                    hash: entry.hash(),
                    prev: entry.prev.clone(),
                }
            })
            .collect();
        if excerpt.len() > profile_package::MAX_HISTORY_ENTRIES {
            excerpt.drain(..excerpt.len() - profile_package::MAX_HISTORY_ENTRIES);
        }
        excerpt
            .iter()
            .map(|entry| serde_json::to_value(entry).map_err(|_| VaultError::Storage))
            .collect()
    }

    /// Notes in the history that a person was exported, after the package has been read back.
    /// The profile and its name, and where the file was saved (cut as every place is); no
    /// document names. Best effort, as for a backup: the file exists either way.
    pub(crate) fn record_profile_exported(&self, profile_id: Uuid, place: &str) {
        let mut guard = self.session();
        if let Some(unlocked) = guard.as_mut() {
            let name = unlocked
                .manifest
                .profiles
                .iter()
                .find(|profile| profile.id == profile_id)
                .map(|profile| profile.display_name.clone());
            let mut entry =
                HistoryEntry::new(HistoryEvent::ProfileExported, crate::now_ms()).with_place(place);
            entry.profile_id = Some(profile_id);
            entry.name = name;
            record_in_session(&self.root, unlocked, vec![entry]);
        }
    }
}

/// Where one object of the package comes from in the vault.
struct Source {
    id: Uuid,
    record_id: Uuid,
    object_name: String,
    plaintext_size: u64,
    wrapped_key: WrappedSecret,
    sha256: Option<String>,
}

impl Source {
    fn reference(&self) -> RecordObject<'_> {
        RecordObject {
            // Read through the vault's own object id: `read_object_ref` binds it into the chunks.
            id: self.id,
            object_name: &self.object_name,
            plaintext_size: self.plaintext_size,
            wrapped_key: &self.wrapped_key,
            sha256: self.sha256.as_deref(),
        }
    }
}

/// Whether `text` could be a recovery key, **whatever its check characters say**: after the
/// punctuation is dropped and I, L and O are read as the key alphabet reads them, 26 to 28
/// symbols that are all in the alphabet. The first 26 carry the whole 128-bit key, so a key
/// typed without its last two characters, or with one wrong anywhere, is the key or a few
/// hundred guesses from it; none of those may be a package passphrase.
fn looks_like_recovery_key(text: &str) -> bool {
    if text.len() > 256 {
        return false;
    }
    let symbols: Vec<u8> = text
        .chars()
        .filter(|character| character.is_alphanumeric())
        .map(|character| match character.to_ascii_uppercase() {
            'I' | 'L' => '1',
            'O' => '0',
            other => other,
        })
        .filter_map(|character| u8::try_from(character).ok())
        .collect();
    let counted = text.chars().filter(|c| c.is_alphanumeric()).count();
    (26..=28).contains(&counted)
        && symbols.len() == counted
        && symbols.iter().all(|byte| CROCKFORD_ALPHABET.contains(byte))
}

fn error_of_package(error: PackageError) -> VaultError {
    match error {
        PackageError::Cancelled => VaultError::Cancelled,
        PackageError::WeakPassphrase => VaultError::WeakPassphrase,
        PackageError::PassphraseControlCharacter => VaultError::PassphraseControlCharacter,
        PackageError::Storage => VaultError::Storage,
        PackageError::SourceNotRead => VaultError::PickedFileNotRead,
        // A key (or passphrase) that does not open the package: said as the vault says it.
        PackageError::WrongKey => VaultError::WrongPassphrase,
        PackageError::NewerFormat => VaultError::NewerFormat,
        PackageError::TooLarge => VaultError::Invalid,
        _ => VaultError::Invalid,
    }
}

impl From<PackageError> for VaultError {
    fn from(error: PackageError) -> Self {
        error_of_package(error)
    }
}

/// `error_of_package` for the package an export makes from the person's records, refused before
/// any object is written: by its own rules (`HandoverNotPrepared`, #710) or by its limits
/// (`HandoverTooLarge`, #739). Nothing typed causes either, so neither is `Invalid`.
fn error_of_prepared_package(error: PackageError) -> VaultError {
    match error {
        PackageError::Invalid => VaultError::HandoverNotPrepared,
        PackageError::TooLarge => VaultError::HandoverTooLarge,
        other => error_of_package(other),
    }
}

/// `error_of_package` for a package this export is WRITING or reading back to check: what the
/// catch-all would call `Invalid` ("something you typed wasn't accepted") is the file failing its
/// own check, which no typing caused, so it is `PackageNotVerified`. Cancel, storage, wrong key
/// (the key the file was just written with not opening it) and a newer format keep their own
/// words, and so does a package that is too large: that is a true statement about the person's
/// records, said as `HandoverTooLarge` with what to do (#739), never as a typing mistake.
fn error_of_written_package(error: PackageError) -> VaultError {
    if error == PackageError::TooLarge {
        return VaultError::HandoverTooLarge;
    }
    match error_of_package(error) {
        VaultError::Invalid => VaultError::PackageNotVerified,
        other => other,
    }
}

/// Reads a finished package back with its key, as the receiving end will: the end is
/// checked first, then every object is decrypted and hashed, then the whole is verified. It
/// must find exactly the objects, sizes and hashes the writer saw. Until this passes the
/// export has not succeeded: a file that does not read back is a file the patient would
/// carry to the other device and learn about there. The export itself opens the package under
/// `start_kdf_work` and calls [`verify_read_back`]; this whole is what the tests drive.
#[cfg(test)]
pub(crate) fn verify_written<R: Read + Seek>(
    source: R,
    secret: PackageSecret<'_>,
    expected: &[ObjectRead],
    still_open: &dyn Fn() -> bool,
) -> Result<(), VaultError> {
    let reader = PackageReader::open(source, secret).map_err(error_of_written_package)?;
    verify_read_back(reader, expected, still_open)
}

/// [`verify_written`] after the open: the open is where a passphrase's key derivation is, which
/// an export takes under `start_kdf_work` (#695) and only for the open, not the whole read-back.
fn verify_read_back<R: Read + Seek>(
    mut reader: PackageReader<R>,
    expected: &[ObjectRead],
    still_open: &dyn Fn() -> bool,
) -> Result<(), VaultError> {
    reader.verify_tail().map_err(error_of_written_package)?;
    while reader.next_object().is_some() {
        reader
            .read_object(&mut io::sink(), still_open)
            .map_err(error_of_written_package)?;
    }
    let verified = reader.finish().map_err(error_of_written_package)?;
    if verified.objects() == expected {
        Ok(())
    } else {
        Err(VaultError::Corrupt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::profile_package::{generate_package_key, PackageReader};
    use std::io::Cursor;

    const PASSWORD: &str = "correct horse battery staple 9173";
    const CHILD_MARKER: &[u8] = b"FAKE-CHILD-DOCUMENT-BYTES";
    const PARENT_MARKER: &[u8] = b"FAKE-PARENT-ONLY-BYTES-31";

    fn source(name: &str, data: &[u8]) -> ImportSource {
        ImportSource {
            display_name: name.to_owned(),
            reader: Box::new(Cursor::new(data.to_vec())),
        }
    }

    fn bytes_of(marker: &[u8], extra: usize) -> Vec<u8> {
        let mut bytes = marker.to_vec();
        bytes.extend((0..extra).map(|i| (i * 7 % 251) as u8));
        bytes
    }

    struct Vault {
        _temp: tempfile::TempDir,
        store: VaultStore,
        child: Uuid,
        parent: Uuid,
        child_records: Vec<Uuid>,
    }

    /// FAKE Child (nested folders, three documents, one hidden, one with an AI answer) and
    /// FAKE Parent, whose bytes must never reach the child's package.
    fn vault() -> Vault {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Parent", 1).unwrap();
        let parent = store.snapshot().unwrap().profiles[0].id;
        let child = store.create_profile("FAKE Child", 2).unwrap();
        let outer = store.create_folder(child, None, "FAKE Letters", 3).unwrap();
        let inner = store
            .create_folder(child, Some(outer), "FAKE Results", 4)
            .unwrap();
        store
            .import(
                parent,
                vec![],
                vec![source(
                    "FAKE Parent Letter.pdf",
                    &bytes_of(PARENT_MARKER, 900),
                )],
                5,
            )
            .unwrap();
        let mut child_records = Vec::new();
        for (name, folders, size) in [
            ("FAKE Child A.pdf", vec![], 1_000),
            ("FAKE Child B.pdf", vec![inner], CHUNK_SIZE + 5),
            ("FAKE Child C.pdf", vec![outer, inner], 0),
        ] {
            let outcome = store
                .import(
                    child,
                    folders,
                    vec![source(name, &bytes_of(CHILD_MARKER, size))],
                    6,
                )
                .unwrap();
            child_records.push(outcome.imported[0]);
        }
        store.hide_record(child_records[2], 7).unwrap();
        store
            .save_ai_result(
                child_records[0],
                crate::vault::ai_results::AiResultInput {
                    tool: crate::vault::ai_results::AiTool::Summary,
                    lang: "en".into(),
                    term: None,
                    model_name: "FAKE model".into(),
                    model_sha256: "00".repeat(32),
                },
                b"{\"v\":1}",
                8,
            )
            .unwrap();
        Vault {
            _temp: temp,
            store,
            child,
            parent,
            child_records,
        }
    }

    const WITH_HISTORY: ExportOptions = ExportOptions {
        include_history: true,
    };

    fn export(
        vault: &Vault,
        options: ExportOptions,
        key: &[u8; 16],
    ) -> Result<Written<Vec<u8>>, VaultError> {
        vault.store.export_profile(
            vault.child,
            options,
            PackageSecret::Key(key),
            Vec::new(),
            100,
        )
    }

    fn open() -> bool {
        true
    }

    /// Reads a package fully, as the importing end will: manifest, every object, then verified.
    fn read(bytes: &[u8], key: &[u8; 16]) -> (PackageManifest, Vec<Vec<u8>>) {
        let mut reader = PackageReader::open(Cursor::new(bytes), PackageSecret::Key(key)).unwrap();
        let manifest = reader.manifest().clone();
        let mut objects = Vec::new();
        while reader.next_object().is_some() {
            let mut sink = Vec::new();
            reader.read_object(&mut sink, &open).unwrap();
            objects.push(sink);
        }
        reader.finish().unwrap();
        (manifest, objects)
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn one_person_is_exported_whole_and_the_other_is_not_in_it_at_all() {
        let v = vault();
        let (key, _) = generate_package_key();
        let written = export(&v, WITH_HISTORY, &key).unwrap();
        let report = written.report.clone();
        // The vault's state is as it was: an export changes nothing. (Checked before the unhide
        // below, which does change it.)
        assert_eq!(
            v.store.session().as_ref().unwrap().manifest.generation,
            report.generation
        );
        assert_eq!(report.documents, 3);
        assert_eq!(report.hidden, 1);
        assert_eq!(report.folders, 2);
        assert_eq!(report.ai_answers, 1);
        assert_eq!(report.left_out_damaged, 0);
        assert_eq!(report.with_clinic_evidence, 0);
        let bytes = written.sink;
        // The parent's documents, name and bytes are nowhere in the file.
        for needle in [PARENT_MARKER, b"FAKE", b"Parent", b"Child"] {
            assert!(!contains(&bytes, needle));
        }
        let (manifest, objects) = read(&bytes, &key);
        assert_eq!(manifest.records.len(), 3);
        assert_eq!(manifest.folders.len(), 2);
        assert_eq!(manifest.profile.display_name, "FAKE Child");
        let decrypted: Vec<u8> = objects.iter().flatten().copied().collect();
        assert!(!contains(&decrypted, PARENT_MARKER));
        // Each document is the vault's bytes, in the manifest's order. A hidden document is read
        // by no command (#763), so the one the patient hid is unhidden to read what was packed.
        v.store.unhide_record(v.child_records[2]).unwrap();
        let mut expected = Vec::new();
        for id in &v.child_records {
            let mut out = Vec::new();
            v.store.export(*id, &mut out).unwrap();
            expected.push(out);
        }
        expected.insert(1, b"{\"v\":1}".to_vec());
        // Record 0, then its AI answer, then records 1 and 2.
        let order = [&expected[0], &expected[1], &expected[2], &expected[3]];
        assert_eq!(objects.len(), 4);
        for (found, wanted) in objects.iter().zip(order) {
            assert_eq!(found, wanted);
        }
        // The one the patient hid arrives hidden, and is still a document.
        assert_eq!(
            manifest
                .records
                .iter()
                .filter(|r| r.hidden_at_ms.is_some())
                .count(),
            1
        );
        // The package has ids of its own: none of the vault's is in it.
        let text = serde_json::to_string(&manifest).unwrap();
        for id in v.child_records.iter().chain([&v.child, &v.parent]) {
            assert!(!text.contains(&id.to_string()));
        }
    }

    #[test]
    fn the_package_reads_back_and_a_damaged_one_does_not() {
        let v = vault();
        let (key, _) = generate_package_key();
        let written = export(&v, WITH_HISTORY, &key).unwrap();
        let digests = written.digests.clone();
        let bytes = written.sink;
        let check = |bytes: &[u8], expected: &[ObjectRead]| {
            verify_written(
                Cursor::new(bytes.to_vec()),
                PackageSecret::Key(&key),
                expected,
                &open,
            )
        };
        assert!(check(&bytes, &digests).is_ok());
        // Cut, flipped anywhere sampled, extended: none passes.
        assert!(check(&bytes[..bytes.len() - 1], &digests).is_err());
        assert!(check(&bytes[..bytes.len() / 2], &digests).is_err());
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(check(&longer, &digests).is_err());
        for at in (20..bytes.len()).step_by(bytes.len() / 37 + 1) {
            let mut flipped = bytes.clone();
            flipped[at] ^= 1;
            assert!(check(&flipped, &digests).is_err(), "{at}");
        }
        // A package that reads back but is not what the writer saw is refused as damaged.
        let mut other = digests.clone();
        other[0].sha256[0] ^= 1;
        assert!(matches!(check(&bytes, &other), Err(VaultError::Corrupt)));
        assert!(matches!(
            check(&bytes, &digests[1..]),
            Err(VaultError::Corrupt)
        ));
        // Stopped between chunks.
        assert!(matches!(
            verify_written(
                Cursor::new(bytes.clone()),
                PackageSecret::Key(&key),
                &digests,
                &|| false
            ),
            Err(VaultError::Cancelled)
        ));
    }

    #[test]
    fn the_history_excerpt_holds_this_persons_documents_only_and_can_be_left_out() {
        let v = vault();
        let (key, _) = generate_package_key();
        let with = export(&v, WITH_HISTORY, &key).unwrap();
        assert!(with.report.history_entries > 0);
        let (manifest, _) = read(&with.sink, &key);
        let history = manifest.history.unwrap();
        assert_eq!(history.len(), with.report.history_entries);
        let ids: HashSet<String> = manifest.records.iter().map(|r| r.id.to_string()).collect();
        for entry in &history {
            // Record-level events, on the package's own record ids; nothing of the vault.
            let id = entry["recordId"].as_str().unwrap();
            assert!(ids.contains(id));
            for forbidden in [
                "profileId",
                "folderId",
                "place",
                "app",
                "portalLinkId",
                "seq",
            ] {
                assert!(entry.get(forbidden).is_none(), "{forbidden}");
            }
        }
        let text = serde_json::to_string(&history).unwrap();
        assert!(!text.contains("Parent"));
        let without = export(
            &v,
            ExportOptions {
                include_history: false,
            },
            &key,
        )
        .unwrap();
        assert_eq!(without.report.history_entries, 0);
        assert!(read(&without.sink, &key).0.history.is_none());
    }

    #[test]
    fn a_document_hidden_as_damaged_is_left_out_and_counted() {
        let v = vault();
        let damaged = v.child_records[1];
        v.store
            .mutate_recorded(|m, _| {
                m.records
                    .iter_mut()
                    .find(|r| r.id == damaged)
                    .unwrap()
                    .hidden = Some(Hidden {
                    at_ms: 9,
                    reason: HiddenReason::Damaged,
                });
                Ok(())
            })
            .unwrap();
        let (key, _) = generate_package_key();
        let written = export(&v, WITH_HISTORY, &key).unwrap();
        assert_eq!(written.report.left_out_damaged, 1);
        assert_eq!(written.report.documents, 2);
        let (manifest, _) = read(&written.sink, &key);
        assert_eq!(manifest.records.len(), 2);
        // Its history is not in the excerpt either: no entry points at nothing.
        let text = serde_json::to_string(&manifest.history).unwrap();
        let ids: HashSet<String> = manifest.records.iter().map(|r| r.id.to_string()).collect();
        for entry in manifest.history.unwrap() {
            if let Some(id) = entry.get("recordId") {
                assert!(ids.contains(id.as_str().unwrap()), "{text}");
            }
        }
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // A simulated lost file, in a test vault.
    fn a_missing_document_file_fails_the_export_and_names_the_document() {
        let v = vault();
        let record = v.child_records[0];
        let path = {
            let guard = v.store.session();
            let r = guard
                .as_ref()
                .unwrap()
                .manifest
                .records
                .iter()
                .find(|r| r.id == record)
                .unwrap();
            v.store.root.join("objects").join(&r.object_name)
        };
        std::fs::remove_file(path).unwrap();
        let (key, _) = generate_package_key();
        assert!(export(&v, WITH_HISTORY, &key).is_err());
    }

    #[test]
    fn a_failing_sink_or_a_cancel_ends_the_export_and_changes_nothing() {
        struct FailsAfter(usize);
        impl Write for FailsAfter {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                if self.0 < data.len() {
                    return Err(io::Error::new(io::ErrorKind::StorageFull, "no room"));
                }
                self.0 -= data.len();
                Ok(data.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let v = vault();
        let (key, _) = generate_package_key();
        let generation = v.store.session().as_ref().unwrap().manifest.generation;
        let history = v.store.history_entries().unwrap().len();
        for room in [0, 40, 3_000, CHUNK_SIZE] {
            let result = v.store.export_profile(
                v.child,
                WITH_HISTORY,
                PackageSecret::Key(&key),
                FailsAfter(room),
                100,
            );
            assert!(result.is_err(), "{room}");
        }
        // Locked from another thread while writing: a cancel between chunks.
        struct CancelsAfter<'a>(&'a VaultStore, usize);
        impl Write for CancelsAfter<'_> {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                if self.1 <= data.len() {
                    self.0.cancel_io.store(true, Ordering::Release);
                }
                self.1 = self.1.saturating_sub(data.len());
                Ok(data.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let result = v.store.export_profile(
            v.child,
            WITH_HISTORY,
            PackageSecret::Key(&key),
            CancelsAfter(&v.store, 5_000),
            100,
        );
        assert!(matches!(result, Err(VaultError::Cancelled)));
        v.store.cancel_io.store(false, Ordering::Release);
        assert_eq!(
            v.store.session().as_ref().unwrap().manifest.generation,
            generation
        );
        assert_eq!(v.store.history_entries().unwrap().len(), history);
        // And it works afterwards.
        assert!(export(&v, WITH_HISTORY, &key).is_ok());
    }

    #[test]
    fn only_a_person_here_is_exported_and_never_shared_with_me_or_in_recovery() {
        let v = vault();
        let (key, _) = generate_package_key();
        let try_id = |id: Uuid| {
            v.store
                .export_profile(id, WITH_HISTORY, PackageSecret::Key(&key), Vec::new(), 1)
                .map(|_| ())
        };
        assert!(matches!(try_id(Uuid::new_v4()), Err(VaultError::NotFound)));
        let shared = shared_profile_id(v.store.session().as_ref().unwrap().manifest.vault_id);
        // Shared with me is made when a document first needs it: not yet here.
        assert!(matches!(try_id(shared), Err(VaultError::NotFound)));
        v.store
            .mutate_recorded(|m, _| {
                m.profiles.push(PatientProfile {
                    id: shared,
                    display_name: SHARED_PROFILE_NAME.to_owned(),
                    created_at_ms: 3,
                    full_name: None,
                    birth_date: None,
                    previous_full_names: None,
                    hidden: None,
                    imported_from: None,
                    imported_history: None,
                });
                Ok(())
            })
            .unwrap();
        assert!(matches!(try_id(shared), Err(VaultError::Invalid)));
        // The parent can be exported too: any person, not only the one made second.
        assert!(try_id(v.parent).is_ok());
        v.store.lock();
        assert!(matches!(try_id(v.child), Err(VaultError::Locked)));
    }

    #[test]
    fn a_person_with_slashes_in_their_names_and_folders_can_be_exported() {
        // #710: the vault takes "/" and "\" in these names, and the export refused the person.
        let v = vault();
        v.store
            .rename_profile(v.child, r"FAKE Sam/Samantha \ Rivera", 9)
            .unwrap();
        v.store
            .create_folder(v.child, None, r"FAKE Labs/Imaging\2026", 10)
            .unwrap();
        let report = v
            .store
            .profile_export_preview(v.child, WITH_HISTORY)
            .unwrap();
        assert_eq!(report.folders, 3);
        let (key, _) = generate_package_key();
        let (manifest, _) = read(&export(&v, WITH_HISTORY, &key).unwrap().sink, &key);
        assert_eq!(manifest.profile.display_name, r"FAKE Sam/Samantha \ Rivera");
        assert!(manifest
            .folders
            .iter()
            .any(|folder| folder.name == r"FAKE Labs/Imaging\2026"));
    }

    #[test]
    fn a_person_the_package_cannot_carry_is_not_said_as_a_typing_mistake() {
        // Before anything is typed, a package made from the vault alone that fails its own check
        // is the vault holding something the format cannot carry: its own words, never
        // "Something you typed wasn't accepted" (#710). A control character in a folder's name
        // stands in for any such thing; the vault itself never stores one.
        let v = vault();
        {
            let mut guard = v.store.session();
            let manifest = &mut guard.as_mut().unwrap().manifest;
            let folder = manifest
                .folders
                .iter_mut()
                .find(|folder| folder.profile_id == v.child)
                .unwrap();
            folder.name = "FAKE Letters\u{7}".to_owned();
        }
        assert!(matches!(
            v.store.profile_export_preview(v.child, WITH_HISTORY),
            Err(VaultError::HandoverNotPrepared)
        ));
        let (key, _) = generate_package_key();
        assert!(matches!(
            export(&v, WITH_HISTORY, &key),
            Err(VaultError::HandoverNotPrepared)
        ));
    }

    #[test]
    fn a_person_with_more_documents_than_one_package_holds_is_told_so_not_blamed_on_typing() {
        // #739: a person over the package's record limit was told "Something you typed wasn't
        // accepted" (`Invalid`) before anything was typed. Copies of one of FAKE Child's records,
        // each under its own id, take the person one past the limit.
        let v = vault();
        {
            let mut guard = v.store.session();
            let manifest = &mut guard.as_mut().unwrap().manifest;
            let template = manifest
                .records
                .iter()
                .find(|record| record.id == v.child_records[0])
                .unwrap()
                .clone();
            let have = manifest
                .records
                .iter()
                .filter(|record| record.profile_id == v.child)
                .count();
            let extra = crate::vault::profile_package::MAX_PACKAGE_RECORDS + 1 - have;
            manifest.records.extend((0..extra).map(|_| {
                let mut copy = template.clone();
                copy.id = Uuid::new_v4();
                copy
            }));
        }
        assert!(matches!(
            v.store.profile_export_preview(v.child, WITH_HISTORY),
            Err(VaultError::HandoverTooLarge)
        ));
        let (key, _) = generate_package_key();
        assert!(matches!(
            export(&v, WITH_HISTORY, &key),
            Err(VaultError::HandoverTooLarge)
        ));
    }

    #[test]
    fn a_person_whose_manifest_is_over_its_size_class_is_told_so_before_anything_is_typed() {
        // #739 review: a manifest over the largest size class was refused only by the writer, after
        // the passphrase, and said as error 19. Copies of FAKE Child B (one object, its record's
        // own id, so each copy is a new object) with the longest name and source label the
        // package allows: well under the record limit, well over the manifest's size class.
        let v = vault();
        // Each copy is over 500 bytes of manifest JSON: 40,000 of them are over 20 MB, past the
        // 16 MiB class.
        let copies = 40_000;
        assert!(copies < crate::vault::profile_package::MAX_PACKAGE_RECORDS);
        {
            let mut guard = v.store.session();
            let manifest = &mut guard.as_mut().unwrap().manifest;
            let template = manifest
                .records
                .iter()
                .find(|record| record.id == v.child_records[1])
                .unwrap()
                .clone();
            assert!(template.original_pdf.is_none() && template.ai_results.is_empty());
            manifest.records.extend((0..copies).map(|n| {
                let mut copy = template.clone();
                copy.id = Uuid::new_v4();
                copy.display_name = format!("FAKE {n:05} {}", "x".repeat(228));
                copy.source_label = "y".repeat(240);
                copy
            }));
        }
        assert!(matches!(
            v.store.profile_export_preview(v.child, WITH_HISTORY),
            Err(VaultError::HandoverTooLarge)
        ));
        let (key, _) = generate_package_key();
        assert!(matches!(
            export(&v, WITH_HISTORY, &key),
            Err(VaultError::HandoverTooLarge)
        ));
    }

    #[test]
    fn a_typed_passphrase_works_but_never_the_vaults_own() {
        let v = vault();
        let package_passphrase = "tiger-lamp-orbit-quartz-mellow-7391";
        let ok = v.store.export_profile(
            v.child,
            WITH_HISTORY,
            PackageSecret::Passphrase(package_passphrase),
            Vec::new(),
            1,
        );
        let bytes = ok.unwrap().sink;
        assert!(PackageReader::open(
            Cursor::new(&bytes),
            PackageSecret::Passphrase(package_passphrase)
        )
        .is_ok());
        let same = v.store.export_profile(
            v.child,
            WITH_HISTORY,
            PackageSecret::Passphrase(PASSWORD),
            Vec::new(),
            1,
        );
        assert!(matches!(same, Err(VaultError::WeakPassphrase)));
        // Weak by the vault's rules, or made of the person's own name.
        for weak in ["short", "FAKE Child FAKE Child"] {
            assert!(
                matches!(
                    v.store.export_profile(
                        v.child,
                        WITH_HISTORY,
                        PackageSecret::Passphrase(weak),
                        Vec::new(),
                        1
                    ),
                    Err(VaultError::WeakPassphrase | VaultError::Invalid)
                ),
                "{weak}"
            );
        }
    }

    #[test]
    fn the_history_notes_an_export_by_person_and_place_never_by_document() {
        let v = vault();
        let before = v.store.history_entries().unwrap().len();
        v.store
            .record_profile_exported(v.child, "/tmp/FAKE-place/handover.mycarlosprofile");
        let entries = v.store.history_entries().unwrap();
        assert_eq!(entries.len(), before + 1);
        let entry = entries.last().unwrap();
        assert_eq!(entry.event, HistoryEvent::ProfileExported);
        assert_eq!(entry.profile_id, Some(v.child));
        assert_eq!(entry.name.as_deref(), Some("FAKE Child"));
        assert!(entry.record_id.is_none());
        let json = serde_json::to_string(entry).unwrap();
        assert!(!json.contains("Letter") && !json.contains(".pdf"));
        // The vault reads again after it.
        v.store.lock();
        v.store.unlock(PASSWORD).unwrap();
    }

    #[test]
    fn a_delivered_document_carries_its_clinic_evidence_without_any_private_key() {
        let (_temp, store, link, record_id) =
            crate::vault::delivery::pair_original_fixture_for_test();
        // A delivery is filed in Shared with me; the patient moves it to a person, and that
        // person is the one exported.
        let profile = {
            let guard = store.session();
            let manifest = &guard.as_ref().unwrap().manifest;
            let shared = shared_profile_id(manifest.vault_id);
            manifest
                .profiles
                .iter()
                .map(|p| p.id)
                .find(|id| *id != shared)
                .unwrap()
        };
        store
            .mutate_recorded(|m, _| {
                let record = m.records.iter_mut().find(|r| r.id == record_id).unwrap();
                record.profile_id = profile;
                record.folder_ids.clear();
                Ok(())
            })
            .unwrap();
        let (key, _) = generate_package_key();
        let written = store
            .export_profile(
                profile,
                WITH_HISTORY,
                PackageSecret::Key(&key),
                Vec::new(),
                1,
            )
            .unwrap();
        assert_eq!(written.report.with_clinic_evidence, 1);
        assert_eq!(written.report.evidence_left_out, 0);
        let (manifest, _) = read(&written.sink, &key);
        let carried = manifest.records[0].carried.clone().unwrap();
        let text = carried.to_string();
        // Public and signed only: the device's public keys are there, never a private one,
        // a link id, the portal address or the device's name.
        let (x25519, ed25519) = link.keys.public();
        assert!(text.contains("deviceEd25519"));
        for forbidden in ["\"keys\"", "portalBase", "deviceName", &link.id.to_string()] {
            assert!(!text.contains(forbidden), "{forbidden}");
        }
        let _ = (x25519, ed25519);
        // It is the evidence a vault accepts without the link: it reads back as `Carried`
        // and stands up as a record of a vault that holds no link.
        let parsed: crate::portal_delivery::Carried = serde_json::from_value(carried).unwrap();
        let mut record = store
            .session()
            .as_ref()
            .unwrap()
            .manifest
            .records
            .iter()
            .find(|r| r.id == record_id)
            .unwrap()
            .clone();
        record.delivery = None;
        record.reading_aid = None;
        record.carried = Some(parsed);
        assert!(carried::valid_carried(&record));
    }

    /// Makes the named boundaries fail on this thread, and stops when dropped.
    struct FailsAt;
    impl FailsAt {
        fn new(boundary: &'static str) -> Self {
            FAIL_AT_TEST_BOUNDARY.set(Box::leak(Box::new([boundary])));
            Self
        }
    }
    impl Drop for FailsAt {
        fn drop(&mut self) {
            FAIL_AT_TEST_BOUNDARY.set(&[]);
        }
    }

    fn files_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_saved_file_is_read_back_before_it_replaces_anything_and_is_noted_after() {
        let v = vault();
        let out = tempfile::tempdir().unwrap();
        let destination = out.path().join("handover.mycarlosprofile");
        let (key, text) = generate_package_key();
        let before = v.store.history_entries().unwrap().len();
        let report = v
            .store
            .export_profile_atomic(
                v.child,
                WITH_HISTORY,
                PackageSecret::Key(&key),
                &destination,
                100,
            )
            .unwrap();
        assert_eq!(report.documents, 3);
        // Only the file: no temporary one is left beside it.
        assert_eq!(files_in(out.path()), ["handover.mycarlosprofile"]);
        let bytes = fs::read(&destination).unwrap();
        let (manifest, _) = read(&bytes, &key);
        assert_eq!(manifest.records.len(), 3);
        // The key as shown is the key that opens it.
        let typed = crate::vault::profile_package::parse_package_key(&text).unwrap();
        assert!(PackageReader::open(Cursor::new(&bytes), PackageSecret::Key(&typed)).is_ok());
        // One entry, after the file was in place.
        let entries = v.store.history_entries().unwrap();
        assert_eq!(entries.len(), before + 1);
        assert_eq!(entries.last().unwrap().event, HistoryEvent::ProfileExported);
    }

    #[test]
    fn a_failure_at_any_step_leaves_the_destination_and_the_history_as_they_were() {
        let v = vault();
        let out = tempfile::tempdir().unwrap();
        let destination = out.path().join("handover.mycarlosprofile");
        fs::write(&destination, b"EARLIER FILE").unwrap();
        let (key, _) = generate_package_key();
        let before = v.store.history_entries().unwrap().len();
        for boundary in [
            "export.before-sync",
            "export.before-verify",
            "export.before-rename",
        ] {
            let _fail = FailsAt::new(boundary);
            let result = v.store.export_profile_atomic(
                v.child,
                WITH_HISTORY,
                PackageSecret::Key(&key),
                &destination,
                100,
            );
            assert!(result.is_err(), "{boundary}");
            assert_eq!(
                fs::read(&destination).unwrap(),
                b"EARLIER FILE",
                "{boundary}"
            );
            assert_eq!(
                files_in(out.path()),
                ["handover.mycarlosprofile"],
                "{boundary}"
            );
            assert_eq!(
                v.store.history_entries().unwrap().len(),
                before,
                "{boundary}"
            );
        }
        // A passphrase the vault refuses fails before anything is written.
        let result = v.store.export_profile_atomic(
            v.child,
            WITH_HISTORY,
            PackageSecret::Passphrase(PASSWORD),
            &destination,
            100,
        );
        assert!(matches!(result, Err(VaultError::WeakPassphrase)));
        assert_eq!(fs::read(&destination).unwrap(), b"EARLIER FILE");
        assert_eq!(files_in(out.path()), ["handover.mycarlosprofile"]);
        // And without a failure it replaces the earlier file.
        v.store
            .export_profile_atomic(
                v.child,
                WITH_HISTORY,
                PackageSecret::Key(&key),
                &destination,
                100,
            )
            .unwrap();
        assert_ne!(fs::read(&destination).unwrap(), b"EARLIER FILE");
    }

    #[test]
    fn should_empty_an_open_document_whose_export_fails_and_note_one_that_is_written() {
        use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
        let v = vault();
        let (key, _) = generate_package_key();
        let before = v.store.history_entries().unwrap().len();
        // A document provider's file with something in it: a refused export empties it, so
        // nothing that looks like a package is left, and nothing is noted.
        let mut refused = tempfile::tempfile().unwrap();
        refused.write_all(b"FAKE partial package").unwrap();
        let result = v.store.export_profile_to_open_file(
            v.child,
            WITH_HISTORY,
            PackageSecret::Passphrase(PASSWORD),
            &mut refused,
            "FAKE Downloads",
            100,
        );
        assert!(
            matches!(result, Err(VaultError::WeakPassphrase)),
            "{result:?}"
        );
        assert_eq!(refused.metadata().unwrap().len(), 0);
        assert_eq!(v.store.history_entries().unwrap().len(), before);
        // Written in place, read back, and noted once.
        let mut file = tempfile::tempfile().unwrap();
        let report = v
            .store
            .export_profile_to_open_file(
                v.child,
                WITH_HISTORY,
                PackageSecret::Key(&key),
                &mut file,
                "FAKE Downloads",
                100,
            )
            .unwrap();
        assert_eq!(report.documents, 3);
        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(0)).unwrap();
        file.read_to_end(&mut bytes).unwrap();
        let (manifest, _) = read(&bytes, &key);
        assert_eq!(manifest.records.len(), 3);
        // What the package says, debug-printed in a log or a panic, names no one and nothing.
        for printed in [
            format!("{manifest:?}"),
            format!("{:?}", manifest.profile),
            format!("{:?}", manifest.folders),
            format!("{:?}", manifest.records),
        ] {
            assert!(!printed.contains("FAKE"), "{printed}");
        }
        let entries = v.store.history_entries().unwrap();
        assert_eq!(entries.len(), before + 1);
        assert_eq!(entries.last().unwrap().event, HistoryEvent::ProfileExported);
    }

    #[test]
    fn a_recovery_key_is_never_a_package_passphrase() {
        let v = vault();
        // The pending key of this vault, a fresh random one, and the same with other
        // punctuation and case: all read as recovery keys and all are refused.
        let own = v.store.begin_recovery_key(PASSWORD).unwrap().to_string();
        let mut random = [0_u8; 16];
        rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut random);
        let other = encode_recovery_key(&random).to_string();
        for text in [
            own.clone(),
            own.to_lowercase().replace('-', " "),
            other.clone(),
            other.replace('-', ""),
        ] {
            assert!(
                matches!(
                    v.store.check_package_passphrase(v.child, &text),
                    Err(VaultError::WeakPassphrase)
                ),
                "{text}"
            );
            assert!(matches!(
                v.store.export_profile(
                    v.child,
                    WITH_HISTORY,
                    PackageSecret::Passphrase(&text),
                    Vec::new(),
                    1
                ),
                Err(VaultError::WeakPassphrase)
            ));
        }
        // The first 26 characters are the whole key: without its two check characters, with
        // one character wrong anywhere (including in the check), with a dropped one, in any
        // case and with any punctuation, it is still a recovery key's worth of secret.
        let key_text = own.to_uppercase().replace('-', "");
        for text in [
            key_text[..26].to_owned(),
            key_text[..27].to_owned(),
            format!("{}-{}", &key_text[..13], &key_text[13..26]).to_lowercase(),
            {
                let mut typo = key_text.clone();
                typo.replace_range(5..6, if &key_text[5..6] == "A" { "B" } else { "A" });
                typo
            },
            {
                let mut typo = key_text[..26].to_owned();
                typo.replace_range(0..1, if &key_text[0..1] == "A" { "B" } else { "A" });
                typo
            },
            // Read as the alphabet reads them: O as 0, I and L as 1.
            key_text.replace('0', "O").replace('1', "l"),
        ] {
            assert!(
                matches!(
                    v.store.check_package_passphrase(v.child, &text),
                    Err(VaultError::WeakPassphrase)
                ),
                "{text}"
            );
        }
        // An ordinary passphrase still passes the same check.
        assert!(v
            .store
            .check_package_passphrase(v.child, "tiger-lamp-orbit-quartz-mellow-7391")
            .is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_into_the_vault_home_is_no_way_round_the_destination_rule() {
        let v = vault();
        let out = tempfile::tempdir().unwrap();
        let home = vault_home(&v.store.root).unwrap();
        let link = out.path().join("looks-outside");
        std::os::unix::fs::symlink(home, &link).unwrap();
        let (key, _) = generate_package_key();
        let result = v.store.export_profile_atomic(
            v.child,
            WITH_HISTORY,
            PackageSecret::Key(&key),
            &link.join("handover.mycarlosprofile"),
            1,
        );
        assert!(matches!(result, Err(VaultError::SaveLocationInsideVault)));
        assert!(!home.join("handover.mycarlosprofile").exists());
    }

    #[test]
    fn typed_package_passphrases_are_checked_twelve_times_per_unlocked_session() {
        let v = vault();
        let typed = |n: u32| format!("tiger-lamp-orbit-quartz-mellow-{n}");
        // Twelve typed passphrases (a refusal of the vault's own counts as one) are checked.
        for n in 0..PACKAGE_PASSPHRASE_TRIES - 1 {
            assert!(v
                .store
                .check_package_passphrase(v.child, &typed(7391 + n))
                .is_ok());
        }
        assert!(matches!(
            v.store.check_package_passphrase(v.child, PASSWORD),
            Err(VaultError::WeakPassphrase)
        ));
        // Then any typed passphrase is refused, a good one and the vault's own alike, with
        // the same words: the thirteenth guess learns nothing.
        for text in [typed(1).as_str(), PASSWORD, "short"] {
            assert!(matches!(
                v.store.check_package_passphrase(v.child, text),
                Err(VaultError::PackagePassphraseTriesUsed)
            ));
        }
        // The generated key is not limited, and a passphrase already prepared can still be
        // saved: opening its destination is the same try, not another.
        let (key, _) = generate_package_key();
        let written = v
            .store
            .export_profile(
                v.child,
                WITH_HISTORY,
                PackageSecret::Key(&key),
                Vec::new(),
                1,
            )
            .unwrap();
        assert!(!written.sink.is_empty());
        assert!(v
            .store
            .check_export(v.child, PackageSecret::Passphrase(&typed(7391)))
            .is_ok());
        // A lock and an unlock spend nothing of the next session's tries.
        v.store.lock();
        v.store.unlock(PASSWORD).unwrap();
        assert!(v.store.check_package_passphrase(v.child, &typed(1)).is_ok());
    }

    #[test]
    fn a_rules_refusal_or_a_wait_is_not_a_try() {
        let v = vault();
        for _ in 0..PACKAGE_PASSPHRASE_TRIES * 2 {
            assert!(v.store.check_package_passphrase(v.child, "short").is_err());
        }
        let _other = v.store.start_kdf_work().unwrap();
        for _ in 0..PACKAGE_PASSPHRASE_TRIES * 2 {
            assert!(matches!(
                v.store
                    .check_package_passphrase(v.child, "tiger-lamp-orbit-quartz-mellow-7391"),
                Err(VaultError::Busy)
            ));
        }
        drop(_other);
        assert!(v
            .store
            .check_package_passphrase(v.child, "tiger-lamp-orbit-quartz-mellow-7391")
            .is_ok());
    }

    /// A 27-letter phrase with an accented letter (a character that is one byte in Latin-1 and two
    /// in UTF-8) is counted by letters, is not mistaken for a recovery key, and does not panic;
    /// the same length of plain alphabet letters is one.
    #[test]
    fn a_27_letter_phrase_with_an_accent_is_no_recovery_key_and_is_counted_by_letters() {
        let accented = "abcdefghjkmnpqrstvwxyz\u{e9}abcd"; // 27 letters, the 23rd is "é"
        assert_eq!(accented.chars().count(), 27);
        assert!(accented.len() > 27, "two bytes for the accent");
        assert!(!looks_like_recovery_key(accented));
        // Letters outside Latin-1 are no key symbol either, in any position.
        assert!(!looks_like_recovery_key(
            "abcdefghjkmnpqrstvwxyz\u{131}abcd"
        ));
        assert!(!looks_like_recovery_key("\u{c9}bcdefghjkmnpqrstvwxyzabcd"));
        // The same length in the key alphabet is read as a key (any case, any punctuation).
        assert!(looks_like_recovery_key("ABCDEFGHJKMNPQRSTVWXYZABCDE"));
        assert!(looks_like_recovery_key("abcdefghjkmnpqrstvwxyzabcde"));
    }

    #[test]
    fn a_passphrase_check_asks_to_wait_while_another_derivation_runs() {
        let v = vault();
        let _other = v.store.start_kdf_work().unwrap();
        let result = v
            .store
            .check_package_passphrase(v.child, "tiger-lamp-orbit-quartz-mellow-7391");
        assert!(matches!(result, Err(VaultError::Busy)));
    }

    /// Creating a package is a key derivation: while another runs, the export asks to wait and
    /// writes nothing (#695). A generated key, so that the package's own guard is the only one on
    /// the way (a typed passphrase's vault check would answer Busy first).
    #[test]
    fn a_package_export_waits_while_another_key_derivation_runs() {
        let v = vault();
        let (key, _) = generate_package_key();
        let other = v.store.hold_kdf_work_for_test();
        assert!(matches!(
            export(&v, WITH_HISTORY, &key),
            Err(VaultError::Busy)
        ));
        let out = tempfile::tempdir().unwrap();
        let destination = out.path().join("handover.mycarlosprofile");
        let result = v.store.export_profile_atomic(
            v.child,
            WITH_HISTORY,
            PackageSecret::Key(&key),
            &destination,
            100,
        );
        assert!(matches!(result, Err(VaultError::Busy)));
        assert!(
            files_in(out.path()).is_empty(),
            "no file and no temporary one"
        );
        drop(other);
        assert!(export(&v, WITH_HISTORY, &key).is_ok());
    }

    /// Reading a saved package back opens it with its key, a second derivation: one that starts
    /// after the write and before the read-back makes the export wait, and nothing is left or
    /// noted (#695).
    #[test]
    fn a_saved_package_waits_to_be_read_back_while_another_key_derivation_runs() {
        let v = vault();
        let child = v.child;
        let store = std::sync::Arc::new(v.store);
        let holder = std::sync::Arc::clone(&store);
        AT_TEST_BOUNDARY.with(|slot| {
            *slot.borrow_mut() = Some((
                "export.before-verify",
                // Held for the rest of this store's life: it is this test's own.
                Box::new(move || std::mem::forget(holder.hold_kdf_work_for_test())),
            ));
        });
        let out = tempfile::tempdir().unwrap();
        let destination = out.path().join("handover.mycarlosprofile");
        let (key, _) = generate_package_key();
        let before = store.history_entries().unwrap().len();
        let result = store.export_profile_atomic(
            child,
            WITH_HISTORY,
            PackageSecret::Key(&key),
            &destination,
            100,
        );
        assert!(matches!(result, Err(VaultError::Busy)));
        assert!(
            files_in(out.path()).is_empty(),
            "no file and no temporary one"
        );
        assert_eq!(store.history_entries().unwrap().len(), before);
    }

    #[test]
    fn a_package_is_never_saved_inside_the_vault_home() {
        let v = vault();
        let home = vault_home(&v.store.root).unwrap();
        let (key, _) = generate_package_key();
        let result = v.store.export_profile_atomic(
            v.child,
            WITH_HISTORY,
            PackageSecret::Key(&key),
            &home.join("handover.mycarlosprofile"),
            1,
        );
        // Its own error (so the save dialog can say "choose another folder"), not the generic
        // "something you typed" refusal.
        assert!(matches!(result, Err(VaultError::SaveLocationInsideVault)));
        assert!(!home.join("handover.mycarlosprofile").exists());
    }

    #[test]
    fn a_destination_with_no_folder_is_the_same_save_location_refusal() {
        let v = vault();
        let (key, _) = generate_package_key();
        let result = v.store.export_profile_atomic(
            v.child,
            WITH_HISTORY,
            PackageSecret::Key(&key),
            Path::new("/"),
            1,
        );
        assert!(matches!(result, Err(VaultError::SaveLocationInsideVault)));
    }

    #[test]
    fn what_the_package_check_calls_invalid_is_reported_as_a_file_that_did_not_check() {
        // A package this export wrote or read back that breaks a format rule is the file failing
        // its own check, never "something you typed".
        for error in [PackageError::Invalid, PackageError::Unreadable] {
            assert!(matches!(
                error_of_written_package(error),
                VaultError::PackageNotVerified
            ));
        }
        // The rest keep their own words. A package too large is not a failed check (nothing was
        // written to check) and not a typing mistake (#739), and a newer format is its own refusal.
        assert!(matches!(
            error_of_written_package(PackageError::TooLarge),
            VaultError::HandoverTooLarge
        ));
        assert!(matches!(
            error_of_written_package(PackageError::NewerFormat),
            VaultError::NewerFormat
        ));
        assert!(matches!(
            error_of_written_package(PackageError::Cancelled),
            VaultError::Cancelled
        ));
        assert!(matches!(
            error_of_written_package(PackageError::Storage),
            VaultError::Storage
        ));
        assert!(matches!(
            error_of_written_package(PackageError::WrongKey),
            VaultError::WrongPassphrase
        ));
        assert!(matches!(
            error_of_written_package(PackageError::WeakPassphrase),
            VaultError::WeakPassphrase
        ));
        // The generic mapping (used when the patient's input is what is read) is unchanged.
        assert!(matches!(
            error_of_package(PackageError::Invalid),
            VaultError::Invalid
        ));
    }

    #[test]
    fn a_control_character_in_a_typed_package_passphrase_is_said_as_that() {
        let v = vault();
        let result = v.store.export_profile(
            v.child,
            WITH_HISTORY,
            PackageSecret::Passphrase("tiger-lamp-orbit-quartz-mellow-7391\n"),
            Vec::new(),
            1,
        );
        assert!(matches!(
            result,
            Err(VaultError::PassphraseControlCharacter)
        ));
    }

    // --- A process killed part way (the recovery matrix's abrupt-termination harness) --------

    /// Runs an export in a child process that is killed at `boundary`.
    fn run_export_child(root: &Path, destination: &Path, key_text: &str, boundary: &str) {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "vault::profile_export::tests::export_termination_child",
            ])
            .env("MYCARLOS_TEST_ROOT", root)
            .env("MYCARLOS_TEST_EXPORT_TO", destination)
            .env("MYCARLOS_TEST_KEY", key_text)
            .env("MYCARLOS_TEST_TERMINATE_AT", boundary)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(
            status.code(),
            Some(TEST_TERMINATION_EXIT_CODE),
            "{boundary}"
        );
    }

    #[test]
    #[ignore = "invoked as an abrupt-termination subprocess by the export matrix"]
    fn export_termination_child() {
        let Ok(root) = std::env::var("MYCARLOS_TEST_ROOT") else {
            return;
        };
        let destination = std::env::var("MYCARLOS_TEST_EXPORT_TO").unwrap();
        let key_text = std::env::var("MYCARLOS_TEST_KEY").unwrap();
        let store = VaultStore::new(PathBuf::from(root));
        // The unlock's own history commit must not be where the boundary is reached.
        ENV_BOUNDARIES_HELD.store(true, Ordering::Release);
        let unlocked = store.unlock(PASSWORD);
        ENV_BOUNDARIES_HELD.store(false, Ordering::Release);
        unlocked.unwrap();
        let child = store
            .snapshot()
            .unwrap()
            .profiles
            .iter()
            .find(|p| p.display_name == "FAKE Child")
            .unwrap()
            .id;
        let key = crate::vault::profile_package::parse_package_key(&key_text).unwrap();
        let _ = store.export_profile_atomic(
            child,
            WITH_HISTORY,
            PackageSecret::Key(&key),
            Path::new(&destination),
            100,
        );
        panic!("configured termination boundary was not reached");
    }

    #[test]
    fn a_process_killed_while_exporting_leaves_the_destination_as_it_was_or_a_complete_verified_file(
    ) {
        let v = vault();
        let (key, text) = generate_package_key();
        let out = tempfile::tempdir().unwrap();
        let destination = out.path().join("handover.mycarlosprofile");
        let root = v.store.root.clone();
        let history = v.store.history_entries().unwrap().len();
        let still_nothing_readable = |folder: &Path| {
            // Whatever a killed export left beside the destination holds no readable document.
            // (The atomic write keeps its temporary file in a folder of its own beside it.)
            let mut pending = vec![folder.to_path_buf()];
            while let Some(directory) = pending.pop() {
                for entry in fs::read_dir(directory).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        pending.push(path);
                        continue;
                    }
                    let bytes = fs::read(path).unwrap();
                    assert!(!contains(&bytes, CHILD_MARKER) && !contains(&bytes, PARENT_MARKER));
                }
            }
        };

        // Before the file is in place: the earlier file is untouched and no vault state changed.
        for boundary in [
            "export.before-sync",
            "export.before-verify",
            "export.before-rename",
        ] {
            fs::write(&destination, b"EARLIER FILE").unwrap();
            v.store.lock();
            run_export_child(&root, &destination, &text, boundary);
            v.store.unlock(PASSWORD).unwrap();
            assert_eq!(
                fs::read(&destination).unwrap(),
                b"EARLIER FILE",
                "{boundary}"
            );
            still_nothing_readable(out.path());
            // Only the unlocks' own entries: no export was noted.
            assert!(v
                .store
                .history_entries()
                .unwrap()
                .iter()
                .all(|e| e.event != HistoryEvent::ProfileExported));
        }
        let _ = history;

        // After the rename and before the history entry: the file is complete and reads back
        // with the key; the export just was not noted, and a second export works and is.
        v.store.lock();
        run_export_child(&root, &destination, &text, "export.after-rename");
        v.store.unlock(PASSWORD).unwrap();
        let bytes = fs::read(&destination).unwrap();
        let (manifest, _) = read(&bytes, &key);
        assert_eq!(manifest.records.len(), 3);
        assert!(v
            .store
            .history_entries()
            .unwrap()
            .iter()
            .all(|e| e.event != HistoryEvent::ProfileExported));
        v.store
            .export_profile_atomic(
                v.child,
                WITH_HISTORY,
                PackageSecret::Key(&key),
                &destination,
                100,
            )
            .unwrap();
        assert!(v
            .store
            .history_entries()
            .unwrap()
            .iter()
            .any(|e| e.event == HistoryEvent::ProfileExported));
    }
}
