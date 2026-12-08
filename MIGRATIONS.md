# myCarlos vault migration protocol

- **Covers:** how a newer myCarlos moves a vault to a newer format without losing it.
- **For:** developers changing the vault format.
- **Source of truth:** `src-tauri/src/vault.rs` and `src-tauri/src/vault/`; the formats are in [VAULT_FORMAT.md](VAULT_FORMAT.md); where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: links, file paths and commands.

- **Status:** protocol defined; manifest formats 2 and 3 (#71) use the manifest-additions rule below, not the staged copy
- **Data restriction:** synthetic fixtures only until independent review and physical-device testing
- **Applies to:** both header slots, both encrypted manifest slots, and encrypted object envelopes

This protocol defines how a future format reader/writer must migrate a vault without modifying the
only known-good copy in place. A format implementation must not be merged merely because it follows
this document: it also needs format-specific review, fixtures, and interruption tests.

## Compatibility rules

1. Every reader accepts only explicitly supported versions. Unknown older, newer, missing, or
   malformed versions fail closed without changing storage.
2. The application never silently downgrades a vault. A binary that cannot read the current version
   reports that limitation and leaves the vault untouched.
3. An upgrade keeps its previous complete vault until the replacement has been authenticated and
   durably activated.
4. Backup metadata records its format version and source generation. Restore authenticates the
   complete backup before changing the live vault, refuses an incompatible one, and replaces a
   vault that has changed since the backup only after the patient has been told what would be
   lost and has agreed.
5. Version-specific readers are immutable after release except for security fixes that preserve
   their accepted grammar. New output uses a new writer and explicit migration.

## Header-only format changes

A format change confined to the header, such as header format 2's optional recovery-key envelope,
does not use the staged-copy sequence below. Headers are already written as a pair of consecutive
generations into two slots, each through the atomic replacement primitive, and unlock selects the
newest authentic one; a passphrase change relies on the same commit. Writing the new format as the
next header generation therefore keeps the previous authentic header as the fallback until the new
one is durable, and rewrites nothing else. Readers accept both header formats (rule 1 still refuses
unknown ones), and a vault moves to the new format at its next header write. Builds from before the
change are outside this guarantee while the two slots hold different formats; `VAULT_FORMAT.md`
("Header formats") says what they do. Manifest and object
format changes still require the full protocol.

## Manifest additions (formats 1 → 2 → 3)

The later formats (4 profile details, 5 portal links, 6 and 7 delivery and approval evidence, 8
reading aids, 9 remote notices, 10 the AI helper's answers, 11 a cap of their own for hidden
answers, 12 remembered refusals, 13 previous full names, 14 the profile handover, 15 hiding a whole person: `VAULT_FORMAT.md`) are additions of the
same kind, upgraded by the same commit of their own, and read by the same rule: a field a format
cannot hold makes the manifest corrupt. Format 10's answers are new objects beside the documents', as the
history's segments are, which is why an older build must refuse the vault rather than open it.

Manifest format 2 (#71) adds an optional field to records (`hidden`) and pads the manifest; format 3
(#71's second part) adds the history, whose segments are new objects beside the documents'. Neither
rewrites a document's object. Like a header-only change, it relies on the two-slot commit instead of the
staged-copy sequence below, with one more rule, because an older build ignores fields it does not
know and, opening a manifest it can read, removes as orphans the objects it does not see named:

1. **The upgrade is a commit of its own.** It writes the unchanged state at format 3, with no
   history, into both slots (two consecutive generations) before anything only format 3 can hold
   is written: a history, or for a format 1 vault a hidden document. A format 1 vault goes
   straight to format 3. A crash between those two writes leaves one format 3 slot whose state
   equals the other, older slot's, so an older build that opens the older slot loses nothing.
   Once both slots are format 3, an older build refuses both and never reaches its cleanup.
2. **When:** at the first writable unlock, after repair and cleanup; for a vault opened in
   lost-objects recovery mode, just before its damaged documents are hidden. An upgrade that
   cannot write leaves the session read-only, and the next unlock tries again.
3. **Readers** accept formats 1 to 3; rule 1 still refuses anything else, a format 1 manifest
   carrying a hidden document, and a format 1 or 2 manifest carrying a history.
4. **Tests:** for format 1 and for format 2, the vault opens and is upgraded with its state
   unchanged and its history starting there; termination after each upgrade write leaves both
   slots holding that state, with no history; an upgrade that cannot write leaves the vault
   read-only and whole; a newer format is refused.

**Why the history is a format of its own.** Format 2 can be released before the history is. A
build that knows only format 2 reads unknown fields as absent: given a format 2 manifest with a
history, it would open it, write it back without the history at its next change, and move the
segments to `quarantine/` as orphans, losing the record with no error. Given format 3, it refuses
the vault. The cost is one more upgrade, through the same commit.

## Transaction layout

Migration uses sibling directories of the live vault inside `vault-home/`, on the same filesystem:

```text
vault-home/vault-v1/                    current complete vault
vault-home/.migrate-<operation-id>/     staged replacement
vault-home/.retired-<operation-id>/     previous complete vault during activation
```

`VAULT_FORMAT.md` lists everything the home may hold, and exports refuse the whole home, so a
migration must add these entries to that layout before it writes them.

The operation ID is random and is not derived from patient data. Staging on the same filesystem is
required so directory renames use the platform's atomic rename boundary. Migration must refuse a
different-filesystem staging location.

## Migration sequence

1. Lock the vault and take the same exclusive operation mutex used by create, unlock, reset, and
   passphrase rotation. Do not expose a partially migrated state to another command.
2. Read and authenticate both current header slots, both manifest slots, and every referenced object with
   the old version reader. Resolve manifest redundancy before migration. Do not delete or repair
   unreferenced data after migration has begun.
3. Check target-version support, required free-space reserve, and migration-specific preconditions.
4. Create a private staged sibling directory. Write new header/object/manifest envelopes there
   without plaintext temporary files. Preserve stable record/profile/folder IDs unless the target
   format explicitly requires a reviewed mapping.
5. Re-open the staged vault through the target version's normal reader. Authenticate every object,
   compare plaintext size and a keyed content fingerprint for every record, and compare the complete
   logical snapshot with the source.
6. Sync staged files and directories, then sync the parent directory.
7. Rename the live vault to the retired sibling, sync the parent, rename the staged vault to the live
   name, and sync the parent again. These are the only activation steps.
8. Open the live name through the target reader and repeat header/manifest/object authentication.
9. Only after successful live verification may the retired ciphertext tree be removed. Sync the
   parent after removal. If removal fails, report cleanup as incomplete without using the retired
   vault as an alternative live state.

Passphrases, master keys, derived keys, object keys, and plaintext buffers follow the same
zeroization and renderer-boundary rules as ordinary vault operations.

## Restart recovery

Headers and manifests can only be authenticated with the passphrase or the recovery key, so
migration artifacts are
resolved within the unlock flow, before the vault is opened for any other command; any handling
before the passphrase is entered is structural only. Recovery never chooses a vault by timestamp
alone. "Valid" below means fully authenticated as in step 2 or step 8; no verification result is
trusted from before the interruption:

- Live valid, retired present (valid, or partially removed by an interrupted step 9): keep live;
  remove retired only after re-running step 8 on live and confirming that its target version and
  authenticated operation ID match the retired sibling.
- Live missing, retired valid, stage valid: activate the stage only if its authenticated migration
  metadata identifies the retired vault and re-running step 5 against the retired source succeeds;
  otherwise restore retired.
- Live missing, retired valid, stage invalid/incomplete: restore retired and remove stage.
- Live valid, stage present: keep live and remove the uncommitted stage.
- Live invalid, retired valid: restore retired and report that migration did not complete.
- No single authenticated complete candidate: fail closed and preserve every artifact for recovery.

Authenticated migration metadata in the target manifest must bind the source vault ID, source
format, source generation, target format, and random operation ID. Local metadata cannot by itself
detect restoration of an older formerly valid vault (a portable backup restore compares the
backup with the vault on the device, which is not a trust anchor); the synchronization rollback
trust anchor remains a separate requirement.

## Required test matrix for each migration

- [ ] Golden fixtures for every supported source version and the new target version.
- [ ] Unknown version, downgrade attempt, malformed version, corrupt header, corrupt manifest slot,
      corrupt object, wrong vault ID, and wrong passphrase all fail without mutation.
- [ ] Abrupt termination and deterministic `NoSpace` injection after every file write, sync, rename,
      verification, activation, and cleanup boundary.
- [ ] Restart each interrupted fixture repeatedly and obtain either the complete old logical state or
      the complete new logical state, never a mixture.
- [ ] Compare IDs, profile/folder relationships, names, sizes, keyed fingerprints, and decrypted
      synthetic canaries before and after migration.
- [ ] Restore old and new portable backups with compatible binaries; reject forward-incompatible and
      detectably stale backups without touching the live vault.
- [ ] Run the matrix on NTFS, APFS, Android application storage, and iOS application storage,
      including actual power interruption and full-filesystem conditions.
- [ ] Confirm an older binary refuses the new format and never rewrites it.
- [ ] Independent reviewers approve the new format, migration code, fixtures, and recovery evidence.

The v1 automated suite already confirms that unsupported header and authenticated-manifest versions
fail closed, and samples random wrapping nonces for accidental repetition. The activation and
interruption boxes remain open until a real v2 writer exists.
