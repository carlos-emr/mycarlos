# Durable vault format v1

- **Covers:** the vault's on-disk format, every format number, and the rules for changing it.
- **For:** developers changing what the vault stores, and the security reviewer.
- **Source of truth:** `src-tauri/src/vault.rs`, `src-tauri/src/vault/`; `src-tauri/tests/vault_format_numbers.rs` and a test in `vault.rs` read this page; where this page and the source differ, the source wins.
- **Last verified** against `7c5da7ba33a`, 12 December 2026: previous-name import limits and document links.

- **Status:** Implemented for synthetic-data development; security review required
- **Identifier:** `ca.carlos.mycarlos`
- **Storage root:** `vault-home/` in Tauri's machine-local application-data directory. On Windows
  that is `%LOCALAPPDATA%`, which neither roams nor can be redirected to a network share. Roaming
  data (`%APPDATA%`) was rejected: a roaming profile copies the vault between machines, where each
  locks its own copy of the lock file, both may write, and the last upload wins file by file; it can
  also restore an older authentic state, undoing a passphrase change or a deletion. On every other
  platform the local and roaming directories are the same. A vault therefore stays on the device it
  was created on, and the create screen says so.
- **Earlier evaluation builds:** they used `<application data>/vault-v1/`, first as the vault itself
  (with `vault-v1.lock` and possibly `vault-v1.reset-pending/` beside it), later as a home holding
  `vault/`. On Windows that directory is under `%APPDATA%`, or `%LOCALAPPDATA%` for the last two
  builds before this layout. None of these is migrated, read, or removed; they held synthetic data
  only and may be deleted by hand. The new home has a different name so that, on macOS and Linux,
  the new layout never places an old vault's files inside it.
- **Storage requirement:** the location must confirm directory writes. On Unix-like platforms,
  creation probes a directory fsync and refuses storage that cannot perform one (some network,
  FUSE, and removable filesystems) with `unsupported_storage`. Windows has no equivalent call, so
  the probe cannot detect such storage there; the local application-data directory is what keeps
  the vault off it.
- **Implemented recovery:** the patient passphrase, and a patient-held recovery key (header
  format 2) with a saved or printed kit, set up when a vault is created. There is no vendor key.
- **Approved patient-pilot recovery:** the recovery key and kit, and a portable encrypted backup;
  all three are implemented (see [Portable encrypted backup](#portable-encrypted-backup))

This records decisions D-01, D-02, D-03, and D-05 from the [threat model's mandatory design
decisions](THREAT_MODEL.md#mandatory-design-decisions) for the current local-only vertical slice.
It is an implementation description, not approval to store PHI.

## Key hierarchy

Vault creation generates a random 256-bit master key. Argon2id derives a wrapping key from the
patient passphrase using a unique 128-bit salt, 64 MiB memory, three iterations, and four lanes.
The passphrase-derived key wraps only the master key with XChaCha20-Poly1305. HKDF-SHA-256 derives
separate manifest, object-key-wrapping, and keyed-fingerprint keys from the master key. Each record
has an independent random 256-bit content key, itself authenticated and wrapped by the object-wrap
key. Changing the passphrase therefore rewraps the master key without rewriting every object.

The parameters and algorithm identifiers are stored in the non-secret header. They need target
device benchmarking and independent cryptographic review before release. Raw keys never cross IPC;
Rust zeroizes passphrase request strings and long-lived secret-key buffers where the libraries make
that practical. The vault's own copies of a passphrase (its normalized form, and the lower-case
form the name check reads) are sized once and wiped. Copies it does not control are not, among them those the
strength estimator makes while it scores a new passphrase, the normalizer's working buffers, and
the request as the IPC layer parsed it. At first setup, the checklist asks for the same judgement (`vault_passphrase_rules`) each time typing pauses, so the estimator's copies, and the IPC layer's copy of each request, are made then too, once per pause, not only at Create.

New and replacement passphrases must contain at least 15 Unicode characters, contain no control
characters, and encode to no more than 1,024 bytes. There are no composition rules. A passphrase is
normalized to Unicode NFC before it reaches the KDF, at creation, unlock, and change alike, so the
same visible text derives the same key whichever composition form a keyboard or input method
produces. A passphrase that contains any word of four or more characters from a profile name is
refused outright, since the estimator matches a name only as a whole and a rearranged or joined
name would otherwise score as strong. Then local zxcvbn analysis rejects scores below three using
its common-password/name/pattern data plus myCarlos and the current profile names as context. No
proposed passphrase leaves the process.
Unlock accepts a passphrase shorter than the current minimum, so a vault whose passphrase was set
under an earlier rule stays openable. Input over 1,024 bytes is refused before normalization; every
other length, composition, and strength rule applies to the normalized form. A production breach corpus and independent threshold review remain patient-pilot work.

### Recovery key (header format 2)

A recovery key is 128 random bits from the OS generator, shown once as 26 Crockford base32
characters plus 2 check characters, in 7 groups of 4 (for example `K7Q2-...`). The check characters
are 10 bits of a SHA-256 hash of the key, so nearly every mistyped key is reported as a typo before
any unwrapping. Typing is forgiving: case, spaces and hyphens are ignored, and I, L and O read as 1,
1 and 0.

The header's optional `recovery` envelope holds a random, non-secret `keyId`, the time the key was
set up, and the master key wrapped with XChaCha20-Poly1305 under
`HKDF-SHA-256(ikm = recovery key, salt = vaultId ‖ keyId, info = "mycarlos/recovery-wrap/v1")`, with
`"mycarlos-recovery-v1:" ‖ vaultId ‖ keyId` as associated data. A 128-bit random key needs no
memory-hard KDF. The envelope does not depend on the header generation: every header write (a
passphrase change, redundancy repair, recovery) copies it forward unchanged, and the header's
integrity tag, which covers it in format 2, binds it to each generation.

Setting up a key is two steps. `begin` takes the current passphrase, as a passphrase change does,
since a recovery key opens the vault for good; it generates the key, keeps it and the
passphrase-derived wrapping key in native memory, and returns the key once for display. This is the
only secret the native side ever sends to the renderer. `confirm` checks the whole key as the
patient types it back, all seven groups (fewer are refused), and only then writes a new pair of
header generations carrying the envelope, replacing any earlier key; it returns the vault as it then
is, from the same session, so that a lock cannot fall between the two. When the vault already has a
key, the command asks in a trusted native dialog before it replaces it, after the typed groups were
found right and before anything is written; cancelled there, nothing changes and the pending key
stays, to be checked again or cancelled. The dialog also says that backups saved before then still
open with the passphrase or recovery key they were saved with, and that myCarlos says what to do
about them. The setup asks first why the key is being replaced: whether its kit or note may have
been lost or seen. If so, the app says to save a new backup and then delete the older ones, and
Security shows the steps, kept in webview storage (a file name, nothing secret) until the patient
closes them: first a new backup (or "I have no older backups"), with it or a copy of it kept
somewhere other than the device; once it is saved, the file written, with its size, by the name the
native side reports (an Android document provider gives none, so it is "the backup you just saved",
with the time it was saved; a later save while the steps are open takes its place), and the older
backups to delete: files whose names start with "myCarlos backup", and any renamed, other than the
new one and its copies, wherever they were saved (a folder, a USB stick, or on a phone the Files app
or a cloud drive; myCarlos does not know where). A backup saved in place of an older one is the new
one. A failed backup leaves the steps where they were. If not, it says that the older backups still
open with the old key, so its kit is to be kept safe (if it is destroyed, they open only with their
passphrase), and says nothing about deleting them. A vault that could not finish writing the key, or
that opens read-only when the next unlock or recovery reports a key stored as a lock fell, cannot
save a backup, so the app says to keep the old ones until it can. The key is then stored only if the
typed groups still match and whether it replaces a key is still what the patient was asked about (a
vault that had none may have gained one, or the reverse), checked as it is stored. A vault's first
key is not asked about, as it replaces nothing. The envelope's id is chosen when the key is made, so
that a kit saved before the check can name it. Cancelling, locking, or changing the passphrase first
writes nothing and forgets the pending key. Wherever a key is typed, case, Crockford's look-alike
letters and anything in it other than a letter or digit (dashes, spaces, other punctuation) do not
matter.

While a key is pending, `recovery_kit_save` writes the kit: a plain-text file holding the key, a
four-character label from the envelope's id (not secret), the UTC date it was saved, and what it is
for, with no patient or document names. The key step shows the label beside the key, and a printed
kit carries it with the date it was printed; the page asks for it with `recovery_key_label`, which
returns only that label. Security shows the label and set-up date of the key the vault has (the
snapshot carries the label, from the header's envelope), so that the patient can tell the kit that
works from any other. The name suggested for its file carries the date and the label, so that a kit
for a new key does not take the place of the kit for the key the vault still has, should the new one
never be set up. It is written natively, only to a file the patient picks. For a filesystem path it
is never inside the vault home, is private to the user on Unix, and replaces a link at the
destination rather than writing through it; a document provider's URI (Android) is written directly,
so a failed write can leave a partial kit there. The kit holds the key in plain text by design, and
says that the key works only once the check is finished: a kit saved for a setup that was then
cancelled, or ended by a lock before the check finished, holds a key that opens nothing. The key
step says so. If a lock, or myCarlos closing, ends a setup after the key was shown and before the
patient saw it finish, the next unlock says how it ended: from when the vault's recovery key was set
up, before and after, it tells a key never stored from one stored just as the lock came (whose reply
the setup never saw). A marker in webview storage carries this over a restart; it holds only that
time, never the key, and creating, erasing or restoring a vault forgets it. Setup is the first thing
a new vault shows: the passphrase just typed authorizes it, and Escape or "Lock vault and finish
later" first asks whether to discard the key on screen; confirming cancels the unfinished key and
locks the vault. A lock ends it all the same (on a phone, switching apps locks), and so does a
failure to make the key. If that happens before the key is stored, the vault has no recovery key and
says so in a banner until one is set up; if the key was stored just as the lock came, the next
unlock says how the setup ended. Unlocking a vault that has no
recovery key opens the setup as an offer, at most once a day (the hour it was last offered is kept
in the app's settings on the device, and names no vault; offers are 24 to 26 hours apart at the
least), on the step that says what a recovery key is and asks for the passphrase: it says why it is
there and can be left with "Set up later". No key is made or shown until the patient goes on, so
that none is on screen unasked, where someone else may be looking. It is not opened on a vault that
opened read-only, or over anything held for that unlock: the result of a transfer, or how a key
setup that a lock ended had ended.

**Wrong tries.** Unlocking, recovering with the recovery key and opening a backup each count wrong
tries in a row, apart; a passphrase checked while the vault is open (to change it, or to make a
recovery key) is counted with unlocking. A passphrase or recovery key that does not open it counts,
and a key whose check characters are wrong (a typo) does not. After five in a row, the next try
waits 5 seconds, and each further wrong one adds 5 seconds, to a minute at most. A try made during
the wait is refused before any work, with how long is left, and the screen says it is to slow down
anyone guessing and that what was typed was not checked; a refused try adds nothing to the count.
Each try is counted as it starts, under the same lock as the check, so that tries sent together
cannot all pass, and is taken back off, with the time of the wrong try before it unless another try
has counted since, if it turns out neither right nor wrong (a count cleared since it began is left
alone); a try the app is killed during stays counted, so that killing it is no way round the count.
The right secret clears the count (opening the vault either way clears both of its counts), even if
reading the vault's state after it fails. Creating, erasing or restoring a vault clears the vault's
two counts, as they were about the vault it replaces; the count for backups stays, as the same
backup files can still be tried. (With several vaults on one device, #357, the counts are the
DEVICE's: one set for every vault and for a name that matches none.) The counts, and when the last
wrong try was, are kept in `attempts.json` directly in the app's local data folder, beside the
vault registry and OUTSIDE `vault-home` (earlier builds kept it inside `vault-home`, the folder a
vault backup may copy, where restoring the folder would have reset or restored an old wait). It is
copied over once at start, never deleted from the old place and never replacing a file already at the
new one; an older build used after that keeps writing the old file, which this build no longer
reads, so a downgrade and an upgrade again can restore an old wait. It is written as the vault's
own files are: private to the user, staged in an `.atomicwrite*` folder beside it and renamed over it, and on macOS, Linux, iOS and Android the
folder synced (Windows relies on its filesystem journal), so that closing and reopening myCarlos, or
a power cut, does not clear them. The file is read only as a plain file of at most 4 KiB, never
through a link, and each time the counts are needed rather than as the app starts, so that another
copy of myCarlos open at the same time shares them: each takes the higher count and the later time
of its own and the file's, unless the other has cleared them since (a clear is numbered); a try one
copy takes back off may stay counted in the other, which only lengthens the wait. Two copies trying
at the same instant can still lose one another's count, so copies run side by side can each guess at
the pace of one. Before a vault home exists, or when the file cannot be written (a full or read-only
disk), the counts last for that run only: refusing every try then would shut the patient out of a
vault that can still be read, and a disk that fails to write undoes no more than deleting the file
does. A clock set back behind the last wrong try counts the wait from then, rather than never, even
when the file cannot take the earlier time; a clock before 1970, which reads as unknown, means no
wait, rather than one that never ends; and a file that does not read is passed over for this run's
own counts, which start from nothing. This slows only guessing through the app on this device: a
copy of the vault, or a backup, can be guessed at elsewhere without it, where only the cost of the
key derivation stands in the way; and whoever can delete the file, make it unwritable, set the clock
forward or before 1970, or run several copies of myCarlos at once, undoes or weakens the wait.

`recover` opens a locked vault with the recovery key and a new passphrase. It selects the header as
unlock does, the newest one the key authenticates, and refuses an older one when a newer header for
the same master key exists that the key does not open (a replaced key). The new passphrase must meet
the usual rules; then a new header pair wraps the master key under it and carries the envelope
forward, and the vault opens as an unlock would. If that pair cannot be written at all, as on a full
disk, the vault opens read-only with its passphrase unchanged. A vault that can only open read-only (see
recovery mode below) opens read-only with its passphrase unchanged, since nothing may be rewritten,
so that its documents can still be saved.

**Header formats.** Format 1 headers (no envelope) are still read, with their original integrity
payload. Every header written now is format 2, so a vault moves to format 2 at its next header write;
until then it stays format 1. A generation 0 (legacy, untagged) header is always format 1 and never
carries an envelope. A format 1 header that carries an envelope, or any other version, is invalid.

An earlier build, which knows only format 1, does not read a format 2 header. Once both slots are
format 2 it reports the vault as damaged and changes nothing. While the slots are mixed (the format 2
write of one slot landed and the other did not, or a legacy `header.json` is still there), an earlier
build opens the format 1 header with the earlier passphrase and its repair writes format 1 over the
format 2 slot, undoing the passphrase change or recovery key that slot carried. Do not go back to an
earlier build with a vault this build has written to. From this build on, a slot in a header format
newer than the build knows counts as unreadable: the vault opens read-only and the slot is left alone.
The format number is read before anything authenticates the slot, so a damaged or altered slot can
claim a newer format and keep the vault read-only. Nothing is lost by that: documents can still be
read and exported. The ways out are the build that wrote the slot, or a restored copy of the vault.

Replacing the recovery key, like changing the passphrase, does not change the master key. The
replaced key no longer opens this vault's current headers, but it still opens any earlier copy of
them (a backup, a snapshot), and with it the master key. See "Known limits before release".

## Files and transactions

```text
attempts.json             the device's wrong tries in a row at a secret, and when the last was (no
                          secret); in the app's local data folder beside vault-home, not in it
.atomicwrite*/            attempts.json being written, renamed over it once complete; one a
                          killed write left holds only counts, and stays
vault-home/               holds only what the vault manages; back up as a whole
  vault-v1.lock           stable OS lock file; never rename or delete while the app is running
  set-aside/<UTC yyyymmddThhmmssZ>-<uuid>/  a whole vault set aside by a reset or a restore,
                          headers and all, never removed by the app (#71)
  vault-v1.reset-pending/ a vault an older build retired to erase; set aside at the next start
  .create-<uuid>/         a vault being created, renamed into place once complete
  .restore-<uuid>/        a backup being restored, not yet verified; removed at the next start
  vault-v1.restore-ready/ a verified restore about to replace the vault; finished at the next start
  pending-exports/<uuid>  one per desktop export not yet cleaned up, naming its staging folder
  attempts.json           LEGACY (before #357): wrong tries in a row at a secret; no longer read
                          once copied to the data folder's own attempts.json (below), never removed
  vault-v1/
    header-0.json        non-secret KDF configuration, wrapped master key, optional recovery-key
                         envelope (format 2), and keyed integrity tag
    header-1.json        redundant generation-bound wrapped-key and integrity-tag slot
    manifest-0.bin       authenticated encrypted metadata slot
    manifest-1.bin       authenticated encrypted metadata slot
    objects/<uuid>.mcobj authenticated encrypted record stream
    quarantine/<uuid>.mcobj  an object no manifest named at a writable unlock, moved aside,
                         never removed (#71)
    staging/<job-id>/    incomplete imports, removed after failure or next unlock
    recordings/<id>.journal  a video recording in progress or left unfinished (#359), encrypted
    recordings/<uuid>.mcobj  its growing object, in the object format below
    recordings/<id>.tail     the partial last frame, sealed at a pause
```

Nothing but these entries is ever written to the home, and the home is created private. That is
what lets a readable export refuse every destination inside it without a list of protected names:
saving a copy over the lock file, or as a regular file under the pending-reset name, would
otherwise let a second instance open the vault or block every later unlock, and no copy can land
in `set-aside/`.

An exclusive OS file lock is held throughout each unlocked session and during creation, reset,
and startup recovery. Another app instance receives an `in_use` error before it can read mutable
state or perform cleanup. Locking or closing the owning session releases ownership; the next
instance must unlock and load the current manifests. The lock file lives outside the vault so
reset cannot replace the inode/handle being locked. It contains no secret material.

Nothing erases a vault (#71's third part). A whole-vault reset ("Set vault aside") sets the vault
aside: one rename, under the same OS lock, moves it whole into
`set-aside/<UTC yyyymmddThhmmssZ>-<random uuid>/`, headers and all. It stays encrypted, and the
passphrase or recovery key it had still opens it; the folder's name tells only when it was set
aside. An open, writable vault first records `setAside`, with that folder's name, in its history;
the next vault created in the same run of the app names it in its `created` entry. The app cannot
open a vault set aside yet: the way back is to copy its folder into place by hand, with myCarlos
closed. The app never removes anything from `set-aside/`, so storage grows with each vault set
aside. On a computer, freeing the space means deleting a folder by hand: the confirmation dialog
names it in full. On Android and iPhone the folder is private to the app: only clearing myCarlos's
data in the system settings, or uninstalling it, removes a vault set aside, and that removes every
vault on the device, the one in use too. The dialog says so, and says that someone who knows the
old passphrase can still open the vault set aside until it is removed. This phone limit is accepted
(decided 19 October), and Security no longer offers starting again: only the unlock screen's
"Forgot your passphrase?" does, so no screen sets an open vault aside. A `vault-v1.reset-pending/` an older
build left on its way to erasing a vault, whole or partly erased, is set aside too, at the next
status, create, unlock or reset, under the same lock; while that cannot be done, access and
creation are blocked. Symlink/reparse-point reset directories, and a `set-aside` that is not a real
folder, are rejected. Abrupt-exit tests cover the rename; physical power-cut and filesystem
durability validation remain release gates.

The encrypted manifest contains profiles, nested folders, folder assignments, sanitized document
names that the patient may rename, sizes, timestamps, unverified-source labels, per-record
fingerprints, opaque object names, and wrapped content keys.

**Shared with me (#61).** Files shared to myCarlos from another app, or opened with it, are kept in
one reserved profile until the patient moves each to a person. It is an ordinary format v1 profile
named "Shared with me", added with the first such file, whose id is not random but derived from the
vault id: the first 16 bytes of SHA-256 over `mycarlos:shared-with-me:v1:` and the vault id's 16
bytes, with the UUID version set to 8 (RFC 9562's custom version) and the RFC 4122 variant. Every
other profile has a random version 4 id, which differs from it in the version bits, so no person can
ever have it; the manifest grammar is unchanged and needs no migration. The app shows this profile
as a folder, never as a person: it holds no folders, and its name is not one of the profile names a
passphrase is checked against. A document moves from it to a person by keeping its object, object
key and record id (the encryption binds the vault and the record, not the person) and recomputing
only its fingerprint, which is keyed with the person: the object is decrypted once, through the same
authenticated read as an export, into an HMAC. A document the person already has, by that
fingerprint, stays where it is. Documents move only out of this profile, never between people. No
person may be named "Shared with me", in any case, so the folder is never mistaken for one. A build
from before this change, which knows nothing of the reserved id, would list the profile as a person
named "Shared with me"; no such build has been released, and opening a vault with an older build is
not supported in any case (MIGRATIONS, rule 2). Mutations write the same logical state
into two consecutive generations using a cross-platform atomic replacement primitive. Once the first
generation is durable, the logical mutation is committed; failure of the redundant write is
reported in the snapshot as recovery mode rather than as a failed mutation. Unlock authenticates both slots, selects
the highest valid generation whose objects exist, rejects divergent authenticated states at the same
generation, and repairs only missing or damaged redundancy. If repair cannot write because storage
is full, unlock still permits read/export access in recovery mode. Staging, and ciphertext an
import wrote but never committed (a duplicate, or a batch that failed before its commit), are
removed without relying on a later unlock. Any other object that the opened manifest does not
name, found at a writable unlock, is moved to `quarantine/` rather than removed (#71): it may be
a crash's leftover, or a document a mistake in collecting references would otherwise lose. The
app never removes anything from there. The atomic replacement primitive
stages each header or manifest in an `.atomicwrite*` directory beside it; one that a killed process
left behind may still hold a superseded wrapped key, so a writable unlock and reset remove them.

Three cases open the vault in recovery mode without writing to the vault at all: no repair, no
staging cleanup, and no orphan quarantine. (Before any header is read, an unlock takes the lock file
beside the vault and finishes a reset or restore that an earlier run left unfinished.) First, if no authentic generation has all of its objects, unlock
selects the newest authentic manifest anyway, reports each record whose object is missing or is not
a regular file as unavailable, and refuses to export those records; the remaining records stay
exportable, so one lost object no longer leaves whole-vault reset as the only action. The same
applies when an older generation is complete but the newest authentic one also references an intact
object the older one lacks: falling back would overwrite the newer manifest and treat that object
as an orphan, so the newest generation is opened read-only instead. Second, if a
manifest slot exists but cannot be read (for example a sharing violation or device error), that
slot may hold the newest committed state, so unlock does not repair over it or remove the objects
it may reference. An absent, oversized, or non-regular slot is still treated as damage that repair
replaces. Third, if a header slot exists but cannot be read, it may hold a newer passphrase
generation: the passphrase just used may be one that it has replaced (a change whose second write
did not land leaves the earlier passphrase in the other slot, and that passphrase still opens the
vault, read-only). Whether a slot could be read is taken from the same reading that chose the
header, so that a slot held for a moment by another program is not missed by one and seen by the
other. While the vault is open and writable, a change of passphrase, a new recovery key (when it
is made and when it is confirmed) and a backup are refused if a header slot cannot be read by
then; documents can still be added and changed, which does not touch the headers. A legacy
`header.json` that cannot be read does not make the vault read-only: the slots supersede it.

A vault that cannot be opened is reported as damaged only when every file that holds its state
could be read. If no header opens with what was typed, or no manifest is authentic, and a header
or manifest file is there that could not be read, the error is `unreadable` instead: the files may
be held by another program, or on a drive that is away, and the patient is told that nothing has
been changed and not to erase the vault. It cannot say whether the passphrase was right, since the
header it opens may be the one that could not be read. A slot from a newer build is not counted
here: it opens the vault read-only, but a passphrase that only it holds is reported as wrong.

The snapshot names the reason for recovery mode, because each has its own way out. `lostObjects`:
some records' ciphertext is missing; the patient can restore the vault folder from a backup, or
choose to hide the damaged documents (#71; they used to be dropped). Hiding re-checks the disk
first, marks as hidden as damaged only records that were shown as damaged and whose object is
still missing (if another has gone missing since, it hides nothing and shows that one too),
commits that manifest through the ordinary two-generation write, and leaves recovery mode: the
vault no longer requires those records' objects. A file that came back keeps its document in view;
one that comes back later lets the hidden document be restored. A format 1 vault in this mode is
upgraded first, in a commit of its own. `unreadableSlot`: a manifest or
header slot could not be read and may be newer than what was opened, or a record's object could not
be looked up and may be intact, so nothing is written, not even a removal, until a later unlock can
read it.

An object is **present** when it is a regular file; **missing** when it is not found in a folder
that could be searched (or the folder is gone), or is a directory or special file; and **unknown**
when the lookup failed for any other reason (a permission, sharing or device error), when it is not
found but the `objects` folder is a link or a file (so the folder could not be searched for
certain), or when the object is a link or a Windows reparse point such as a cloud placeholder.
Unknown objects are listed as unavailable but are never offered for removal. Removal names the
documents the patient was shown; if the vault's own list differs by then, nothing is removed.
A vault whose objects stay unknown stays read-only until they can be read: reconnect the drive, fix
the folder's permissions, or tell the sync tool to keep the files on this device. `writeFailed`: a redundant write or repair failed;
a later unlock retries the repair.

Every manifest is checked with the reader's own validation before it is written. A mutation that
would produce a manifest the reader rejects fails as an invalid change and leaves both slots
untouched.

Each header binds its generation into the master-key wrapping operation and carries a separate
master-key-authenticated tag over the KDF configuration and wrapped envelope. That tag lets unlock
reject a genuinely newer passphrase generation while recovering from a newer slot whose still-valid
JSON has been corrupted. A single `header.json`, the layout before the two slots, is still accepted
once and migrated; format v1 keeps that path, though no vault from an earlier build is read (see
the storage root above).

Before a decrypted manifest can drive a filesystem operation, the reader checks format and vault
identity, unique profile/folder/record/object IDs, folder ownership and acyclic depth, record-folder
ownership, exact v1 object-name syntax, wrapped-key/fingerprint encodings, metadata bounds, and that
every object is a regular file rather than a link. The non-secret header is limited to 16 KiB and
each encrypted manifest slot to 16 MiB before allocation, so a corrupt local file cannot request an
unbounded metadata allocation.

Imports stream arbitrary files in 1 MiB chunks. XChaCha20-Poly1305 authenticates every chunk with
the vault ID, record ID, chunk index, and final-chunk marker as associated data. Files are encrypted
and verified in a per-job staging directory; a batch becomes visible only after every non-duplicate
input succeeds and the next manifest generation is durable. Duplicate fingerprints are keyed and
scoped to a patient profile. A failure before the first manifest commit leaves the prior manifest
authoritative and immediately removes newly moved ciphertext. A failure after that commit returns a
successful import in recovery mode because the new manifest is already authoritative. The native
picker offers PDF documents, JPEG and PNG pictures and (where a video can be added) videos, and batches are limited to 100 files so the picker bridge does not hold
an unbounded number of open handles in one transaction. Individual file size is not capped;
constant-memory chunking keeps large medical files possible, while available storage and future
vault-quota policy remain separate concerns. The filter does not validate PDF structure or make a
future renderer safe.

Exports stream authenticated plaintext only into a destination explicitly chosen with the native
save dialog. Filesystem-path destinations are written to a temporary file in a
`.mycarlos-export-<uuid>` folder beside the destination and atomically replaced only after
authentication and syncing succeeds. That folder is recorded first in `pending-exports/` in the
vault home: one file per export, named by its UUID and holding the staging folder's path in the
platform's native encoding (raw bytes on Unix, UTF-16LE on Windows). The entry reveals the folder
the user exported to, never the document's name. When an export ends, successfully or not, it
removes the folder and then its entry, keeping the entry if the folder could not be removed. Startup
status, creation, unlock and reset remove any folder that a killed process left, then its entry,
skipping exports still under way in the same process (another instance, sweeping after this one's
session locked, can remove a copy not yet renamed, which fails that export cleanly); outside the
vault home they only remove a real directory (not a link) with that exact name. An entry is kept for
a later start when it cannot be read, when something else has taken its folder's name, or when the
folder's parent is missing, as when its drive is not connected; that last is a best guess, and a
drive remounted elsewhere loses its entry. If the entry cannot be written for any reason, as when
the vault's disk is full, the export still runs, untracked. Content-provider destinations, where
atomic rename is unavailable, receive a second streaming pass only after a complete authentication
pass. The UI warns that the exported copy is outside vault protection.

Nothing is deleted (#71, the owner's decision of 16 October). Hiding a document commits, through the
ordinary two-generation write, a manifest that marks its record hidden, with when and why
(`patient` or `damaged`); its ciphertext, wrapped key and every other detail stay. The library
leaves hidden documents out of every view but **Hidden**, which lists them with their size and
offers Restore, which clears the mark. A document hidden as damaged whose file is still missing
cannot be restored, since the vault would require that file again. Backups carry hidden documents
and their objects; a document hidden as damaged is carried with its object only if the file is
there, and a restore accepts it without one. Plaintext exported earlier, and copies in filesystem
snapshots, device backups or a future synchronization service, are outside the app's control.
No viewer, synchronization, analytics, or CARLOS provenance is implemented.

Every removal from storage goes through one helper that names what it removes: a create or
restore stage, an import's staging or uncommitted ciphertext, an export's stage or journal
entry, the superseded `header.json`, what the atomic replacement primitive left, and a history
segment the committed manifest no longer names (below). No kind covers a vault: a reset or a
restore sets it aside (above). Direct
`std::fs` removal is disallowed crate-wide by `src-tauri/clippy.toml`, which CI enforces, and a
scripted session of every document command checks that every object a record ever named is
still there, byte for byte.

### Manifest format 2

Format 2 (#71) adds each record's optional `hidden: {atMs, reason}`, and pads the manifest's JSON
plaintext with spaces, which JSON ignores, to a size class: the next power of two, at least
4 KiB, at most the 16 MiB slot limit less its 40 bytes of nonce and tag. A manifest file's size
then tells only roughly how much the vault holds. Format 1 manifests are still read, unpadded; a
format 1 manifest with a hidden record is refused.

### Manifest format 3 and the history

Format 3 (#71) adds the history: `history: {count, head, segments: [{id, objectName, wrappedKey,
firstSeq, entryCount}]}`, left out while empty. Formats 1 and 2 are still read; a format 1 or 2
manifest with a history is refused. It is a format of its own, not an addition to format 2,
because format 2 can be released before the history is: a build that knows only format 2 reads
unknown fields as absent, so it would open a format 2 vault with a history, write its manifest
back without one, and move the segments to `quarantine/` as orphans, losing the record with no
error. It refuses format 3 instead.

A writable unlock of a format 1 or 2 vault upgrades it to format 3 at once, in a commit of its own
that changes nothing but the format and the generation: both slots hold format 3 before anything
only format 3 can hold (a history; for format 1, a hidden document) is written. A crash between
the two upgrade writes leaves one format 3 slot holding the same state as the older slot, with no
history, so an older build that opens the older slot loses nothing; once both slots are format 3,
an older build refuses both (it reports the vault as damaged), and never reaches its orphan
cleanup. An upgrade that cannot write leaves the session read-only, as a failed repair does; the
next unlock tries again. A vault opened in lost-objects recovery mode is upgraded when its damaged
documents are hidden. See `MIGRATIONS.md`, "Manifest additions".

**What is recorded.** One entry per event, appended in the same commit as the change it records,
so that neither is ever committed without the other: the vault created; the history started (in a
vault an earlier build made, at its first recorded event); each unlock, with the secret that opened
it (`passphrase` or `recoveryKey`) and how the session before it ended; a document imported
(`how: "picked"`, `"camera"` for a photo taken in myCarlos, or `"shared"` for a PDF received from another app), renamed (old and new name), moved (the folders before and after, by id and by
their names then), hidden (`how: "patient"` or `"damaged"`) or shown again; a readable copy saved,
and where; a recovery key set; a backup saved, and where; a backup restored (`how: "replaced"`
when it set a vault aside); and the vault set aside, with the folder it went to, when it was open
and writable then. A vault created after this run of the app set one aside names that folder in
its first entry's `place`. An entry about a
document names it as it was called at that moment. Read-only sessions record nothing. Changing
the passphrase, profiles and folders themselves are not recorded.

**Locks are recorded at the next unlock.** Nothing is written when the vault locks, so that a lock
never waits on a write or fails over one. The app remembers, in memory only, when and how the
session ended (`lockedAt:<ms>:app`, or `:nativeDeadline` when the native idle backstop locked it),
and the next unlock in the same run of the app records it as `previousSession`. After the app
restarts it records `notRecorded`. A session that could not record its own unlock (a read-only
one, or one whose unlock entry could not be written), or that left read-only after a failed write,
leaves no note of its own: the note waiting from before it is kept and `;notRecorded` added, so
the next recorded unlock says both how the last recorded session ended and that one went
unrecorded after it. The vault can therefore show a session's start, but its end only as well as
this run of the app knew it.

**Entries and the chain.** An entry's canonical form is the UTF-8 JSON of these fields, in this
order, with no whitespace, absent fields left out, integers as integers, and strings escaped as
JSON requires and no more (non-ASCII characters are written as themselves; there is no Unicode
normalization, so the bytes are hashed as written):

`seq, atMs, app, event, recordId, profileId, folderId, name, oldName, from, fromTotal, to, toTotal,
how, place, placeSha256, previousSession, prev`

`event` is one of `created`, `historyStarted`, `unlocked`, `imported`, `renamed`, `moved`,
`hidden`, `restored`, `copySaved`, `recoveryKeySet`, `backupSaved`, `backupRestored`,
`passphraseChanged`, `profileCreated`, `profileDetailsChanged`, `folderCreated`, `folderRenamed`, `folderMoved`, `setAside`. A folder is
`{"id", "name"}`. A profile's or folder's entry gives its `profileId` (a folder's also its
`folderId`) and its `name` afterwards, except `profileDetailsChanged`, which records only
`profileId` and never the identity values. Renaming a person's top-level folder label is
`folderRenamed` with `how: "personFolder"`, the unchanged person's `profileId`, and
`oldName`/`name`. It has no `folderId` or `recordId`: no ordinary folder or document
was changed. Only the profile's displayed label changes; its identity details, IDs,
document bytes, signatures and previous history stay untouched. This uses existing
event and optional fields without changing manifest format or canonical entry order;
older readers can parse, verify and append it. A reader that does not label this
method specially can show “Folder renamed” with its old/new names and the method
marker. Shared intake also gives the reserved source
`profileId`; its move to a person records `moved` with `how: "shared"` and the destination
`profileId`, even when both locations have no folders. The move and its history entry commit
together. For folder events, `folderCreated` gives in `to` the folder it was made in,
`folderRenamed` the `oldName`, and `folderMoved` the folder it left in `from` and the one it is in
now in `to` (none for "My records"). `passphraseChanged` says in `how` what replaced it: the
passphrase in Security (`passphrase`), or the recovery key at the unlock screen (`recoveryKey`,
right after that unlock's entry, in the same commit). No passphrase or key is ever recorded. A move names at most 32 folders on each side and then gives `fromTotal` or
`toTotal`; a place longer than 256 characters is cut there and `placeSha256` holds the SHA-256 of
the whole, so that no entry can outgrow a segment.

The AI helper's text export (#72 part B) is `copySaved` with `how: "anonymizedText"`, the
document's `recordId` and `name`, and the `place` the text file was saved, cut and hashed
as for any copy. Never the text or the details removed. (The anonymized text keeps no
date, so there is no day count to record; the list of what was replaced stays in memory
for the open window only and is never written.) Older readers show it as a copy saved, with its method as written.

- `hash(entry) = SHA-256("mycarlos/history/v1" ‖ 0x00 ‖ canonical JSON)`, in lower-case hex.
- `prev` is the previous entry's hash. The first entry's is the genesis value,
  `SHA-256("mycarlos/history/genesis/v1" ‖ the vault id's 16 bytes)`.
- `seq` counts from 0. The manifest's authenticated `count` and `head` (the last entry's hash) pin
  the end, so a changed, missing, reordered or cut-off entry shows, at the first `seq` that does
  not follow.

Test vectors, which a test in `src-tauri/src/vault.rs` checks against this file. For the vault id
`00112233-4455-6677-8899-aabbccddeeff`:

- genesis: `c5ecb0cf1c9d1c151c148ab3ab2f3b7deca1fc15094948bb486eced0c990fa60`
- entry 0: `{"seq":0,"atMs":1767225600000,"app":"0.1.0","event":"created","prev":"c5ecb0cf1c9d1c151c148ab3ab2f3b7deca1fc15094948bb486eced0c990fa60"}`
- its hash: `1577ce4e606eab3176352f79ffcfaf9b5597ecfdd6bc02601430fd3211573f7c`
- entry 1: `{"seq":1,"atMs":1767225660000,"app":"0.1.0","event":"renamed","recordId":"10000000-0000-4000-8000-000000000001","name":"Écho \"cardiaque\".pdf","oldName":"scan.pdf","prev":"1577ce4e606eab3176352f79ffcfaf9b5597ecfdd6bc02601430fd3211573f7c"}`
- its hash, the head: `0178d36064227e0af099fb7c2d51cf80da017fca9e41a96cd59ccb5a18348c78`

**Segments.** Entries are kept in segments of exactly 64 KiB of plaintext: entries one per line,
then spaces. A segment is closed when the next entry would not fit. Each is an object in
`objects/`, named like a document's and encrypted in the same chunked envelope under a random key
of its own, wrapped by the object-wrap key with the associated data
`"mycarlos-history-segment-v1:" ‖ segment id`; the segment id stands where a document's id does in
each chunk's associated data. Every segment's file is the same size. Filler segments, holding no
entry (`entryCount` 0, `firstSeq` 0) and listed after the others, make the number of segments a
power of two, so that the count of segment-sized files shows only about log₂ of the history's
length.

**Appending.** The last segment is rewritten copy-on-write with the new entries after its own,
with new segments when it is full and new fillers when the count passes a power of two: the new
objects are written and made durable, the manifest naming them is committed, and the superseded
segment is unlinked between the two manifest writes. A failure before the commit removes what it
wrote; a crash there leaves objects that orphan cleanup moves to `quarantine/`. A last segment that
is gone or does not authenticate is kept as it is, and the new entries start a segment of their
own: the chain goes on from the head the manifest pins, and a check shows the gap. Segments are
not required objects: a missing one never stops the vault opening.

**Backups and restore.** A backup carries every segment that authenticates; one that is gone or
damaged is left out. A restore takes segments as optional, authenticates those present, and, before
the restored vault is put in place, appends `backupRestored` to its history (a backup made by an
earlier build becomes format 3 there and starts its history). Whether the vault on this device
"differs from the backup" leaves the history and the format out of the comparison, since every
unlock, and every backup saved, adds to the history.

**Verified read-only view, kept on the device.** While the vault is unlocked, the Security
screen can request the history. Native code reads every encrypted segment in order and returns
display rows over IPC only for entries it has authenticated from one of the chain's two pinned
ends. From the start: entries before the first segment that is missing or does not authenticate,
while each follows the one before from the genesis value, and never past the manifest's count.
From the end (the owner's D146): entries after the last such segment that holds entries (a damaged
filler segment hides nothing), walking back from the manifest's
pinned head while each is the `prev` of the one after it with the number before it, so that the
last is number `count - 1` and its hash is the head; none is shown twice. With the rows it returns
`complete`, true only when the rows from the start are the whole chain the manifest pins (its
count and head). When it is false, Security shows a notice dated from the native fields: "Part of
this history is damaged. Events between <date> and <date> can't be checked and aren't shown." (or
"after <date>", "before <date>", or that none are shown), with a marker in the list where the gap
is (the owner's D129 and D146, mycarlos#120). It also returns `everyEventShown`: whether the rows from
the start and from the end, in order, are still the whole chain the manifest pins, so that only
segments holding no entries (padding) are damaged. Security then says instead "Part of the storage
for this history is damaged, but every event checks out and is shown." and marks no gap (#120 C1).
The notice follows those fields only; the renderer never
works it out. Its dates are the entries' recorded times, so after the device clock was set back
the first can read later than the second; the order shown is always the chain's. A damaged
segment is never opened or shown.
Those rows include recorded names, folder labels, times, methods, session notes and saved
locations (including file paths or provider addresses). Native record/profile/folder identifiers,
chain hashes, wrapped keys and object paths are not returned. Some entries lack person context;
folder labels are not complete paths and saved locations can be shortened. A lock request
cancels the read; the renderer conceals content while confirming the lock and ignores late
responses from an earlier view or session.

The view never edits entries or saves a separate history file: the owner chose (#71, 19 October) a
history recorded automatically and tamper-evident on the device, with no auditor export. A backup
carries it only as part of the encrypted vault. The view does not overcome rollback of a complete
vault or an inaccurate device clock; those limits and the outside-anchor follow-up remain.

### Manifest format 4: optional profile identity details

Format 4 adds optional `fullName` and `birthDate` to each patient profile in the encrypted
manifest. `fullName` is a trimmed nonempty name, bounded by the existing 120-character name
limit. `birthDate` is an exact Gregorian `YYYY-MM-DD` date (year 0001–9999). Blank details
are omitted, not serialized as null. Shared with me is a reserved location and cannot carry
identity details. Formats 1–3 must not carry either field, including null; such manifests are
refused. No identity details are written to plaintext headers or filenames.

Creation and editing validate dates natively. A new birth date cannot be later than the
current local calendar day supplied by the renderer; that day must itself be within one day
of the native UTC date, covering time zones without trusting an arbitrary future date.
Structural validation of stored dates does not depend on the clock, so a clock correction
does not damage an existing vault. Editing details records `profileDetailsChanged` with only
`profileId`, never the old/new full name or birth date. Details and that history entry use the
existing atomic recorded mutation. Read-only recovery sessions cannot change them.

A writable unlock upgrades formats 1–3 using the existing two-slot upgrade transaction,
before new fields or events can be written. Profiles, records, folder assignments, document
objects and existing history are retained. If recovery makes the vault read-only, it stays in
its older format until a writable unlock is possible. Backups and restores preserve identity
details. A backup made by a format-4-capable app requires a format-4-capable app to restore;
an older app refuses the newer manifest. Keep a pre-upgrade backup if returning to an older
build is needed; there is no lossy downgrade or silent removal of identity details.

**What an older build shows.** A build that knows only formats 1–3 (every build before format 4)
cannot tell a newer format from damage. Once both slots are format 4 it reports the vault as
damaged or incomplete, and a backup saved from it as not a complete myCarlos backup; it changes
nothing either way. From format 4 on, a manifest that decrypts under the vault's key but declares
a format newer than the build's own is told apart from damage, and only its format number is
read: unlock and recovery refuse with `vault_newer_format` ("This vault was saved by a newer
version of myCarlos. Update myCarlos to open it. Nothing was changed."), and checking or restoring
a backup refuses with `backup_newer_format` ("This backup was saved by a newer version of
myCarlos. Update myCarlos to restore it. Nothing on this device was changed."). A newer slot
beside one the build can open is handled as before: a crash between a newer build's two upgrade
writes leaves nothing in the newer slot that the other lacks, so the vault opens from the other
slot, and redundancy repair may write over the newer one. A manifest that does not decrypt, or
declares a known format and fails its checks, is still damage.

Shared PDF hints are not saved in the manifest or history. Only explicitly labelled patient
names (Patient name / Patient full name) and optional exact ISO dates (DOB / Date of birth /
Birth date) from the existing sandbox helper's bounded first-page text are considered.
When a date is present, its label must be adjacent to the name label (ignoring blank lines);
possibly truncated text and repeated identity labels yield no hint. The existing reader may
flatten visually separate PDF text positioned with `Td` or `Tm`; visual positioning alone is
not an identity boundary. The two tiny test PDFs are handwritten FAKE fixtures: `labelled.pdf`
uses an explicit `T*` text-line break; `flat-text.pdf` uses `Td` positioning and deliberately
finds no identity. They are not representative CARLOS output or clinic captures. Bundled dev
PDFs using `Patient:` and positioned text do not demonstrate this suggestion feature.
Conflicting or malformed labels, unsupported layouts, encrypted PDFs without an unlocked
copy, missing text and unavailable helpers yield no hint. No OCR or free-text date guessing
is performed. The hint never changes source verification and never moves a record by itself.
The patient must press Move; the existing move and its history entry remain one operation.
Dismissals and extracted hints last only for the unlocked session. Clinic pickup and automatic
clinic-to-person links remain dependent on portal linking and authenticated delivery intake
(portal #41 M2/M4); this change introduces no clinic queue, network client or trust claim.

## Backup and restore behavior

On Apple platforms the vault is deliberately stored in the application data/Application Support
area so normal device backups can carry its ciphertext. A restored vault still requires the
patient passphrase. No plaintext cache is created or marked for backup. Android cloud backup is not
promised and the generated Android application manifest is configured in CI with
`android:allowBackup="false"` and `android:fullBackupContent="false"`. Android 12 and later ignore
both for device-to-device transfer, so the same step writes data extraction rules that exclude every
storage domain from `<cloud-backup>` and `<device-transfer>`. Checked-in build logic rejects an
Android build unless those generated-manifest settings and the rules file are present; Android users
move a vault with the portable encrypted backup below, and physical OEM transfer testing remains.

A forgotten passphrase is replaced with the recovery key, if the patient set one up. Without it, the
only fallback is a typed-confirmation whole-vault reset followed by a trusted native confirmation
dialog, which sets the vault aside and starts an empty one; without its passphrase, the vault set
aside cannot be opened. OS cloud backup is to be excluded
where the platform permits, now that the portable backup exists; that is separate, per-platform
work.

### Portable encrypted backup

A backup is one `.mycarlosbackup` file holding the vault's ciphertext as the patient sees it. Every
document is authenticated as it is copied, so a damaged one fails the backup, naming the problem
while the vault is still there, rather than the restore. The refusal carries that document's id
(never its name), and the screen names the document. The patient is told to keep older backups
and get help recovering the document from a good copy or backup before trying again. A corrupt
file hidden by the patient is still required in a backup.

```text
"MYCARLOS-BACKUP\n"                      16-byte magic, format 1
entry*   kind (1 header, 2 manifest, 3 object) | name length (u16) | name | length (u64) | bytes
         the newest authentic header (JSON), the current manifest slot, then every referenced object
trailer  0xff | length (u32) | JSON {format, vaultId, manifestGeneration, createdAtMs,
         entries: [{kind, name, length, sha256}]} | HMAC-SHA-256 tag (32 bytes)
```

The tag covers the magic and the trailer, under `HKDF-SHA-256(master key, salt = vaultId,
"mycarlos/backup/v1")`. The trailer lists every entry's length and SHA-256, so the tag covers the
whole file. Document content, names and details are already encrypted, so no plaintext of them is
written at any point; the header's key envelopes (passphrase and recovery key) are what open it.
Readable in the file: the vault id, the header and manifest generations, the backup's time, the
KDF salt, the recovery key's id and set-up time, and each object's opaque name, length and hash,
so the number of documents and their sizes. Whoever holds a backup can try passphrases against it
at the cost of Argon2id per try, as with a copy of the vault. A read-only vault is not
backed up, since what it shows may not be what it holds. Saving streams with constant memory, as a
transfer the automatic lock waits for, to a file the patient picks (never inside the vault home),
replaced atomically only once complete. The name suggested for it carries the date it is saved, on
the patient's own calendar (the page gives it as `YYYY-MM-DD`, checked natively, with the UTC date
if it gives none), and the label of the vault's recovery key, if it has one (`myCarlos backup
2026-09-30 7F3A.mycarlosbackup`), so that backups from different days or keys do not take each
other's place. A saved backup reports the name of the file written, where the platform says it,
and its size.
A backup that fails for want of space, a storage error, unreadable files or a lock says that none
was saved and to keep the older ones. On Android, the picker makes a new document or hands back an
older one the patient chose to save over, and opening it empties it (the provider may empty it as it
opens, even if the open then fails): a failure before myCarlos has it open says that an empty file
may be left there to delete, and to keep any backup that is not empty; a failure after says that the
file there may be empty or incomplete, and emptied if it was an older backup, and to delete that
one, not the other backups. What may be left on Android is said after any backup failure; for a
backup a lock cut off, it is told, with the rest, after the next unlock, or at once if that lock
fails while the screen is shown. When the steps for older backups name no file (Android), such a
failure takes them back to saving a new backup first.

A backup opens with the passphrase, and the recovery key if it had one, that the vault had when it
was saved, not with any set up since; a restore that is refused for either says so in those words,
not the unlock screen's.
A backup file that cannot be opened at all (for example, one a cloud folder has not brought to
the device) is refused with advice to copy it to a local folder first, and nothing changes.

Restoring happens while no vault is open. The patient picks the file and gives its passphrase or
recovery key. An inspect step reads only the header and manifest and reports what restoring would
replace: nothing, the same vault unchanged, the same vault differing from the backup (its
documents, passphrase or recovery key; or it could not be read to tell), a different vault, or a
vault whose header could not be read at all, so that which one it is cannot be told (it is not
called a different one). The screen spells this out and requires an explicit agreement before a
changed, different or unreadable vault is replaced. Replacing any vault is then confirmed in a
trusted native dialog, as a reset is; the native side works the preview out again itself and puts
it in the dialog. The restore itself:

1. opens the header with the credential, as unlock would, and checks its integrity tag. The file
   is opened again for this, so the restore works the preview out once more from what it has
   opened, and refuses if it is not the one the patient confirmed: another backup put in the
   file's place meanwhile (in a shared or synced folder), or a vault that changed or appeared;
2. streams every object into `.restore-<uuid>/` in the vault home, hashing each, accepting only the
   manifest's objects, each once, in any order;
3. checks the trailer's tag, that it lists exactly the entries read, and that nothing follows it;
4. writes the header and manifest into the stage, opens it as unlock would (it must be complete and
   writable), and decrypts every object to authenticate it;
5. renames the verified stage to `vault-v1.restore-ready/`, then sets the live vault aside, as a
   reset does, and renames the restore into place. Nothing is erased; the restored vault's
   `backupRestored` entry says `how: "replaced"` when there was a vault to set aside.

Any failure before step 5 removes the stage and changes nothing else. So does a failure in step 5:
a failure to retire the live vault, or to rename the restore into place once it is retired, in
which case the retired vault is renamed back first. The verified copy is then discarded, so that a
restore reported as failed cannot happen at a later start. It is renamed back to a stage's name
before it is removed, and a start never puts a `restore-ready` directory without a header in
place, so a removal cut short cannot either; where it cannot be renamed, its header is removed
first, for the same reason. Only if the retired vault cannot be renamed back, or the verified
copy's header cannot be removed, is the copy kept whole (as the one vault left, or as what the next
start puts in place): the patient is told to close and reopen myCarlos to finish the restore, and then to
open the vault with the backup's passphrase or recovery key. From step 5 on, each step is one rename, and every start repeats whatever is
left: status, create, unlock and reset put a waiting restore in place first when the live vault
is already set aside, then set aside a vault an older build retired, then activate a restore
still waiting. The restored
vault is left locked; it opens with the passphrase or recovery key it was backed up with. The
restore always takes the whole backup: an older backup brings documents hidden since back into view, and
the passphrase and recovery key it was made with, and the screen and the native dialog say so
before the patient agrees. On Android a backup is written straight to the document the provider
returns, so a failed or cancelled save leaves an incomplete file there (which a restore refuses)
in place of what that document held. Everything that would refuse the backup is therefore checked
first, as the backup checks it (a read-only vault, the header, the manifest slot, every document),
before that document is opened and emptied; only a failure while the backup is written, or a lock
or change that comes between the check and the writing, can leave it emptied.

### Profile handover package (#360 PR 1)

One person's records in a file of its own, `.mycarlosprofile`, with a key of its own, for another myCarlos
to read. It is **not** a backup: a backup carries the vault's header and so hands over the vault's master key,
while a package has none of the source vault's keys, ids, names or devices in it. Package format **1**. It is
not a vault or manifest format: nothing in the vault changes when one is written, and the vault does not read
one in this step (the writer and reader are in `src-tauri/src/vault/profile_package.rs`; the export and import
commands follow).

```text
"MYCARLOS-PROFILE"                      16-byte magic
header length (u32) | header JSON       {format, packageId, keyKind: "key"|"passphrase", kdf?, wrappedPackageKey}
entry*   kind (u8) | name length (u16) | name | length (u64) | bytes
         manifest (kind 1, first)       encrypted JSON, padded to a size class
         object   (kind 2, many)        one MCVO1 object each, in the manifest's order
         digests  (kind 3, last)        encrypted: each object's id, size and plaintext SHA-256
trailer  0xff | length (u32) | JSON {format, packageId, entries[]} | HMAC-SHA-256 tag (32 bytes)
```

- **Keys.** A random 256-bit package key is wrapped under either a generated 128-bit key (HKDF, shown as 7
  groups of 4 like a recovery key, with check characters of its own so that a recovery key typed here is
  named as one; never stored) or the Argon2id of a typed passphrase (the vault's own
  parameters, and the vault's rules for a new passphrase). The manifest key, the object key and the tag key
  come from the package key and the package id with labels of their own (`mycarlos/profile-package/v1/...`).
  An object's key comes from the object key and the object's id, so the manifest, which comes first, carries no
  per-object key. Nothing is related to a vault key; two exports of one person differ in every byte.
- **Objects.** The chunk format is the vault's own (`MCVO1`, 1 MiB frames, XChaCha20-Poly1305, a final flag
  on the last chunk), with the **package id where a vault id would be** in each chunk's associated data. The
  stored length of an object is fixed by its size (25 + 21 per chunk + size; an empty object is one empty
  final chunk), so an object streams from the source vault into the package one chunk at a time with no
  readable copy anywhere, and a source that is not the declared size is refused.
- **The manifest** is the person's identity details, the folder tree, the records (name, source label, media
  type, dates, folders, whether hidden, their objects, AI answer details, carried clinic evidence as JSON) and
  the history excerpt if it was kept (at most 2,000 entries, the latest). **Every folder, record and object
  id in the file is made by the writer**: the exporter builds its manifest with the vault's own ids to say which
  source goes with which object, and none of them reaches the file, so an export cannot be matched to the vault or
  to another export of the same person by an id. It is checked on writing and on reading: bounded counts, names that are
  names, unique ids, every folder's parent present, no cycle, depth at most 64, every record in folders that
  exist, an object used once, sizes within a terabyte.
- **Padding and the clear.** The manifest and the digests are padded with zeros to a size class (a power of
  two, at least 16 KiB, at most 16 MiB: the largest manifest a vault can hold, so a package that fits can be
  taken, and what a reader parses is bounded by that), and the padding is checked. In the clear: the magic, the package id,
  the KDF salt, the entry names (a random id each), their lengths and the SHA-256 of their ciphertext. That
  shows how many documents and how large; it shows no name, no vault id, no device, no clinic, and not the
  time of the export.
- **Order and trust.** The plaintext hashes are written after the objects because they are known only once an
  object has been streamed; the manifest is first so that it can be inspected on its own. The tag is last and
  covers the header and every entry's hash, so **nothing read from a package is trusted until the reader's
  `finish` has returned**, and `finish` returns a `Verified` value that the import's commit must be given. A
  reader stages what it reads and commits after. Inspect can already refuse a cut, altered or extended file
  without reading an object: the manifest gives every entry's size, so `verify_tail` jumps to the digests and
  the trailer, checks the tag, the entry list and that nothing follows (it does not check object bytes).
  The header and the manifest are read for their `format` first, so a newer myCarlos's file, with fields or key
  kinds this build does not know, is "made by a newer myCarlos", not "unreadable". A writer that has failed
  writes nothing more.
- **Refused.** A wrong key (a damaged header looks the same), a typed key whose check characters are wrong, a
  package format newer than this build's, a file that is cut short, has a changed byte anywhere, bytes after
  the trailer, an entry swapped, repeated or missing, a trailer that lists what the file does not hold, or a
  declared length past the limits (checked before anything is allocated).

#### Exporting one person (#360 PR 3)

`vault::profile_export` writes one person's documents to a package; three commands (`vault_profile_export_prepare`, `_pick`, `_picked`) wrap it, and the screens are a later pull request.

- **What goes in:** the person's identity details and former names, their folders, and every document with its name, source label, media type, dates and folders; the original PDF of a signed document; every AI answer, shown and superseded; the clinic evidence (`carried`, built from the filed delivery and the link by `carried::from_filed`, which checks it stands up on its own); and the history excerpt, the latest 2,000 record-level events about the documents that go (a switch, on by default). A document the patient hid arrives hidden. A hidden **person** can be exported (the package never carries the person's flag: a handed-over profile arrives visible).
- **What is left out, and counted:** a document hidden as damaged (its file cannot be read), and clinic evidence that would not stand up alone (the document still goes). Shared with me is not a person and is refused, as is recovery mode.
- **One pass, one snapshot.** The session is held as for a backup, so the package reflects one generation of the manifest, and a lock or a cancel stops it between chunks. Each document is decrypted a chunk at a time into the package's encryptor; nothing readable is kept. Every id in the package is made by the writer.
- **Read back before success.** The file is written beside the destination (never inside the vault home), flushed, rewound and read back with its key: the end and the tag first, then every object decrypted and hashed, then the whole verified, and it must hold exactly the objects, sizes and hashes the writer saw. Only then is it renamed over the destination; a failure at any step leaves the destination as it was and no temporary file. On an Android document provider (no rename) it is written and read back in place. The history entry (`profileExported`: the person and the place, no document names) is taken after that.
- **Keys.** The key is generated at `prepare` (7 groups of 4, shown once, held only in the app's memory until the file is written, never stored in the vault) or the patient's typed passphrase, checked at `prepare` against the vault's rules for a new passphrase (the person's own names may not be in it) and **refused if it is the vault's own** (tried against the vault's header; a file that holds one person's documents must not open with the key to all of them).
- **Not here yet:** the screens, the key's printing, the phone share sheet, import, and the "Hide this person" offer.

#### Importing a person (#360 PR 4)

`vault::profile_import` makes a new profile from a package; four commands (`vault_profile_import_pick`, `_key_kind`, `_inspect`, `vault_profile_import`) wrap it, and the screens are a later pull request.

- **The package is hostile even after its tag checks out.** Anyone with the key can make one. Every count and size is capped before anything is allocated (the package's own limits first; then this vault's: a folder no deeper than the vault holds (31), folder and person names cut to 120 characters, a manifest that fits). Fields the vault fixes for its own records are set, not taken: the source label, the media type and "added" times (never later than now). A package never says what is verified.
- **Previous names.** Package format 1 accepts at most 64 entries; this vault stores at most 16 distinct names after trimming and Unicode NFC deduplication. Inspect warns and disables adding a new copy if more than 16 distinct names would be lost; import repeats the check before staging. A longer list with duplicates is deduplicated before the vault limit, so all distinct names are kept when there are 16 or fewer. Lists with at most 16 entries retain their existing preview behavior.
- **Inspect reads nothing but the header, the manifest and the end of the file** (the tail check: tag, entry list, no trailing bytes), with the key; it shows the person's label and the counts, and whether this vault has them. `vault_profile_import_key_kind` reads the key kind from the header alone, so the screen asks for a key or a passphrase as the file needs.
- **Duplicates are found by content, not by name.** The same file is recognised by its package id (`importedFrom`); another file of the same documents is recognised by the SHA-256 of its original PDFs, which the package's digests give before any document is read, against the original PDFs this vault holds. The patient is told which profile, and must ask for a second copy. A second copy of the same file has no `importedFrom` (one file makes one profile).
- **One commit, or nothing.** Each document is decrypted a chunk at a time out of the package and re-encrypted under this vault's own keys (a new object key and nonce prefix, this vault's id, a record id made here); a new vault-keyed fingerprint is computed. Objects are staged outside the published state; the whole package must verify (`finish`: the end, the tag, every object against its digest) **before** anything is published; then the objects are published, the directory synced and **one manifest commit** adds the person, folders, documents, evidence and the old history, with one `profileImported` history entry. The new manifest is checked by `validate_manifest_structure` first. A failure, a cancel, a lock or a crash before the commit leaves the vault as it was (tested at staging, publication and sync; a crash leaves orphans in `objects/`, which unlock moves aside). Free space is checked first where the platform can say.
- **AI answers** are judged as the vault judges an answer it is asked to keep (shape, language, term, size, the model the answer itself names; whether that model ran here is not something a file can say) and dropped if they do not pass; the caps per document apply (32 shown, 96 hidden).
- **Clinic evidence** follows format 14's rules: it is kept only if it parses, stands up without a link (`valid_carried`) and is about a delivery this vault does not already hold (otherwise the document comes and the evidence is dropped, and counted). Imported documents are never "verified" by the package: only a link of this vault to the same clinic, holding the signing key, does that.
- **The old history** is kept on the profile as `importedHistory`, on this vault's record ids, only for entries about a document that came: an entry that names no document, or one that is not in the package, is dropped (never kept pointing at nothing), and an entry's time is never later than the import.
- **The receipt code** (`XXXX-XXXX`) is an HMAC under a key only the package key gives, of the package id, the object count and a hash of every object's size and hash. The source recomputes it from the file and the key (`PackageReader::receipt_code`, from the digests alone). It shows that someone holding both ran the import and saw the same package; it is **not proof that the data is still there**.

## Settings kept outside the vault

The following device preferences are kept in the webview's own storage, not in the vault, so that
they apply before a vault is unlocked. These preferences name no vault, patient or document. Anyone
who can read the app's files on the device can read them. Erasing the vault does not remove them.
This table covers preferences only; recovery setup and older-backup guidance also keep local
state, described in the recovery-key sections above.

| Setting | Key | What it could tell |
| --- | --- | --- |
| Minutes until the automatic lock | `mycarlos.autoLockMinutes.v1` | Nothing about the patient |
| Size of the interface (zoom), on a computer | `mycarlos.zoom.v1` | A large size suggests that whoever uses the app sees poorly |
| Appearance (System, Light or Dark) | `mycarlos.appearance.v1` | The chosen appearance; no vault, patient or document |
| Camera and microphone chosen for a recording | `mycarlos.videoDevices.v1` | The webview's opaque device identifiers (validated and length-capped on read), no device name, person or recording; which hardware this device's user prefers |
| Speaker chosen for the microphone test | `mycarlos.testSpeaker.v1` | One opaque output identifier (validated and length-capped on read), no output name, person or recording; which speaker this device's user prefers |
| "Don't show this again" on the AI warning (#351) | `mycarlos.aiLabelShort.v1` | That this device's user chose the short "AI draft" tag for a tool and model (`tool:revision:model-sha256`); no vault, patient or document. A different model or tool revision, or Settings → AI helper, clears it. The tag itself is never removed |
| Automatic About notice before local AI use | `mycarlos.skipLocalAiNotice.v1` | `1` when the user chooses to skip the automatic local AI notice on this device. About the AI helper remains available to view the notice and restore it. The preference stores no vault, patient, document or send consent |

**Waiting keys for tray notices (#230, built with the tray; Portal contract in carlos-portal#88).** To let a
locked myCarlos in the tray ask a linked portal "is anything waiting?", each link gets a waiting
key while the vault is unlocked and tray notices are wanted (tray mode and notices both on: at link
time, at unlock, or when a switch turns on); a vault that never turns them on keeps none.
It is kept outside the vault so that it works while the vault is locked.
It is not a preference and is not in the webview's storage:

- `notice-keys.v1`, beside the settings: 16 slots of the same size, sealed with
  XChaCha20-Poly1305, so its size never shows how many links have a key. Each used slot holds the
  portal's normalized base URL, including any configured path, the link id, the vault id,
  the key id and the key's private half.
- The file's 32-byte wrap key is in the OS credential store of the patient's OS account (Windows
  Credential Manager adapter in #270; Linux Secret Service and macOS Keychain adapters
  come later). Tray checks require an implemented myCarlos adapter for the OS store; there is no
  plain-file fallback.

Anyone who runs as the patient's OS account can decrypt the stored portal addresses and count
the populated waiting-key slots, and use a waiting key to ask each of those portals whether
something is waiting (the owner's decision, 5 November 2026). The keys are wiped when a link is gone,
when notices or the tray are turned off,
on vault reset or set-aside, when a different vault is opened, and at the first "not found" from the
portal. Each wipe, except a different vault opening and a reset or set-aside, first has the key tell the portal it is finished (best effort, no retry) ([SECURITY_OPERATIONS](SECURITY_OPERATIONS.md),
"Tray notices"). The file and the OS item are not in myCarlos portable backups. OS/device backup
behavior is a separate platform property; restoring a myCarlos portable backup restores no
waiting key. The next unlock makes and registers a new key before tray checks resume.

## Known limits before release

- Rollback across an externally restored pair of otherwise valid manifest slots is not detected.
- Changing the passphrase or replacing the recovery key does not change the master key. Someone who
  has the earlier passphrase or key, and any earlier copy of a header (a device backup, a copied
  folder, a saved backup file), has the master key, which decrypts the vault as it is now and
  later, whenever they get a copy of it. Rotating the master key is not implemented; it is
  planned for after the first release, and until then this limit is accepted. The
  only remedy is a new vault, which the app does not guide: save a readable copy of every document
  (one at a time, in every profile; a damaged document cannot be saved), check that each copy
  opens, lock it and set it aside ("Forgot your passphrase?" on the unlock screen), create a new
  one and import the copies. The vault set aside stays
  on the device (#71), and the earlier passphrase still opens it: to keep it from someone who knows
  that passphrase and can reach the device, delete its folder in `set-aside/` by hand. Folders, profiles and the dates
  added are not kept, the saved copies are not encrypted while they wait, and the recovery key and
  earlier backups belong to the earlier vault: restoring one brings the earlier master key back.
  The earlier passphrase does not itself open a later copy of the vault; the master key taken from
  the earlier copy does.
- Restoring an older valid pair of header slots can restore an older passphrase wrapper, or an older
  recovery-key envelope, for the unchanged master key. Patient-pilot backup, recovery-key rotation, and device synchronization must define
  and enforce key-envelope rollback protection.
- There is no way to delete a document (#71): hidden documents and their names stay in the
  vault and its portable backups. Unreferenced objects in `quarantine/` stay on this device,
  but portable vault backups omit them; a separate backup of the device may retain them.
  Storage grows with retained data. Exported plaintext and copies outside the live vault are
  beyond the app's control.
- The history (#71) cannot prove the patient did not rewrite it: a copy of the whole vault put back
  (a backup, or the folder copied back) passes the chain check, since that copy's chain is whole
  in itself, and the device clock can be changed. Only an anchor outside the device (the portal,
  #55) would catch that. The number of segment-sized files shows the history's length to about a
  power of two. Locks are recorded only at the next unlock in the same run of the app.
- Nothing erases a vault (#71): every vault set aside stays on the device, encrypted, and opens
  with the passphrase or recovery key it had, until its folder is deleted by hand, or, on Android
  and iPhone, until myCarlos's data is cleared or it is uninstalled, which removes every vault.
  Storage grows with each one. The app cannot open one yet (reopening is a follow-up).
- Crash-injection, power-loss, low-disk, physical-device backup/restore, and filesystem-permission
  matrices remain release-gate tests. Abrupt subprocess termination at the application-controlled
  chunk, staging, rename, manifest, and deletion boundaries is automated, along with deterministic
  `NoSpace` failures around object and metadata commits. True power-cut and genuinely full
  filesystem behavior inside platform primitives still require target-device testing.
- Argon2id settings require performance measurements on the oldest supported device class; the
  repeatable harness and result record are in [`ARGON2_BENCHMARK.md`](ARGON2_BENCHMARK.md).
- The format has not received independent cryptographic or privacy review. [`MIGRATIONS.md`](MIGRATIONS.md)
  defines the future staged, verified, rollback-safe protocol and version/interruption matrix;
  activation code awaits an actual v2.
- The application has been extracted into this dedicated repository; protected release infrastructure
  and the remaining review gates are still required before release. See [docs/STATUS.md](docs/STATUS.md#where-this-repository-came-from-the-former-handoffmd).


### Manifest formats 5–7: portal link custody, clinic delivery and approval (#55)

The app writes format 7 (`VAULT_FORMAT` in `src-tauri/src/vault.rs`). At a
writable unlock, `upgrade_manifest` raises an older manifest straight to 7 in a
commit of its own, using the existing redundant/history transaction. Recovery
never upgrades on its own: `VaultStore::unlock` calls it only when the unlock is
not in recovery. The one other caller is the patient's confirmed hiding of
unavailable documents as damaged, in the missing-documents recovery
(`hide_unavailable_records`, #71), which upgrades first, in a commit of its own.
A build older than the manifest refuses it as `NewerFormat`
(`ManifestRefusal::Newer`), not as damage.

`validate_manifest_structure` refuses as corrupt a manifest whose format is too
old for what it holds:
- below 5: any portal link, or a record's `originalPdf`;
- below 6: a link's `approval`, or a record's `delivery`;
- below 7: a link's `approvalHistory`, or an approval with a `status` or `reason`.
The sections below describe each step; these rules are the checked part.

`portalLinks` is absent for an empty list, at most 16 entries otherwise. Each
entry keeps its UUID, canonical HTTPS portal base (including any deployment path),
a generic patient-edited device name, optional existing-person UUID, creation
time and two independent 32-byte private seeds (`x25519`, `ed25519`). These seeds
are inside the authenticated encrypted manifest, never the public snapshot.
Every clone of the private-seed structure zeroizes on drop.

An entry with no `clinic` is an incomplete attempt. It is durably committed
before the one-use code is sent; the code is never stored in the vault. An entry
becomes linked only when a valid response binds its derived device key ID to
a recipient, clinic ID/name and 1–16 canonical P-256 SPKI keys with hash-derived
IDs and active/revoked status, including at least one active key. Duplicate
link IDs, device IDs, key IDs or response members are refused.

`portalLinkStarted` and `portalLinked` are history events. Both have a
`portalLinkId`; success also records the clinic name and complete `clinicKeyIds`
in that same encrypted commit. New optional history fields appear before `prev`
and are omitted when absent, preserving the old canonical bytes.

The public snapshot carries native availability and redacted summaries (portal
base, generic device name, clinic name, key fingerprints, person and incomplete
state). It carries no private seeds, SPKI blobs or recipient IDs. Backup already
contains this encrypted manifest and hence retains link custody. Signed-original
object metadata, durable verification results, rechecks and the restore notice
are further format-5 work; their absence must not be reported as complete #55.

#### Format-5 original-PDF custody source checkpoint

Document objects and history segments are synced before publication through
`atomicwrites::move_atomic`: `MoveFileExW(MOVEFILE_WRITE_THROUGH)` on Windows,
and atomic publication followed by source/destination directory sync on Unix.
The encrypted manifest is published afterwards through the existing atomic-write
primitive. Restart tests cover a crash after either document object, history
publication, and each manifest slot. These tests establish process-crash recovery;
Windows power-loss behavior still needs the actual supported filesystem/device
validation before delivery is enabled.

`originalPdf`, when present on a record, describes a separate MCVO1 object: its
own UUID, object name, wrapped independent random key, plaintext size and SHA-256.
The source implementation retains this for every accepted PDF, including unsigned,
unknown-signer and oversized input, so custody does not depend on a hostile PDF's
signature classification. This costs approximately two encrypted PDF objects per
record. Camera JPEGs do not normally carry a PDF header and retain one object.

The copy streams from an authenticated read of the incoming encrypted object,
before helper parsing, into the existing XChaCha20-Poly1305 framing. No readable
temporary file is made; one output chunk is held until the final-chunk bit is
known. Both references enter the same durable record/history commit, backup,
restore and orphan-reference set. New original-object UUIDs cannot alias records
or history segments. The original's plaintext hash is checked on export/backup/
restore. Saving or sharing selects the original; viewing uses the intact display
object. Conservative identity suggestions prefer raw original PDF bytes and
continue using helper raw text, never readableText.

A missing original does not remove the intact display. Its presence is exposed
separately; backup/export refuse an unavailable or unauthentic original. This is
a private source checkpoint: focused original custody and process-restart tests pass on Linux; durable
verification state/rechecks and missing/corrupt-source downgrade history still
need implementation, and no full #55 or platform claim follows from these edits.

#### Format 6: clinic delivery custody and first-device approval

Format 6 prevents older writers from discarding delivery or approval evidence.
Writable unlock upgrades formats 1–5 before adding it. Header and object formats
are unchanged. Opening and backing up this encrypted evidence needs no network
access, so a build that cannot link (Android today) still can.

A received record's optional `delivery` contains its saved link UUID, complete
outer identity, authenticated delivery manifest and exact compact signature,
checked PDF document ID/revision, check time, filing history head, exact signed
receipt, and optional terminal receipt outcome (`picked_up` or `gone`). The
receipt is outside the chain because it authenticates the per-link HMAC of the
head after `deliveryFiled`. Both independent PDF objects and history segments
are synced/published before the manifest that owns them and the receipt. No
receipt is exposed to the HTTP path until this custody commit succeeds.
An uncertain manifest publication preserves possibly referenced objects and
makes the session read-only until restart reconciliation.

Same-link delivery IDs are stable. Identical ciphertext retries do not add a
record or regenerate the receipt; a different ciphertext under an existing ID
is refused. Pending receipts are retried before a new mailbox listing, using
exact saved compact bytes and a fresh outer request assertion. Only strict
200 `picked_up` or 404 `delivery_not_found` responses settle retry; a generic
404, refusal, timeout or lost reply does not. Settlement appends history and
retains the original receipt. `gone` never represents a cryptographic pickup.

A link's optional `approval` keeps one first-device request UUID, exact signed
intent and expiry, and any verified challenge/acceptance. Intent and history
are committed before POST. Two challenge kinds are accepted, `staff_first` and,
for clinic code v1 (#141), `code`, both with no predecessor
(`portal_approval::verify_challenge`); a later-device or lost-all-devices
fallback is not implemented. Exact clinic signatures bind the saved portal base, recipient, both
public keys, device ID, request, challenge and original compact hashes. Unsigned
portal status alone never establishes approval. Stored historical evidence
remains readable after revocation; current approval requires active pinned keys.
Full device code/fingerprint in the snapshot are public identifiers only.

Linux shared-vector, real-helper interoperability and subprocess-crash tests
are partial evidence. Supported Windows filesystem behavior, real portal HTTP,
actual linking/staff approval and full native UI flow remain enablement gates.

#### Format 7: recoverable approval requests and terminal status

Format 7 retains original request IDs across explicit restarts. Each link keeps
its current `approval` and bounded `approvalHistory` (at most 16 requests in all,
`portal_approval::MAX_APPROVAL_REQUESTS`).
No request/proof is dropped to make room: a full history stops new requests and
asks the patient to contact the clinic. Each attempt can also keep its typed
advisory `status` and controlled `reason`; old format-6 attempts with neither
field remain readable. Current approval still requires a verified acceptance,
never an unsigned status. Header/object formats and M3 wire bytes are unchanged.

Request sends and restart actions first reconcile all retained unaccepted IDs.
An accepted response is verified and saved before any restart decision. Ordinary
retry keeps the original intent/request ID even after local expiry. A separate,
explicit restart may create a new intent only after reconciliation, retaining
the complete old attempt. A later valid acceptance for a retained ID still
establishes this same device's approval; current key trust remains mandatory.
A failed/unknown reconciliation never starts a replacement automatically.

Typed refused/expired/cancelled states and their controlled reasons are committed
with history before a visible error is returned. Both POST replies and GET
updates take this path. Unknown reasons, malformed replies and invalid proofs
are refused. Check for new documents cannot silently turn a terminal refusal
into a successful pending check. The UI distinguishes exact retry from explicit
restart and preserves terminal guidance after reopening the vault. Upgrade
coverage includes formats 1–6. Production-boundary tests exercise the real
vault/proof parser with scripted synthetic HTTP replies; those tests do not
claim live network or Windows end-to-end completion.

Approval reconciliation commits each independently verified response before the
next HTTP exchange. Once current acceptance is durable, unavailable archive
endpoints do not block that link. An archived network/parser failure leaves the
old request intact and is surfaced without discarding earlier committed proof
or terminal state. Explicit restarts still refuse unresolved reconciliation.

Mailbox checks retry each link's existing durable receipts before approval
refresh. Per-clinic portal/approval failures are returned as typed, content-free
issues while independent links continue. Global lock, cancellation, corruption,
recovery or storage failures still stop the operation. Saved documents with an
unconfirmed receipt remain pending and preserve the exact compact bytes for the
next check; pending count and clinic guidance are shown together with progress.

#### Format 8: reading aids kept with their original

Format 8 adds one optional field to a
record, `readingAid`: the clinician-approved reading aid paired with that
record's clinic delivery (carlos-portal delivery contract, "Reading aids"). It
holds the aid's outer record (`kind` "reading-aid/1"), the signed compact
manifest, the aid's JSON exactly as hashed, when it was checked, the anchored
history head, the receipt signed at filing and the receipt outcome once the
portal answers. An older build refuses a format 8 vault, so none can drop the
field and with it an unsent receipt. A record can hold a reading aid only in
format 8 or later, only with a clinic delivery, and only when the aid's pair
claims name that delivery and the PDF hash of its original.

A reading aid is filed only while its original is filed, in one commit with a
`readingAidFiled` history event. An aid whose original is not filed yet is kept
in the manifest's `waitingAids` list (format 8, at most 32) by its delivery ID
and ciphertext hash, with no receipt: the same copy is never downloaded again, a
different copy under that ID is replayed, and the kept copy is checked again
after each original is filed. It holds the verified manifest and JSON, not the
sealed copy, and is deleted silently once it is past its expiry and the
device's 24 hour skew. A kept aid shares the one delivery-ID space with filed
deliveries.

A record holds one aid. A second aid for the same original replaces the held one
only when it is greater by (`approval.reviewed_at`, `approval.id`): the later
review, and within the same second the larger approval ID compared byte by byte,
so two devices always keep the same aid. The summary version is an opaque hash
and cannot be ordered. The replacement is one commit whose `readingAidFiled`
entry has `how` "replaced". A lesser or equal aid (the same approval under
another delivery ID is equal) is not filed: it is answered with its own signed receipt, sent once and
not kept, so the portal stops offering it.
Its receipt is retried like an original's, only while the original's saved file
reads back. The check names `accept=reading-aid/1` in every listing, and files
aids after the originals of the same check. Header, object and original-PDF
formats are unchanged, and the aid adds no object file.

##### Format numbers are taken at merge

Format numbers are assigned when a branch merges, not when it is written. Each
branch takes main's next number when it merges, with no gap, and renumbers in
the same change:

1. set `VAULT_FORMAT` and its section heading to the new number;
2. set each gate it wrote for its own field to that number (`format_version < 8`
   for `readingAid` and `waitingAids`), so a field's gate always equals the
   format that introduced it and an older build that accepts a newer number can
   never drop a field it does not know;
3. update any hand-written format lists in the test matrices; the upgrade
   checks iterate `VAULT_FORMAT` symbolically, so nothing else changes;
4. keep the unsupported-newer check (`VAULT_FORMAT + 1` is refused) passing.

Other open branches that also need a format (remembered refused deliveries,
#161, the AI summary branches, and remote notices below) take the numbers after
this one, in the order they merge. A vault written at the new number is refused by an older build,
which is intended.

#### Format 9: remote notice consent and push destinations

Format 9 adds one optional manifest field, `remoteNotices` (#192): whether the
patient turned on notices while myCarlos is closed, the push destinations this
vault holds, and the revocations still to send. It is kept in the manifest, so it
is encrypted like everything else there. The plain notice file beside the settings
does not contain clinic addresses or a linked-clinic count. The planned tray-notice
exception (#230) keeps each stored waiting key's portal address in the sealed waiting-key
file, whose wrap key is in the OS credential store ("Settings kept outside the vault").
Fixed padding hides its populated-slot count from ciphertext size; someone who can use
the OS account to decrypt it can see those stored addresses and count their entries.
That count is of stored waiting keys, not necessarily every clinic linked inside the vault.

- `optedIn`: the patient's own choice. It is set only by that choice, never at
  startup or by a timer. The OS notification permission is observed in each run
  and never saved, so a saved observation cannot grant permission after a
  restart.
- `active`: at most one destination per completed link (16 in all). Each holds
  the link's id and its current device key id (`owner`), a destination id the
  device made itself, the push service (`android_fcm`, `ios_apns`, `macos_apns`
  or `windows_wns`) and, once the portal has enrolled it, the portal's
  `subscriptionId`. A destination is saved before the portal is asked to enrol
  it, and an active destination must name a completed link of this vault by its
  current device key.
- `revocations`: destinations that were active when the patient turned the
  notices off or the OS permission was denied. Each is sent to the portal
  (`POST /api/mycarlos/availability/revocations`) until the portal gives a final
  answer, after each opening of the vault as well. Active destinations and
  revocations share 64 places, so turning the notices off never needs more
  room.

No provider token, notice token, subscription epoch or sequence is kept: a push
carries only an opaque token, which myCarlos never decodes. A push received while
the vault is open runs the normal document check; one received while it is locked
leaves a single check owed, in memory only, for the next opening.

An older build refuses a format 9 vault, so none can drop the field and with it
an unsent revocation. A manifest below format 9 with this field is refused. An
absent field reads as nothing saved, which is how every vault starts. Erasing or
resetting the vault removes the field with it: its destinations stay enrolled at
the portal until the device is removed there (the device keys that would sign a
revocation are gone too).

#### Format 10: the AI helper's answers (#72 part D)

Format 10 adds one optional list to each record, `aiResults`: what the AI helper wrote
about the document, a plain-words summary or the explanation of a term. Each
answer is an encrypted object of its own beside the document's, in the same
envelope, under a random key wrapped with the vault's object-wrap key and the
answer's id, so backup, restore, orphan cleanup and the hidden state carry it
with the document (a record's `objects()` lists it). The manifest names, for
each answer: its id, the tool (`summary` or `explain`), the language, the term
explained (explain only), the model's name and the SHA-256 of its file, when it
was written, and its object's name, size and wrapped key. The bytes are the
renderer's own JSON (sentences with their quotes, or an explanation), at most
64 KiB; the vault stores and returns them as they are and never logs them.

Nothing is deleted (#71; the owner's D3, 5 Nov). One answer is shown per question
(tool, language, term), the one kept last. A new summary in the same language
hides the older one: the older answer gets `superseded: true` and stays in the
vault with its object, in every backup, for as long as the document does. A
hidden answer is never listed or read again, and nothing removes it. A record
keeps at most 32 answers, hidden ones included; past that, a new answer is
refused and none is dropped. An answer cannot be
saved for a hidden document or in recovery mode. Each save is recorded in the
history as `aiResultSaved` with the document's name and the tool as `how`,
never the text. A manifest below format 10 that holds answers is corrupt, as is
an answer with a nil or repeated id, an object name another object has, a
malformed key, language, term, model name or hash, a size of zero or over
64 KiB, or two shown answers to one question (hidden ones may share it).

A format 1–9 vault opens with no answers and is upgraded to format 10 at its
next writable unlock, in a commit of its own, as for every earlier format. An
older myCarlos then refuses the vault as newer: there is no downgrade. Header
and object formats are unchanged.

#### Format 11: hidden AI answers have a cap of their own (D13)

Format 11 changes only how a record's `aiResults` are counted. A record shows
at most **32** answers, one per question, and keeps at most **96** hidden
(`superseded`) ones besides. Asking a question again hides the answer before,
so it counts against the hidden cap; a new question counts against the shown
cap. Past either cap a new answer is refused (`ai_results_full`, "This document
already keeps the most AI answers it can."), and none is dropped: nothing is
deleted (#71, D3).

The hidden cap is kept to three per shown answer because every answer, shown or
hidden, is a manifest entry of about 0.5 KB (0.8 KB at most), and the manifest
is capped for the whole vault at 16 MiB: a vault can hold about 170 documents
with both caps full before its manifest is.

A format 11 manifest with more than 32 shown or 96 hidden answers on a record
is corrupt. A format 10 manifest keeps its own rule, at most 32 answers in all.
A format 1–10 vault is upgraded to format 11 at its next writable unlock, in a
commit of its own, with nothing else changed. An older myCarlos then refuses
the vault as newer rather than reading a record with more than 32 answers as
damaged. Header and object formats are unchanged.

#### Format 12: clinic documents that failed their checks (#143)

Format 12 adds one manifest list, `refusedDeliveries`. It follows formats 10 and 11
(the AI helper's answers and their caps, #212 and #250). When a clinic delivery
fails its checks (it does not decrypt or open, its signed PDF is not verified for
this link, what the PDF says differs from its envelope, or a delivery already
filed is listed again with another hash), the vault remembers what the portal's
listing said of it: `linkId`, `deliveryId`, `ciphertextSha256`, `refusedAtMs`
and the delivery's own `expiresAt` (seconds; however far off the portal sets it,
no later than 8 days after the refusal: a delivery's 7 days and the day's grace
after them). Nothing from inside the document is kept, and
the portal is not told: the refusal stays on this device (the owner, 29 Oct).

A check for new documents, and the check after unlocking, skip a listed delivery
whose link, id and hash match a remembered refusal that has not expired, without
downloading it. So the patient is told once, and the clinic's card says how many
of its documents could not be verified. The same id with another hash is a
different document and is checked again. Try again (`vault_forget_refused_deliveries`)
forgets a clinic's refusals, so the next check checks them again. A refusal is
dropped once its delivery has expired. A check that could not be made, such as a
missing or failed PDF helper, a cancelled check, bytes that do not match the
listing (which may be a damaged download), or a package version newer than this
build reads (which an update may open), is not remembered: that delivery is
tried again next time, as before.

The list is kept apart from `portalLinks`, so that the link a check is working
from stays as saved while refusals are added. It holds at most 100 refusals per
link. Those kept stay until they expire or Try again; a further refusal is not
remembered (dropping a kept one would only have it downloaded and refused again).
Forgetting expired refusals at the start of a check is only tidying: if it cannot
be written, the check goes on. Each remembered refusal and each Try again is recorded
in the history (`deliveryRefused`, `deliveryRefusalsCleared`) in the same commit. A
manifest below format 12 that holds refusals is corrupt, as is a refusal for no
saved link, a second refusal for one delivery, more than 100 for a link, or a
malformed id, hash or expiry.

Rule for any code that removes a clinic link: **it must forget that link's remembered
refusals in the same write; a refusal whose link is gone makes the vault read as
damaged.** The check that enforces it is the "for a saved link" test in
`validate_manifest_structure` (a refusal whose `linkId` is in no `portalLinks` entry
is `Corrupt`). The one code path that unlinks is `remove_portal_link` (format 16, below), which forgets them in the same commit.

A format 1–11 vault opens with no refusals and is upgraded at its next writable
unlock to the newest format this build writes (a build with only this change writes
12; a build that also has previous full names writes 13), in a commit of its own, as
for every earlier format. An older
myCarlos then refuses the vault as newer: there is no downgrade. Header/object
formats and the delivery wire format are unchanged.

## Format 13: previous full names

This build understands manifest formats 1–13. Format 12 (remembered refusals, #143, above) is a real format: a vault at 12 upgrades to 13 at its next writable unlock, in a commit of its own, like any older one. A format newer than 13 is refused as newer without being rewritten or interpreted; the model-file draft (#298) no longer takes a number here: the order is the profile handover 14 and hiding a whole person 15 (#360), link removal 16 (#160), then device approval contract v2 17 (#418), hiding a whole folder 18 (#574) and, after them, the cloud AI key draft (#389) at 19 or later, each taken at merge. Format numbers are taken at merge (above): this one is 13 because it merges after #143's 12. Header, object and backup container formats do not change.

A non-Shared encrypted profile may contain `previousFullNames`, a nonempty ordered array of at most 16 distinct trimmed names. Each uses the existing 120-Unicode-scalar name/control validation. Absence is the canonical empty state; null, wrong types, empty stored arrays, duplicates and noncanonical stored names are refused. The field is forbidden in older declared formats and on Shared. Writable legacy unlock uses the existing redundant standalone manifest upgrade; read-only recovery does not migrate. Older builds must refuse format 13 rather than read/drop this field.

The details request omits the list to preserve it; explicit `[]` clears it. Names are validated, trimmed and exact duplicates removed on writes; excessive or invalid input is rejected without eviction. Save updates details and list atomically, with the existing identifier-free details-changed event. There is no native automatic retention. Edit details visibly suggests the original full name after a distinct nonempty change; the patient can remove that suggestion for the draft. Cancel discards all changes.

Removing an entry removes only this current field as a known-name source. Other current profiles, authenticated former folder labels, delivery identifiers, documents, prior manifests and backups may still contain it; restoring a backup may restore the list. This is not secure erasure.

## Format 14 (provisional): profile handover (#360)

This build understands manifest formats 1–14. **The number is provisional** and is taken at merge, with no gap (see "Format numbers are taken at merge"): the cloud AI key draft (#389) once held 14 as well and now holds 19, after #418's 17 and #574's 18. A renumber changes `MANIFEST_FORMAT_PROFILE_HANDOVER` in `vault.rs`, this heading, the gates that name it (they use the constant) and the tests that name a format. A vault at 13 or lower upgrades at its next writable unlock, in a commit of its own, like any older one; an older myCarlos refuses format 14 as newer. Header, object and backup container formats do not change. The handover file itself, once it lands (#390), is a separate format of its own.

Format 14 adds, all of it forbidden below 14 so that an older build that accepted a newer number could never drop what it does not know:

- **Not `hidden` on a profile.** It is **not part of format 14**: it has the format of its own below (15), because a build that reads a hidden person without honouring the flag would list them in its library, search and AI helper. A manifest at 14 with a hidden profile is refused.
- **`importedFrom`** on a profile: `{packageId, atMs}`, the handover file the person was made from, so the same file is recognised again. Two profiles of one vault never name the same file. Never on Shared with me.
- **`importedHistory`** on a profile: the excerpt of the person's history in the vault they came from, read-only and **not a verified chain** (the importing vault has its own chain and does not splice these in). Present only with `importedFrom`; nonempty, at most 2,000 entries; each entry is a record-level event only (imported, renamed, moved, hidden, restored, a delivery or reading aid filed, an AI answer kept), with its time, the document id and name at that moment, `how`, and the source chain's `hash` and `prev` kept for comparison with the handover file's own list. Nothing about the source (app version, places, sessions, link ids) is kept. An entry's document id, when it has one, is the id of that document in this vault (the handover file has ids of its own, and the import maps them); an entry about a document that is not in the person's records has none.
- **`carried` on a record**: the clinic evidence of a delivery whose link did not come along (a link holds a device's private keys and stays on its device), in place of `delivery` and `readingAid`, never beside them, and only on a record with an original PDF. It holds public and signed material only: the clinic as the source had pinned it (id, name, keys and their status then, the clinic's ids for the source device), the source device's two public keys, the delivery's outer record, the clinic-signed manifest in its signed compact form with the receipt the source device signed, and the same for a reading aid. Never a private key, the sealed ciphertext, the portal address, a device name or an approval attempt. `valid_carried` checks it on every manifest read without a link: the clinic's snapshot is well formed, the device id is the one the two public keys give, the signed manifest verifies under a key in the snapshot (a key revoked since is no reason to refuse what it signed before) and says what the record's original PDF says, and each receipt verifies under the device's signing key and names this delivery and this PDF. It cannot check the receipt's anchor to the source's history head (this vault has another chain): a carried receipt proves that the source device acknowledged the delivery, nothing about this vault, and **no receipt is ever queued for a carried record**. What it means to the patient is only what the file says: "the file says this was checked on the device it came from, on {date}; this vault has not checked it"; it becomes "verified with the clinic's key" only when a link of this vault to the same clinic holds the signing key as an active key (`verified_clinic`), and "matched to you" stays the existing signed-PDF rule.
- **`imported` on an AI answer** (a stored answer's provenance: it came in a handover file, not from this computer's model; the screens say "from an imported file"). Forbidden below the handover format; skipped when false; set by nothing but an import. It is also in the answer's info for the screens.
- **Four history events**: `profileExported`, `profileHidden`, `profileRestored`, `profileImported`, each with the profile id and the name the history keeps for profiles, no document names and no place. Their titles are in all seven languages. A vault upgraded to 14 holds none until its patient uses the feature.

A format 1–13 vault opens with none of these and upgrades with its state unchanged. Tests: the upgrade ladder is checked from every older format with the state unchanged and the history starting there; each new field is refused when declared below 14; a carried record is refused for each field changed in turn (the manifest hash, the key id, a signature, the receipt, the clinic id, a revoked key kept in the snapshot, a record that also holds `delivery`), and accepted with its clinic's keys revoked; `verified_clinic` reaches a carried record only through a linked clinic that has the signing key.

**Format numbers for the rest of the handover.** PR 7 (hide and restore) took the format of its own, 15, below.

**What a carried record shows.** The snapshot shows a carried reading aid and clinic service date, and `verifiedClinicName`, **only once a link of this vault to the same clinic holds the signing key as an active key**. Until then they are in the manifest and nowhere in the interface: whoever wrote a handover file could have made a consistent aid or date, and "reviewed by a clinician" must not rest on the file alone (design section 7). The middle level is **only what the file says**, never fact: the snapshot carries `fileSaysCheckedAtMs` (the carried receipt's time) for a carried record while no link of this vault holds the clinic's active signing key, and the screens word it as the file's claim ("The file this came in says it was checked on the device it came from, on {date}. This vault has not checked it."), unverified, with no check mark, since whoever holds a file's key can write evidence that stands up by itself. **The re-link upgrade needs no step**: the snapshot is computed on every read, so once a link of this vault to the same clinic id holds the signing key's id as an `active` key, the record is `verifiedClinicName` (and its aid and date show, and the field is absent); disconnecting the link returns it to the file's claim. Nothing about the file itself (its package id, its person) ever authorises that step. The same trust as any link applies: a link that publishes a real clinic's public key under that clinic's id can verify handed-over documents under the `clinic_name` that link chose. The check time a file claims is held to the delivery's own life (not before it was made, not more than a day after it expired) and never shown later than now. The library says, once, when a link makes handed-over documents verified ("N documents that came in a handover file are now verified with {clinic}"). The state "signed for another account" for a document addressed to the sending device's link (design section 7, level 3) has no screen in this build.

## Format 15 (provisional): hiding a whole person (#360 PR 7)

This build understands manifest formats 1–15. **The number is provisional** and is taken at merge, with no gap (see "Format numbers are taken at merge"). A renumber changes `MANIFEST_FORMAT_HIDDEN_PROFILES` in `vault.rs` (`HIDDEN_PROFILES_FORMAT` uses it), this heading and the tests that name 14 and 15. A vault at 14 or lower upgrades at its next writable unlock in a commit of its own, like any older one, with its state unchanged; an older myCarlos refuses 15 as newer, so none can read a vault that has a hidden person and list that person.

Format 15 adds one thing: **`hidden` on a profile** (the same `{atMs, reason}` a document has; the reason is `patient`, never `damaged`). It is forbidden below 15, never on Shared with me, and a manifest in which every person (Shared with me is a holding folder, not a person) is hidden is refused: the last visible person cannot be hidden.

What the flag does, and does not do:

- **One flag, one commit, one history entry** (`profileHidden`, `profileRestored`, each with the profile id and the name the history keeps for profiles, no document names). Nothing is deleted or re-encrypted, no document's own `hidden` changes (so restoring returns exactly what was visible), and no link, passphrase or key changes.
- **Out of reach while hidden.** The snapshot lists a hidden person only in `hiddenProfiles` (name, when, document count); their records, folders and the person are in no other list. Every lookup by id refuses their documents and folders (read, copy, rename, folders, move as source or target, hide, AI answers, identifiers, profile and folder edits, import): `not found`. The AI helper holds nothing for them (its kept text is forgotten when they are hidden).
- **Still allowed:** export (a parent may hide first and still hand the file over; a hidden document travels as hidden, the person's flag does not travel and an imported person arrives visible), backup and restore (the flag travels in the manifest; an older backup restores the earlier state), and duplicate detection on import.
- **A delivery for a hidden person** is filed in **Shared with me**, visible at once, with the person it was for on its history entry (`how` "personHidden"). The check says, per clinic and without naming anyone, that documents arrived for a hidden person. Its receipt is sent as for any delivery. A restore offers, by title, the documents that arrived meanwhile and are still in Shared with me (found from the history); moving them uses the ordinary move.
- **Security's history** leaves out the entries about a hidden person (their profile's, their documents' and their folders') and says how many ("N entries about a hidden person"); they stay in the chain and are shown again on restore. Chain checking is unchanged: the filter is applied to what was verified.
- **A hidden person's lost file** (a document of theirs whose encrypted file is missing) is in no list, yet the vault is read-only until it is dealt with, so the snapshot carries an anonymous count (`hiddenPeopleDamaged`) and the confirmation to hide the damaged documents covers it ("and N of a hidden person"); the request carries the count and the vault refuses if it differs. Restoring or hiding a person is refused while the vault is read-only, since a commit needs every file the manifest names; the confirmation is the way out, and the person can be restored right after.
- **Hiding is tidiness, not secrecy:** anyone with the passphrase can restore. The screens say so.

Tests: the round trip (lists, folders, counts; a document hidden on its own stays hidden after the restore); one commit and one entry each way; the last visible person and Shared with me; every lookup refused and allowed again after the restore; export of a hidden person; a backup and an older backup; the format gate (refused at 14, accepted at 15, damaged reason, nobody visible); a delivery for a hidden person and its restore offer; a process killed at each write boundary of hide and restore leaves the person fully visible or fully hidden.
## Format 16 (provisional): removing a clinic link (#160)

This build understands manifest formats 1–16. A vault at 15 or lower upgrades to 16 at its next writable unlock, in a commit of its own, like any older one. A format newer than 16 is refused as newer. Format numbers are taken at merge (above): 16 follows the profile handover's 14 and hiding a person's 15, and is provisional until #160 merges. Header, object and backup container formats do not change.

No manifest field changes. The format exists because of one new history event, `portalLinkRemoved`, which an older build cannot read: it would refuse the history as corrupt, so it must refuse the vault as newer instead. The event records `portalLinkId`, the profile id and the clinic name, never keys, device ids or documents.

Removing a link (`vault_portal_remove_link`) is one commit that deletes the `portalLinks` entry, its remembered refusals (`refusedDeliveries`), its waiting reading aids, its remote notices (active and revoked), and appends the event; the in-memory "found gone" marker is dropped after the commit, and so is the link's notice key (a crash between the commit and the wipe is covered by a sweep of this vault's notice keys whose link is gone, at the next open). A link with a push destination enrolled or a revocation still queued is refused with `Invalid` until the patient turns notices off. A link that is not there makes no commit and no history entry. Earlier backups of the vault still hold the removed link's keys. A link with any filed document (a record whose `delivery.linkId` or `readingAid.linkId` names it) is refused with `Invalid`: custody evidence must not be dropped silently. Removing a link that is already gone succeeds without a commit. The call holds the vault-wide portal guard (`Portal(Busy)` while another portal operation runs) and the session ticket (`Portal(Cancelled)` after a lock). Removal is local only: the clinic may still list this device until it is removed there. The rule in format 12 (a link's refusals go with it) is now enforced by this one code path.

## Format 17 (provisional): device approval contract v2 (#418)

This build understands manifest formats 1–17. Format 16 (removing a clinic link, above) is a real format: a vault at 16 or lower upgrades to 17 at its next writable unlock, in a commit of its own, like any older one. A format newer than 17 is refused as newer without being rewritten or interpreted. Format numbers are taken at merge (above): this one held 14 while mycarlos#144 was drafted, and became 17 when main (30 November 2026) had taken 14 to 16 (the profile handover, hiding a person, link removal); it renumbers again, with no gap, if another bump merges first. Header, object and backup container formats do not change.

Nothing is added to the manifest's shape. A saved device approval request (`portalLinks[].approval` and `approvalHistory`) holds the device's signed intent, and under contract v2 that intent carries `"v": 2` and may last up to 86 400 seconds (a day) instead of 600, so that clinic staff can approve a device later in the day. Its challenge and acceptance carry `"v": 2` too, and a `staff_first` challenge may last a day (`expires_at` is exactly `min(issued_at + 86 400, intent.exp)`); a `code` challenge stays at 600. Fields, signatures and hash links are v1's. A build that only knows contract v1 reads a v2 intent as invalid and so refuses the vault, so a manifest declaring a format below 17 that holds a v2 request is damaged (`Corrupt`), and a build that knows 17 writes one only after the upgrade. Older builds refuse format 17 rather than read what they would call damaged.

A device signs v2 only when the clinic's portal lists it (`GET /api/mycarlos/device-approval-versions` answers `{"versions":[1,2]}`); an older portal, or any answer that is not clear, means v1 and today's ten minutes. A request with no challenge yet is judged open for `min(exp, iat + 600)` whatever its intent allows, as the portal judges it.

## Format 18 (provisional): hiding a whole folder (#574)

This build understands manifest formats 1–18. **The number is provisional** and is taken at merge, with no gap (see "Format numbers are taken at merge"): 17 is #418's (merged, 30 November 2026), so this is the next free number after it; if another bump merges first, this takes the next one then (#389, the cloud key, must take 19 or later at its own merge). A renumber changes `MANIFEST_FORMAT_HIDDEN_FOLDERS` in `vault.rs` (`HIDDEN_FOLDERS_FORMAT` and `VAULT_FORMAT` use it), this heading and the tests that name it (they use the constant). A vault at 17 or lower upgrades at its next writable unlock in a commit of its own, like any older one, with its state unchanged; an older myCarlos refuses the new format as newer, so none can read a vault that has a hidden folder and list it. Header, object and backup container formats do not change.

Format 18 adds one thing: **`hidden` on a folder** (the same `{atMs, reason}` a document and a person have; the reason is `patient`, never `damaged`, since a folder has no file to lose). It is forbidden below 18 and never on a folder of Shared with me (which holds no folders); a manifest that breaks either is refused. The flag is on **one folder**: no rule says anything about the flags of its neighbours, ancestors or descendants. What is hidden is computed by walking up from a folder: **a folder is in reach only if neither it nor any folder above it is hidden, and its person is in reach** (`Manifest::folder_in_reach`, bounded to 33 steps and fail closed: a cycle, a missing ancestor or a chain over the depth limit is out of reach).

What the flag does, and does not do:

- **One flag, one commit, one history entry** (`folderHidden`, `folderRestored`, each with the folder id, its person, the name the history keeps for folders, the time and why, `how` "patient": the audit says which folder, when and why; no document names). Nothing is deleted or re-encrypted, no document's own `hidden` changes and no other folder's flag changes, so restoring returns exactly what was visible.
- **Out of reach while hidden.** The folder, every folder below it and every document filed in any of them are in no list (the snapshot's `folders` and `records`) and out of every lookup by id: `NotFound`, as for a hidden person (read, copy, rename, hide, AI answers, identifiers, move as source or target, a folder made or moved under it, an import or a recording filed into it). A document filed in **two folders, one of them hidden, stays visible through the other one** (the owner's decision): it is out of reach only when ALL its folders are, or its person is hidden; a document filed in no folder depends on its person alone. The snapshot shows such a document with the folders in reach only, never the id of the hidden one; re-filing it from the screen (which only knows the places in reach) keeps its place in the hidden folder, so restoring brings back exactly what was there; taking it out of every folder it is shown in puts it in none (its hidden place goes too, or it would vanish from the library); and when the chosen places plus the kept hidden ones would exceed 1,000 the filing is refused (`Invalid`), never cut. A move to another person leaves the places of the first one; its history entry names only the places in reach. Only Security's Hidden folders list knows a hidden folder (`hiddenFolders`: the TOPMOST hidden folder of a visible person, its name, when, the documents in its whole subtree and the folders below it).
- **Nested cases.** A folder hidden on its own stays hidden when its parent comes back (only the parent's flag is cleared). Hiding a folder hides its whole subtree, so a subfolder of a hidden folder is ALREADY hidden: the screen offers no hide for it, and the core answers `NotFound` for a folder that is out of reach (hidden, beneath a hidden folder, or of a hidden person; the owner's decision). Restoring is possible only for the topmost hidden folder of a visible person. A document hidden on its own stays hidden after the folder is restored.
- **History.** Security's history leaves out the entries about a hidden folder or its documents AND the entries that merely name it (a move's `from` / `to`, which hold the folders a document was in at the time, with their names), counted in one figure with the hidden people's ("entries about hidden people or folders", the owner's decision, as long as the audit entries above stay clear: only the display filter counts what it leaves out); they stay in the chain and are shown again on restore. The display filter runs whenever a person, a document or a folder is hidden, not only when a person is.
- **Backup and restore** carry the manifest, so the flag travels; an older backup restores the earlier state. A backup that leaves videos out never counts, or leaves out, a video of a hidden folder (as for a hidden person: its file stays in the backup).
- **An export KEEPS a hidden folder's documents, carried hidden** (the owner's decision), the way a hidden document carries `hiddenAtMs`: every folder and document of the person is in the package; the folder the patient hid carries `hiddenAtMs` (the folders below it carry nothing and are hidden by it on arrival), and the export report counts the folders carried hidden (`hiddenFolders`). **The package format number stays 1:** the field is optional (a package with no hidden folder is byte for byte what it was), and an older build refuses a package that has it (the folder struct denies unknown fields) rather than reading the folder as visible. An import restores the folder hidden (the time capped at now, only the patient's reason); the imported PERSON still arrives visible, and a package never makes a hidden person.
- **A delivery never files into a folder.** Clinic deliveries are filed at a person's top level or in Shared with me (`folder_ids` is always empty there), so a hidden folder cannot be filled by a clinic; a source scan pins it.
- **A hidden folder's lost file.** A document inside a hidden folder whose encrypted file is missing makes the vault read-only until dealt with, so the snapshot carries an anonymous count (`hiddenFoldersDamaged`, a figure of its own, apart from the hidden people's) and the confirmation to hide the damaged documents carries it too (`hiddenFolderDocuments`; the vault refuses if the count differs). Hiding or restoring a folder is refused while the vault is read-only.
- **Hiding is tidiness, not secrecy:** anyone with the passphrase can restore. The screens say so.

Tests: the round trip (lists, counts, subfolders; a document hidden on its own stays hidden); one commit and one entry each way; the nested cases; the two-folder document; every lookup and move refused and allowed again after the restore; Security's history (including an entry that only names the folder, and a vault with a hidden folder and no hidden person); a backup and an older backup; the format gate (refused at 17, accepted at 18, damaged reason, Shared with me); an export that carries a hidden folder hidden and an import that restores it hidden; a hidden folder's lost file; and the delivery source scan.

Open a folder to hide it. Security lists each topmost hidden folder with its owner, visible parent path, date and document count, and offers Restore. Before saving a handover, the preview says how many folders it carries as hidden.

## Video recordings in progress (#359, no format change)

A recording is stored in the existing `MCVO1` object format, one 1 MiB frame at a time, so **header, object, manifest and backup formats do not change** and no format number is taken. It becomes a record only when it ends, in the same commit an import makes (history entry `imported`, how `camera`). Until then it lives in `recordings/`, beside `staging/` and not in it, because every unlock removes `staging/`.

- **Journal** (`<id>.journal`): `MCRJ1` + a 24-byte random nonce + an XChaCha20-Poly1305 ciphertext, under `HKDF-SHA-256(master key, salt = vault id, "mycarlos/recording-journal/v1")`, with the vault id and recording id in the associated data. It holds the profile, folders, display name, start time, the object's name, the object key wrapped like a record's, a state (`recording`, `paused`, `parked`, `committing`), the pause tail's name and the names of objects recovery copied from. It is written before the object's first byte, and replaced atomically at each state change. A journal that does not authenticate is counted as unreadable and never guessed at or deleted.
- **Object**: every frame but the last is exactly 1 MiB, each sealed and synced as it fills, so a crash loses at most the frame in memory. The final frame is sealed when the recording ends, or when a lock, a reset or a poisoned session **parks** it (the recording's copy of the keys goes with it). A write or sync that fails ends the writer for good: a half-written frame is cut off, the frame's index is never reused (the same nonce is never sealed twice), and the recording takes no more and ends through recovery with the frames that were written.
- **Pause tail** (`<id>.tail`): at a pause the partial frame is sealed to this file (same key and a fresh nonce, associated data naming the recording), so a crash while paused loses nothing. A resume removes it.
- **Recovery** (one path for a lock, a crash and a recording that ended badly): read the old object, authenticating every frame (a whole frame that fails, with more after it, is damage, an error; a torn last frame, or a file that ends in zeros the file system never filled, or a last frame of the right length that does not authenticate, is a crash and is dropped), append the pause tail if the object has no final frame, cut at the end of the last complete fragment, and **copy** into a new object under a **new key**. A frame is never rewritten: that would reuse a nonce under the same key. The new object gets its index, is verified, and is committed like an import. The journal names the copy before it is created, so a copy a crash interrupts is found and removed at the next recovery; if the commit fails, the copy is deleted and the journal is put back as it was, so the next attempt starts clean. If no fragment is complete, everything is deleted and nothing is added.
- **Crash between publishing and committing**: the journal says `committing` before the object enters `objects/`. An unlock's orphan sweep may then move the unreferenced object to `quarantine/`; recovery looks in `recordings/`, `objects/` and `quarantine/`. Once a recording's copy is committed, recovery removes the recording's own superseded objects, by name, from those three places: this is the one thing the app removes from `quarantine/` (the copy that was committed is the video, so nothing is lost). A crash after the manifest commit leaves a journal for a record that exists: recovery removes only the leftovers.
- **Backup, reset and restore**: a backup copies the header, the manifest and the *referenced* objects, so a recording in progress is **not in it**. Setting a vault aside moves `recordings/` with it; a restore replaces the vault directory, and with it `recordings/`.
- **What stays on disk**: nothing readable. The journal, tail and object are ciphertext; the object's name is opaque and its length shows roughly how long the recording is, like any record's.
- **Index and playback head**: the trailing index (an `mcvx` box and a 12-byte footer) holds one entry per fragment that carries the primary track; a fragment without it (rare) is folded into the entry before it, so entries stay contiguous. A fragment that names an explicit base data offset is refused (the normaliser moves every fragment, so an absolute offset would point at the wrong bytes). The synthetic `sidx` holds at most 65,535 references: a recording longer than that (about 18 hours at one fragment a second) groups consecutive fragments under one reference, so seeking there lands on a group's start rather than the recording being refused.
- **Media type and label**: a recording is stored with the same `application/octet-stream` type and "Manual import — unverified" label as every other record (the manifest check requires them); what it is, is told by its contents, as for a photo.

## Video records (#359, no new format)

A recorded video is an ordinary record: **no manifest, header, object or backup format changes, and no
format number is taken.** What makes it a video is its contents.

- **Object.** An `MCVO1` object like any other (1 MiB frames, every non-final frame full size). Its
  plaintext is the fragmented MP4 the webview recorded after the normaliser (one `ftyp` and one `moov`,
  fragments renumbered from 1, pauses closed up in every track), then a trailing index: an `mcvx` box
  (one entry per fragment that carries the primary track: its offset, size, start and duration) and a
  12-byte `mcve` footer that says how long it is, so it is found from the end. A player skips both as
  unknown boxes.
- **Record.** `mediaType` is `application/octet-stream` and `sourceLabel` the usual manual-import label,
  as for every record (the manifest check requires them; a photo is the same). The name is generated once
  (`Video, 20 Nov 2026, 3.05 PM.mp4`); the size, folders and history are the usual ones. The history
  entry is `imported` with the way `camera`, as a photo's.
- **A video is one myCarlos recorded.** The history says it was added with the camera (the `imported` event
  with the way `camera`) **and** its file starts as an MP4 does (`ftyp` at byte 4); a name ending in `.mp4`
  decides nothing. The bytes alone never decide: an iPhone's HEIC and AVIF photos, an M4A voice memo, a
  camera raw file and a PDF can carry `ftyp` where an MP4 does, and imports are stored without a type.
  Nothing else is called a video until importing videos is built. A record whose history piece is damaged is
  not offered as a video; its file is kept as any document is. A video restored without its history (a
  vault rebuilt from a backup that lacks the history pieces) likewise loses **Play video** but is kept, and
  can still be saved out as any document can. A video restored from a backup that left its file out is not a
  video to play either: its details show no error.
- **Played from a synthetic head.** The player is served `ftyp`, `moov`, a `sidx` built in memory from the
  index, then the stored fragments: the stored bytes are unchanged, and the head is never stored. A
  recording longer than a `sidx` can index (65,535 fragments) groups fragments under one reference.
- **In a backup.** A video is a document in a backup and an export like any other, streamed without being
  held whole. A backup of a vault with hours of video is very large, so the backup screen shows its size
  beforehand and offers to leave the videos out: that is **backup container format 2**, below. It is not a
  vault format and takes no manifest format number.
- **An older myCarlos** opens a vault that holds videos and shows them as documents it cannot read as
  PDFs or photos; they stay exportable. It does not know `recordings/` ("Video recordings in progress"); a vault with an
  unfinished recording in it was not opened with an older build here, and the first newer unlock finishes
  or asks about it.

## Backup container format 2: videos left out (#359)

A backup is `MYCARLOS-BACKUP\n` (format 1) as described under "Portable encrypted backup". When the patient
chooses to leave the videos out, the backup is **format 2**; an ordinary backup stays format 1.

```text
"MYCARLOS-BACKUP2\n"                    17 bytes (the first 16 differ from format 1's magic)
entry*   kind 1 header | kind 2 manifest | kind 4 note | kind 3 object ...
         the note ("left-out.json", right after the manifest): JSON {"omitted": [record id, ...]}
trailer  as format 1, with format 2 and "omitted": [record id, ...] (ids, never names)
         HMAC-SHA-256 tag over the 17-byte magic and the trailer
```

- **What it holds.** The same entries as a format-1 backup except the objects of the omitted records (the
  videos myCarlos recorded: the history says they were added with the camera and the file starts as an MP4
  does, never the bytes alone, so an iPhone HEIC photo, an M4A voice memo or a camera raw file is never
  omitted; a video the patient hid, and a video of a hidden person or a hidden folder, stay in the backup,
  since restoring what the patient hid needs its file and marking it as missing would erase that choice;
  their history, names and sizes are in the manifest
  as usual). The videos are found once for each save and the same list is used for the size, the check and
  the write.
  The trailer still lists every entry's length and SHA-256 (the note included) and is authenticated as
  before, so a damaged or altered backup is found: one flipped bit anywhere, a cut, or an addition is refused.
- **Its manifest** is the vault's, encrypted as any manifest is, with each omitted record marked
  **hidden as damaged** (the existing mark for a document whose file is missing, which a restore accepts
  without the file and which keeps the record restorable if the file comes back). The vault being backed up
  is not changed.
- **Told before it is restored.** The note comes right after the manifest, so the restore screen can say
  "This backup was made without videos" from the first part of the file, before the patient agrees. The note
  must list only records of the manifest that the manifest already marks as lacking their file, or the backup
  is refused.
- **On restore** the other documents are byte-identical; each omitted record is a record with its name, date
  and folders and no file, listed with the hidden documents as a missing file, and the restored vault's
  history says, once for each, that it was hidden as left out of the backup (`how` "leftOutOfBackup"). The
  restored vault can be backed up again; the omitted videos stay marked. The vault the restore replaces is
  set aside, never erased, so a video that was in it is in the set-aside copy.
- **An older build** refuses a format-2 backup as not a backup (its first 16 bytes are not the magic it
  knows), the safe outcome: it would find a manifest naming files the backup lacks.
- **Size shown first.** The screen adds the real sizes of the files it would copy (plus about 160 bytes an
  entry for the headers and the trailer): "About 14.2 GB, of which videos 12.9 GB". One question gives both
  sizes, with and without the videos (the one without is sized with the manifest as the backup will hold it,
  never undercounted), so ticking the box needs no second one, and the screen asks once for each set of
  documents. A destination the app cannot measure (an Android document provider) is not checked; a failure
  there says whether the earlier file at that place was emptied. Before any byte is written to a chosen file, the room at its destination is checked
  against that size.

## Format 19: the patient's own cloud AI key (#72)

This build understands manifest formats 1–19. The manifest may contain `cloudAiKeys`, an array of at most 4 entries `{id, provider, label, keyLast4, addedAtMs, key}`: a random id, the provider (`anthropic` only), the patient's label (1 to 60 characters, trimmed, no control characters), the last four characters of the key, the time added, and the key itself as a string (`sk-ant-`, 20 to 256 ASCII printable bytes, no spaces, never `sk-ant-admin…`). It is encrypted with the manifest, so it is in every backup; a key removed later is still in older backups. Absence is the canonical empty state (the field is not written when empty). Unknown fields, a `keyLast4` that is not the key's own last four characters, a duplicate id or key, an administration key, and more than four entries are refused as corrupt; the field is forbidden in older declared formats. A writable unlock upgrades a vault from format 18 or lower as for every format; read-only recovery does not. Older builds must refuse format 19 rather than read or drop the field. The key is only ever read by native code and is never in the snapshot or any command's answer: the page can be given the masked entry (id, provider, label, last four, time) and nothing else.

**The number.** Format numbers are taken at merge, with no gap: this one is 19 because it merges after device approval contract v2's 17 (#418) and hiding a whole folder's 18 (#574). It was drafted as 14, then 17, then 18, and renumbers again, with no gap, if another bump merges first. A renumber changes `MANIFEST_FORMAT_CLOUD_KEYS` in `vault.rs`, this heading and the tests that name 18 and 19. The code that adds, lists and removes keys is compiled only for tests and the `cloud-ai` Cargo feature (off by default; refused in release builds, #72); the field and its checks are in every build. The history events `cloudKeyAdded` and `cloudKeyRemoved` follow the handover's profile events.

## Format 20 (provisional): stopping checks on a clinic and the saved "clinic removed" marker (#160 stage 3)

This build understands manifest formats 1–20. **The number is provisional** and is taken at merge, with no gap (see "Format numbers are taken at merge"): 19 is the cloud AI key's (#389, merged), so this is the next free number; it becomes a later one if another bump merges first. A renumber changes `MANIFEST_FORMAT_LINK_STATE` in `vault.rs`, this heading and the tests that name it (they use the constant). A vault at a lower format upgrades at its next writable unlock, in a commit of its own, like any older one. An older build refuses format 20 as newer, so it never reads these fields as damage (a link refuses fields it does not know) or the events below as a corrupt history. Header, object and backup container formats do not change.

Stage 3 of #160 adds two optional fields to a link in `portalLinks[]` and two history events:

- `stoppedAtMs`: when the patient stopped checking this clinic (the link, its keys and the custody proof of its documents stay);
- `clinicRemovedAtMs`: when a check first got a real 403 `portal_device_removed` for this device (a 404 never sets it);
- the events `portalLinkStopped` and `portalLinkClinicRemoved`, each with the link's id, the profile id and the clinic name, never keys, device ids or documents. ("Remove all incomplete attempts" writes one `portalLinkRemoved` per link, the event of format 16.)

Both fields are left out when not set. A manifest that declares a format below 20, or a link that has no clinic yet, that carries either is damaged (`Corrupt`). A link with either field set is never asked in a check, a notice or a poll, and no notice key is enrolled for it (one already held is given up and wiped); stopping is refused with `Invalid` while a notice destination is enrolled, as for a removal. A manual check still asks a clinic-removed link once per run (the clinic may have taken the device back), and an answer clears `clinicRemovedAtMs`. "Remove all incomplete attempts" removes every link that never finished linking in one commit and returns the count; linked clinics and saved documents are untouched.

## Format 21: Cloud AI consent and send history (#624)

Format 21 adds per-vault consent and four events to the encrypted history. Every build reads and upgrades the same format, including builds with Cloud AI disabled. The format-19 key records and the format-20 link fields keep their existing meanings.

**Per-vault consent.** The manifest may also contain `cloudAiConsent`, a boolean: whether the patient turned cloud AI on for THIS vault. It is written only while it is `true` (absence is off, the default), is encrypted with the manifest, and is therefore in every backup, so a restore brings it back as it was when the backup was made (the restore summary says so). Writers may persist consent only at format 21 or later. It is cleared by the switch in Settings, when the last key is removed, and in the copy a reset sets aside when the reset is made while the vault is unlocked; a reset from the lock screen cannot write to the encrypted manifest, so that copy may still hold `true`, and a vault opened from the `set-aside/` folder never allows cloud AI whatever it holds (and cannot turn it on). In recovery mode (nothing on disk may be replaced) it can be turned off for the session only, never on. Every change writes a history entry (`cloudAiOn`, `cloudAiOff`).

The new events are `cloudAiOn`, `cloudAiOff`, `aiCloudSent` and `aiCloudAnswered`. An off entry records the reason in `how`. A send or answer may carry a `detail` string of up to 160 characters for the model or outcome, request ID and token counts. Document text, answers and keys stay out of these entries.

A writable unlock upgrades both authenticated manifest slots before writing a new event. Existing format-20 vaults retain their keys, links and history, with consent off by default. An authenticated vault from an earlier evaluation build of this change may already contain consent or cloud events. The upgrade preserves them. A format-20 build opening the upgraded vault reports that it needs a newer build before reading the new history. Header, object and backup container formats are unchanged.

## Format 22 (provisional): the sent record (#282)

Format 22 adds what the patient sent to a clinic (`mycarlos-send/1`, the portal's `docs/architecture/mycarlos-send.md`) and two history events. The number is taken at merge, with no gap.

**The sent record.** The manifest may contain `sentRecord`, written only when it holds something, with three parts:

- `messages`: one entry per message the patient sent or began to send. Each holds its `messageId` (also its conversation id: v1 has no replies), `linkId`, `profileId`, the upload request it answers (`requestRef` and the clinic-signed `request` as received, compact), the envelope's `createdAt` and `expiresAt` (Unix seconds), `queuedAtMs`, `status` and `statusAtMs`, a `reason`, the patient's `body` (left out while empty; slice 1 sends no text), its `attachments`, the message `chainHead`, the clinic's verified `acks`, `unverifiedAckAtMs`, `portalSays`, `portalCancelPending` and `attempts`. Each attachment keeps the descriptor its signed envelope gives (`attachmentId`, `name`, `mediaType`, `size`, `sha256`, `chunkCount`, `chainHead`) and, for a vault file, its `recordId`. **The file's bytes are not copied, and no key is kept**: the content key lives only in memory.
- `pruned`: how many settled messages were removed to keep the record bounded.
- `inboxKeyMarks`: per link, the highest inbox key statement serial accepted, its `kid`, and every `kid` seen revoked (at most 64), so that a portal cannot roll a link back to an older or revoked clinic inbox key after a restart.

**States** are the contract's (`queued`, `sending`, `received`, `collected`, `filed`, `refused`, `expired`, `recalled`, `cancelled`) and change only as its table allows. A clinic state is set only from an acknowledgement whose signature verified against the link's pinned keys, and that acknowledgement is kept as proof (at most 8). One that did not verify changes nothing; `unverifiedAckAtMs` records that one was seen, until a verified `filed` clears it. After a signed `collected`, an unsigned `refused` or `expired` from the portal goes in `portalSays` and changes no state. A `refused` carries one of the contract's fixed reasons; a `cancelled` may carry the app's own: `interrupted` (a lock, a restart or a crash ended the upload), `link_removed`, or `window_closed` (the portal's one closed-window answer).

**Written before the network is used.** A message is sealed in memory, then committed as `queued`, then sent. An interrupted send is never resumed across a lock or a restart: the next look at the record marks it `cancelled`, reason `interrupted`, with `portalCancelPending` set until the portal has been asked to cancel it.

**Bounds.** At most 200 messages and 4 MiB of them as stored JSON. To make room, the oldest message in a final state goes first, then the oldest `filed` one; a message still `queued` or `sending` is never pruned. When nothing can be pruned, a new send is refused. Every message must name a profile of the vault, at most 10 attachments, hex SHA-256 values and chain heads, compact objects of at most 8 KiB, and no two messages or attachments of a message may share an id; anything else is damage. A record in a manifest at a format below 22 is damage too.

**History.** `sendQueued` (the message id, the link, the person and, for a vault file, the record id) and `sendStateChanged` (the message id and link; `how` the new state, `detail` the reason code). A history entry gains the field `messageId` for these events. **No text, file name or clinic words** are in either. A profile handover does not carry the sent record or these events.

A writable unlock upgrades both manifest slots to 22 before anything else is written. A format-21 build refuses the upgraded vault as newer. Header, object and backup container formats are unchanged.

## Sealed inbox (inbox format 1, #49)

A file shared to myCarlos while the vault is locked cannot be written into the vault, which needs the passphrase. It is sealed into an **inbox** folder outside `vault-home` (per vault id: `inbox/<vault_id>/`), with a public key, and imported at the next unlock after the patient confirms. This is a format of its own: **it is not a manifest format and does not change the vault format number**; older builds ignore the folder. Stage 1 (`sealed_inbox.rs`) defines the format, the key and the caps; nothing writes or reads the folder yet.

- **Key.** `ikm = HKDF-SHA256(salt = vault_id, ikm = master_key).expand("mycarlos/inbox-x25519/v1", 32)`; the X25519 pair is HPKE `DeriveKeyPair(ikm)` (RFC 9180, DHKEM(X25519, HKDF-SHA256)). The secret is never stored; the public half goes to `inbox.pub` at unlock: **exactly the 32 raw public-key bytes, no header and no version line** (the version is in the derivation label and in every item; a file of any other length or content is "changed", never read). `key_id = SHA-256("mycarlos/inbox/key-id/v1" || public)[..16]`. A public key is accepted only if it is exactly 32 bytes, in the canonical encoding (top bit clear, below 2^255 - 19), not all zero, and not a low-order point (a trial encapsulation must succeed). An item is opened only under the item id its file name gave.
- **Item** (`<32 lowercase hex item id>.mcin`; only names matching exactly this, or `.part` for an item being sealed, are ever touched):
  - a fixed **80-byte header**: `MCINBOX1`, format byte 1, 7 zero bytes, item id (16), key id (16), HPKE encapsulated key (32). The whole header is the AAD of everything below;
  - the **body**: 1 MiB plaintext chunks, XChaCha20-Poly1305 under `body_key`, nonce = chunk counter in the last 8 bytes, AAD = header \|\| chunk index (8, big-endian) \|\| final flag (1). The last chunk is always flagged, even when full;
  - a fixed **1 040-byte trailer** written after the body: the sealed meta under `meta_key`, nonce zero, AAD = header \\|\\| body length (8, big-endian). The 1 024-byte meta plaintext is: byte 0 version (1); bytes 1-2 name length (big-endian, at most 512); bytes 3-10 `received_at` (Unix seconds, big-endian); bytes 11-18 the plaintext size actually streamed (big-endian, 1 to 100 MiB); byte 19 source (0 shared, 1 opened); bytes 20-531 the name (UTF-8, as given by the sender and bounded, **not trusted: the importing stage cleans it again with the vault's rename rules**), zero-padded; bytes 532-1023 zero. Anything else (another version, a name past its length, a non-zero pad, a size that is not the body's) is refused. A `received_at` more than 24 hours ahead of the clock is not believed (the item is treated as malformed);
  - `body_key` and `meta_key` are `export("mycarlos/inbox/body-key/v1" | "mycarlos/inbox/meta-key/v1", 32)` of the HPKE context (base mode, `info = "mycarlos/inbox/v1"`); no key is in the file.
  - The body length must equal the trailer's size plus one 16-byte tag per chunk; a file over 100 MiB, empty, or of any other length is refused. 100 MiB is enforced while streaming.
- **What a locked app can and cannot check.** **Items are unauthenticated**: sealing needs only the public key, so anyone who can write the inbox folder can seal an item, and nothing in a file says who sealed it. The locked app also **cannot verify `inbox.pub`**: it has no secret to check it against, so a process that can write the folder can replace the key, and what the locked app then seals goes to that key, not the vault's. The format therefore promises only this: what is sealed under the vault's key opens only with the passphrase, and a file is never imported without the patient's confirmation (its name and the sender's claims are not trusted). The importing stage has to check every item against the key the unlocked app derives (an item whose key id is not that key's is not opened) and rewrite `inbox.pub` from the derived key at every unlock; it cannot restore anything that was sealed to a replaced key.
- **Record id.** An item's document gets the record id `UUIDv4-shaped(HMAC-SHA256(HKDF(master_key, salt = vault_id, "mycarlos/inbox-record-id/v1"), item_id)[..16])`, so importing the same item twice is recognised by an id that already exists.
- **Caps** (defaults): 100 items, 100 MiB per file, 512 MiB in the folder (`.part` files count), 512 MiB of free space left after sealing, 7 days from the sealed time. One function counts and admits; sealing happens under an exclusive lock file.

- **At unlock (stage 3).** Once per unlocked session, `inbox.pub` is compared with the derived key and rewritten (a different file is said to the patient, never silently replaced), and each item is opened far enough to check it (header, key id, sealed trailer, sizes, the id against the name). An item that does not open, or is past its age by its sealed time, is deleted and **never counts against the item cap** (junk named like an item cannot starve a real one); an item sealed to another key is left until its file time is twice the age; an item whose derived record id is already a record of the vault was imported and only its delete was lost, so it is deleted silently. The rest are offered in the received-files confirm list (Shared with me): **Import** streams the item through its decrypting reader into the vault with the derived record id, and the item file is deleted **only after the manifest commit** that added the record (or found it already there); **Not now** leaves the items for the next unlock; **Remove** deletes them. A chunk that fails its check part-way is named and deleted and adds nothing. Nothing in the vault format changes.

