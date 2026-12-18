# myCarlos

- **Covers:** what myCarlos is, where it stands, how to try it, and the order to read the other documents in.
- **For:** everyone, first.
- **Source of truth:** [docs/STATUS.md](docs/STATUS.md) for status; each linked page for its topic; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: every statement on this page.

> **Synthetic-data development only — do not use real patient files.** The native app now includes
> an encrypted durable-vault vertical slice, but it has not passed the security, privacy, signing,
> physical-device, or release gates required for PHI. It can link to a clinic's patient portal to
> receive documents (test portals only) and never connects to CARLOS EMR itself.

myCarlos is a patient-held health record: an app in which a patient keeps their own medical documents in an
encrypted vault on their own computer or phone, and receives documents their clinic sends them through the clinic's
patient portal. It is one [Tauri v2](https://v2.tauri.app/) app for Windows, macOS, Android and iOS, with a
React/TypeScript interface and a Rust core that owns the vault, the files and the network. It began as the proposal
in [`carlos-emr/carlos#3474`](https://github.com/carlos-emr/carlos/issues/3474), with the filing-cabinet design of
[`carlos-emr/carlos#3479`](https://github.com/carlos-emr/carlos/pull/3479).

**Status:** an evaluation. CI builds every platform, but no version has been released or approved for patient
records, and the device checks on real phones and computers are still open. What works, what does not, and what is
in flight: [docs/STATUS.md](docs/STATUS.md).

## Try it

**[Download the Windows evaluation build](https://github.com/carlos-emr/mycarlos/actions/workflows/mycarlos.yml?query=branch%3Amain+event%3Apush)**
— open the newest run with a successful **Windows native build** job and select
**myCarlos-Windows-x64-Evaluation** under Artifacts
(GitHub sign-in required). Extract the ZIP, run `myCarlos-Evaluation-Windows-x64-setup.exe`,
and launch **myCarlos Evaluation** from Start. The download includes sample PDFs.
See [Windows installation and signing](WINDOWS.md) for details.

**[Testing guide](TESTING.md)** — install on macOS, Android, or the iOS Simulator from the same
runs, and what to try on every platform, including Windows.

## Start here: reading order for a new contributor

1. **What it is and where it stands**: this page, then [docs/STATUS.md](docs/STATUS.md) (platforms, what the app
   does, open work and open pull requests) and [docs/GLOSSARY.md](docs/GLOSSARY.md) (the words used everywhere).
2. **Set up, build and check**: [CONTRIBUTING.md](CONTRIBUTING.md), starting with its
   [first-day checklist](CONTRIBUTING.md#your-first-day).
3. **How it is built**: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (the map of the code), then
   [VAULT_FORMAT.md](VAULT_FORMAT.md) and [MIGRATIONS.md](MIGRATIONS.md) (the vault), and
   [docs/PORTAL_LINK.md](docs/PORTAL_LINK.md) (the clinic link, across myCarlos, the portal and CARLOS).
4. **Testing and CI**: [docs/TESTING-DEV.md](docs/TESTING-DEV.md) (every test layer and CI job),
   [COVERAGE.md](COVERAGE.md), [COVERAGE-RUST.md](COVERAGE-RUST.md); trying builds by hand: [TESTING.md](TESTING.md).
5. **Releasing**: [RELEASE.md](RELEASE.md).
6. **Security and privacy**: [THREAT_MODEL.md](THREAT_MODEL.md), [SECURITY_OPERATIONS.md](SECURITY_OPERATIONS.md),
   [MASVS_MAPPING.md](MASVS_MAPPING.md), [PRIVACY_REVIEW.md](PRIVACY_REVIEW.md), the AI helper's
   [AI_HELPER_NOTICE.md](AI_HELPER_NOTICE.md); reporting a vulnerability: [SECURITY.md](SECURITY.md).
7. **Why things are the way they are**: [docs/DECISIONS.md](docs/DECISIONS.md) (the decisions log, and what is
   still waiting for a decision), [ARCHITECTURE_DECISION.md](ARCHITECTURE_DECISION.md),
   [PRODUCT_DECISIONS.md](PRODUCT_DECISIONS.md), [DEPENDENCY_REVIEW.md](DEPENDENCY_REVIEW.md).
8. **Open work**: the issues and pull requests listed in [docs/STATUS.md](docs/STATUS.md#open-work-as-of-8-december-2026).

AI agents start at [AGENTS.md](AGENTS.md): the repository map, exact commands and the rules a change must keep.

Where this repository came from (it was imported from CARLOS on 14 September 2026) is at the end of
[docs/STATUS.md](docs/STATUS.md#where-this-repository-came-from-the-former-handoffmd).

## Licence

myCarlos is free software under the GNU Affero General Public License, version 3 or (at your option) any later
version (`AGPL-3.0-or-later`), with an additional permission for app stores
([LICENSE_APP_STORE_PERMISSION.md](LICENSE_APP_STORE_PERMISSION.md)); see [LICENSE](LICENSE) and
[LICENSE_NOTES.md](LICENSE_NOTES.md). Third-party
notices: [NOTICES.md](NOTICES.md). [UPSTREAM_NOTICE.md](UPSTREAM_NOTICE.md) is kept from the CARLOS repository.
