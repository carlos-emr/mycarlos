# FAKE test root, trusted only by debug builds; the release gate refuses it; never use it for anything real

- **Covers:** the FAKE test root trusted only by debug builds, and issuing a test portal certificate.
- **For:** developers linking a phone to a test portal.
- **Source of truth:** the script in this folder; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: links, file paths and commands.

This folder holds the **private key of the FAKE test root** that a **debug** build of myCarlos trusts, and a
script that uses it to issue a certificate for a **test portal** running on your own computer. It exists so that a
developer can link a real phone to a test portal on the same network (see TESTING.md, "Linking a phone to a test
portal on your computer").

**The key is public on purpose.** It is FAKE and for tests only. Anyone can read it here, so a certificate that this
root signs proves nothing about who holds the server. That is safe only because of how the root is used:

- It is bundled **only into debug builds**, in `src/debug/res/raw` with `debug-overrides` (`scripts/configure-android-security.mjs`).
  A release APK or AAB has no such resource, and `npm run check:release-safety` refuses a release build that carries
  or allows it.
- The portal connection uses the app's network security configuration (#621), so a debug build trusts this root and a
  release build does not. A build made before #621 does not trust it; TESTING.md says how to tell.
- The root is **name-constrained** (a critical NameConstraints extension) and **expires after 5 years** (30 Nov 2031),
  because its key is public: it vouches only for `localhost`, `*.local`, `*.test`, loopback, 10.0.0.0/8, 172.16.0.0/12,
  192.168.0.0/16 and link-local addresses, so a client that enforces name constraints refuses a certificate it signs for
  anything else. (A client may not enforce them on a trust anchor: Android's platform validation reads them from
  intermediate certificates, so only the debug build's narrow use keeps that safe; rustls's webpki enforces them.)
  `issue-portal-test-cert.sh` refuses names outside them.
- The portal address a debug build is pointed at must be a **test portal with FAKE data**. Never put real patient
  data behind a certificate from this root, and install `ca.pem` as a trusted root **only on a device or virtual
  machine used for nothing else** (and remove it afterwards).
- Do not use it for a clinic, a demo that shows real names, or a public address.

| File | What it is |
| --- | --- |
| `ca.pkcs8.b64` | the root's private key, ECDSA P-256, PKCS#8 DER in base64 (no PEM armour, like the other test keys) |
| `issue-portal-test-cert.sh` | `test-pki/issue-portal-test-cert.sh --out DIR 192.168.1.20 my-pc.local`: a 90-day server certificate for those addresses |
| *(the root certificate)* | `src-tauri/tests/fixtures/portal-test-pki/ca.der.b64`: the same file the debug build bundles |
| `three-piece-computer.sh` | the computer side of the three-piece test set-up (CARLOS in a VM, the portal and myCarlos on your computer): `setup [--vm USER@HOST]` makes the certificate, pin, shared secrets and keys, and copies the CARLOS half to the VM; `portal` starts the portal over HTTPS; `tunnel --vm USER@HOST` opens the SSH tunnel |
| `three-piece-vm.sh` | the CARLOS side, run in the test VM: `setup` adds the settings, trusts the FAKE root, makes the clinic's signing key and sealing keyring, registers the clinic's public key, adds the LOCAL email sender and restarts CARLOS; `mail` runs the mail catcher; `check` checks the portal, the settings and the mail catcher |

The two `three-piece-*` scripts do the getting-started guide's steps 3 to 7 for FAKE data on test machines only.
Both are safe to run again: they keep the keys and secrets they made (the computer script makes new ones with
`--force`). The clinic email footer is still set by hand in CARLOS (**Administration > Emails > Configure
Email**).

The public key of `ca.pkcs8.b64` equals the root certificate's (SHA-256 of the SubjectPublicKeyInfo DER,
`ca0518dcba3eef05099e23bcbc8c508b956e4b499f2ca013b007e59ac1e154bc`). A test in
`scripts/configure-android-security.test.mjs` checks that on every run, and the script refuses a key that
does not match.

**Secret scanners will flag this key.** That is expected; mark it as a test credential. It is the one private key
the project keeps in the repository on purpose, and nothing real is protected by it.
