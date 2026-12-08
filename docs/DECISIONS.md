# myCarlos decisions log

## Framework evaluation outcome (from the former EVALUATION.md)


Tauri v2 has been selected as the myCarlos application shell for the next development phase.
See [`ARCHITECTURE_DECISION.md`](../ARCHITECTURE_DECISION.md) for the decision and constraints.
See [`THREAT_MODEL.md`](../THREAT_MODEL.md) for the security boundaries and Secure Vault v0.1 gate.

The initial supported platforms are Windows, macOS, Android, and iOS. Linux is deferred until the
documented `glib` backport and updated dependency graph pass security and device/release review. The
Linux CI job remains only as an unsupported compatibility monitor.

The dedicated-repository import remains a draft synthetic-data evaluation.
[CARLOS PR #3544](https://github.com/carlos-emr/carlos/pull/3544) is retained as historical evidence
and superseded by this repository. The remaining tasks below are promotion and production-readiness
gates, not a reason to maintain a parallel Electron/Capacitor implementation.

