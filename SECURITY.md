# Security reporting

- **Covers:** how to report a vulnerability or a patient-data incident.
- **For:** anyone who finds one.
- **Source of truth:** this page; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: every statement on this page.

myCarlos is an unreleased synthetic-data evaluation. No version is approved for patient records.

Do not report a suspected vulnerability or patient-data incident in a public issue. Use the
[CARLOS private advisory channel](https://github.com/carlos-emr/carlos/security/advisories/new)
and identify `carlos-emr/mycarlos` and the affected source revision. Include a minimal synthetic
reproduction, with no patient files, vaults, passwords, exports, screenshots, or sensitive logs.

The upstream policy's targets remain acknowledgement within five business days and initial
assessment within ten business days. These are volunteer-maintainer targets, not guarantees.

Private vulnerability reporting is not enabled in this repository (checked 8 December 2026).
Repository administrators must enable and verify it before this page names it as the intake route.
Production incident ownership, remediation deadlines, and privacy/clinical contacts remain
release gates in [SECURITY_OPERATIONS.md](SECURITY_OPERATIONS.md).
