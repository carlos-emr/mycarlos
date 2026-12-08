# myCarlos Tauri evaluation

> **Synthetic-data development only — do not use real patient files.** The native app now includes
> an encrypted durable-vault vertical slice, but it has not passed the security, privacy, signing,
> physical-device, or release gates required for PHI. It can link to a clinic's patient portal to
> receive documents (test portals only) and never connects to CARLOS EMR itself.

**[Download the Windows evaluation build](https://github.com/carlos-emr/mycarlos/actions/workflows/mycarlos.yml?query=branch%3Amain+event%3Apush)**
— open the newest run with a successful **Windows native build** job and select
**myCarlos-Windows-x64-Evaluation** under Artifacts
(GitHub sign-in required). Extract the ZIP, run `myCarlos-Evaluation-Windows-x64-setup.exe`,
and launch **myCarlos Evaluation** from Start. The download includes sample PDFs.
See [Windows installation and signing](WINDOWS.md) for details.

**[Testing guide](TESTING.md)** — install on macOS, Android, or the iOS Simulator from the same
runs, and what to try on every platform, including Windows.

This application began as the framework-selection proof of concept for the patient-held record proposed in
[`carlos-emr/carlos#3474`](https://github.com/carlos-emr/carlos/issues/3474). It uses one responsive
React/TypeScript web UI with a narrow Rust boundary and Tauri's native document picker. The branch
now also contains a synthetic-data local-vault MVP slice; it remains evaluation code rather than a
patient pilot or production application.

**Tauri v2 is the selected application shell for the next development phase.** This is a framework
decision, not production approval. [`ARCHITECTURE_DECISION.md`](ARCHITECTURE_DECISION.md) records the
decision and its limits. This is the dedicated myCarlos repository;
[docs/STATUS.md](docs/STATUS.md#where-this-repository-came-from-the-former-handoffmd) records the source revision and original review discussion.
The imported application remains a synthetic-data evaluation. myCarlos is free software
under the GNU Affero General Public License, version 3 or (at your option) any later version
(`AGPL-3.0-or-later`); see [LICENSE](LICENSE) and [LICENSE_NOTES.md](LICENSE_NOTES.md).

[`THREAT_MODEL.md`](THREAT_MODEL.md) defines the assets, trust boundaries, credible threats,
required controls, and the Secure Vault v0.1 acceptance gate. [`VAULT_FORMAT.md`](VAULT_FORMAT.md)
records the implemented local format and the decisions and release-gate work that remain.
[`docs/STATUS.md`](docs/STATUS.md) separates the implemented synthetic-data milestone from the open
security, device, integration, and release gates. [`PRODUCT_DECISIONS.md`](PRODUCT_DECISIONS.md)
records the approved patient-pilot behavior; most of that larger scope is not implemented here.
[`MASVS_MAPPING.md`](MASVS_MAPPING.md) provides a non-compliance working map of every MASVS v2.1.0
control, and [`SECURITY_OPERATIONS.md`](SECURITY_OPERATIONS.md) fixes the evaluation's no-egress,
incident, supported-version and future release boundaries. [`PRIVACY_REVIEW.md`](PRIVACY_REVIEW.md)
is a plain-language draft for a privacy officer starting a privacy impact assessment.

Use [the framework evaluation checklist](TESTING.md#the-framework-evaluation-checklist) to reproduce the evaluation evidence and record remaining
platform findings. The UI
follows the filing-cabinet visual direction proposed in
[`carlos-emr/carlos#3479`](https://github.com/carlos-emr/carlos/pull/3479), while retaining an
always-visible evaluation warning so screenshots and test sessions cannot be mistaken for evidence
of production readiness.

