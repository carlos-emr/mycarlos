# myCarlos glossary

- **Covers:** the words the code, the documents and the interface use.
- **For:** everyone.
- **Source of truth:** the code and documents each row names; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: every statement on this page.

The words the code, the documents and the interface use, in the sense they have here.

| Word | Meaning | More |
| --- | --- | --- |
| **Vault** | The encrypted store of one patient's documents on one device: a folder of encrypted objects, two manifest slots and a history, opened with a passphrase or the recovery key. | [VAULT_FORMAT.md](../VAULT_FORMAT.md) |
| **Vault slot** | One of several vaults on the same device, chosen by name at unlock (#357). | `src-tauri/src/vault_slots.rs` |
| **Profile** (person) | One person whose documents a vault holds; a vault can hold several, for example a family. | [VAULT_FORMAT.md](../VAULT_FORMAT.md) |
| **Manifest** | The encrypted index of a vault: profiles, folders, documents, links. Written to two slots, each with a generation number; its format number is the "Format N" of VAULT_FORMAT.md. | [VAULT_FORMAT.md](../VAULT_FORMAT.md), [MIGRATIONS.md](../MIGRATIONS.md) |
| **History** | The vault's hash-chained record of what happened to each document and to the vault (#71). It stays on the device. | [VAULT_FORMAT.md](../VAULT_FORMAT.md) |
| **Recovery key** | A second secret, written down by the patient, that opens the vault when the passphrase is forgotten. | [VAULT_FORMAT.md](../VAULT_FORMAT.md#recovery-key-header-format-2) |
| **Hidden** | Taken out of view but kept, encrypted, and restorable. Nothing in myCarlos is deleted (#71): documents, people, folders and AI answers are hidden. | [VAULT_FORMAT.md](../VAULT_FORMAT.md) |
| **Set aside** | What "start again" and "restore over" do to a whole vault: it is moved, whole and encrypted, into a `set-aside` folder, never erased. | [docs/STATUS.md](STATUS.md) |
| **Backup** | The portable encrypted backup file the patient saves from Security and restores from the unlock screen. | [VAULT_FORMAT.md](../VAULT_FORMAT.md#portable-encrypted-backup) |
| **Handover package** | One person's documents exported to be opened in that person's own myCarlos (#360). | [VAULT_FORMAT.md](../VAULT_FORMAT.md#profile-handover-package-360-pr-1) |
| **Readable copy** | A document saved outside the vault ("Save a copy"); it is no longer protected. | [PRIVACY_REVIEW.md](../PRIVACY_REVIEW.md) |
| **Shared with me** | Files given to myCarlos by the operating system (Share menu, Open With) that wait to be filed. | TESTING.md, "What to try" |
| **Portal** | The clinic's patient portal (`carlos-emr/carlos-portal`). For myCarlos it is a mailbox. | [PORTAL_LINK.md](PORTAL_LINK.md) |
| **Link** | The joining of one vault's profile to one clinic's portal, with its own keys. | [PORTAL_LINK.md](PORTAL_LINK.md#1-linking) |
| **Approval** | The clinic's signed acceptance of a linked device, by staff or with a clinic code. Until then nothing is sent to it. | [PORTAL_LINK.md](PORTAL_LINK.md#2-the-clinic-approves-the-device) |
| **Clinic keys** | The clinic's public signing keys, pinned at linking; every document and approval is checked against them. | [PORTAL_LINK.md](PORTAL_LINK.md#3-the-clinics-keys) |
| **Delivery, pickup, receipt** | A sealed copy of a document for one device; collecting and filing it; the signed confirmation sent after filing. | [PORTAL_LINK.md](PORTAL_LINK.md#5-picking-up-filing-and-the-receipt) |
| **Verified** | Shown on a document whose clinic signatures and bindings checked out against the pinned clinic keys. | [PORTAL_LINK.md](PORTAL_LINK.md) |
| **Reading aid** | A clinician-approved AI summary delivered as its own copy, bound to the original it reads. | `src-tauri/src/reading_aid.rs` |
| **Waiting key** (in older myCarlos text and code, "notice key", as in `notice_key.rs`) | A per-link key kept outside the vault that can only ask a portal "is anything waiting?", so notices work while locked. The portal says only "waiting key". | [SECURITY_OPERATIONS.md](../SECURITY_OPERATIONS.md#tray-notices-230-the-waiting-key) |
| **Tray mode** | myCarlos keeping running in the system tray with the vault locked (#206, #230). | `src-tauri/src/desktop_background.rs` |
| **AI helper** | The local model that summarizes or explains a document on the device (#72); the identifier remover runs before any text leaves the vault. | [AI_HELPER_NOTICE.md](../AI_HELPER_NOTICE.md) |
| **Model helper, PDF helper** | The app's own executable started again in a confined mode (`--mycarlos-model-helper`, `--mycarlos-pdf-helper`) to run the model or open untrusted PDFs. | [ARCHITECTURE.md](ARCHITECTURE.md) |
| **FAKE** | The prefix of every made-up name, file and record used in tests and samples. Real patient data is never used. | [CONTRIBUTING.md](../CONTRIBUTING.md#fake-manual-test-data) |
| **Playtest** | An automated journey through one user path of the installed app. | [TESTING-DEV.md](TESTING-DEV.md) |
| **The owner** | The project's owner, who makes product, release and legal decisions. | [DECISIONS.md](DECISIONS.md) |
| **The publisher** | The organization that will publish the app in the stores and hold its signing and push keys. | [IOS_PUSH.md](../IOS_PUSH.md), [ANDROID_RELEASE.md](../ANDROID_RELEASE.md) |
