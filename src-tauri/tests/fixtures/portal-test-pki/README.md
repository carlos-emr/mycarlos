# Loopback test certificates (FAKE; never trust them)

- **Covers:** the loopback test certificates (FAKE).
- **For:** developers.
- **Source of truth:** `src-tauri/src/portal_client.rs` (module `network_tests`); where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: links, file paths and commands.

Used only by the `portal_client` network tests (`src-tauri/src/portal_client.rs`, module `network_tests`) to run
a local HTTPS server. They are throwaway keys made for this purpose and are never added to any trust store: the tests
hand the root to the client only through a `cfg(test)` seam. The root's key is public (`test-pki/`), so the root is
**name-constrained** and **short-lived**: it vouches only for `localhost`, `*.local`, `*.test`, loopback, the private
IPv4 ranges (10/8, 172.16/12, 192.168/16) and link-local addresses, and it is valid from 30 Nov 2026 for 5 years
(until 30 Nov 2031; after that the network tests need a reissue, with the same key, subject and constraints). The two
leaves were made on 23 Nov 2026 (100 years); the `other` leaf was reissued on 30 Nov 2026 for `other.test`.

| File | What it is |
| --- | --- |
| `ca.der.b64` | the test root (ECDSA P-256, CA:TRUE, pathlen 0, critical NameConstraints, 5 years), DER in base64 |
| `leaf.der.b64`, `leaf.pkcs8.b64` | the server certificate for `127.0.0.1` and `localhost`, and its key (PKCS#8 DER in base64) |
| `other.der.b64`, `other.pkcs8.b64` | a certificate for `other.test` only, for the hostname-mismatch test |

Made with `openssl ecparam`/`req`/`x509`; base64 of DER (no PEM armour) so that secret scanners do not mistake
a test key for a real one.
