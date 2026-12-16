# Dependency review

- **Covers:** every dependency decision: what was added, removed, pinned or patched, and why.
- **For:** reviewers of a dependency change.
- **Source of truth:** `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/vendor/`; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: links, file paths and commands.

## Windows second-launch forwarding (#53, partial)

`tauri-plugin-single-instance` is pinned at `=2.4.0` (Apache-2.0 OR MIT), with a
reviewed Windows-only local transport delta. Complete upstream archive identity,
licenses, source revision and the full patch are retained in
[`src-tauri/vendor`](src-tauri/vendor/README.md). The application dependency is
Windows-only, without the optional deep-link or semver features. The app registers
it first, before any vault or webview setup, and forwards through the same bounded
receive queue as initial arguments. A fixed, payload-free DOM notification refreshes
an already-focused window without new renderer permissions or CSP changes.

The compatible release accepts Tauri 2.10; the lock retains upstream Tauri 2.11.5.
The inspected 2.5.x releases require Tauri 2.12, so they are not substituted for
the existing reviewed runtime. The patch bounds the native message read, preserves
supported arguments without lossy conversion or delimiter injection, rejects
legacy acknowledgements, and fails closed during startup or failed handoff.
Its exact lifecycle and platform limits are described in the vendor record.

Cargo resolves 32 added packages: this plugin and support for its upstream Linux
D-Bus backend, which remains in the complete upstream manifest even though the
application uses the plugin only on Windows. They are locked for the all-target
graph; the Linux backend is not enabled by a Windows-only application dependency.
Every existing package version, including P-256 0.14 / ECDSA 0.17 and Tauri 2.11.5,
is preserved. Existing `tracing` and `enumflags2` dependency lists gain the support
features needed by the added graph. All 32 additions declare MIT, Apache-2.0 OR MIT,
or MIT OR Apache-2.0, compatible with AGPL-3.0-or-later.

Vendor reconstruction verifies both patches against their checksum-pinned
archives. The graph check allows only these two local dependency identities;
the audit helper restores both registry identities in a temporary lockfile so
upstream advisories remain visible. It ignores no advisory; RUSTSEC-2026-0620 is cleared
by the dalek 3 upgrade (see "Dalek 3 and HPKE 0.14" below).
Host codec tests and cross-compilation do not replace real Windows IPC and
two-process lifecycle acceptance, or the remaining installer/Explorer checks.

On 27 October 2026, the actual pinned `cargo-audit` 0.22.2 scans of the temporary
registry-restored main lock and the separate glib regression lock both exited zero.
The main scan reported these twelve nonfatal warnings under the scanner's default
policy. None was ignored or suppressed at that date; an exit of zero is not advisory clearance.

| Package | Locked version | Warning / advisory |
|---|---|---|
| proc-macro-error | 1.0.4 | unmaintained, RUSTSEC-2024-0370 |
| unic-char-property | 0.9.0 | unmaintained, RUSTSEC-2025-0081 |
| unic-char-range | 0.9.0 | unmaintained, RUSTSEC-2025-0075 |
| unic-common | 0.9.0 | unmaintained, RUSTSEC-2025-0080 |
| unic-ucd-ident | 0.9.0 | unmaintained, RUSTSEC-2025-0100 |
| unic-ucd-version | 0.9.0 | unmaintained, RUSTSEC-2025-0098 |
| zbus_names | 4.3.5 | unmaintained, RUSTSEC-2026-0371 |
| zvariant | 5.15.1 | unmaintained, RUSTSEC-2026-0370 |
| zvariant_derive | 5.15.1 | unmaintained, RUSTSEC-2026-0372 |
| glib | 0.18.5 | unsound, RUSTSEC-2024-0429; reviewed source backport below |
| tokio | 1.53.1 | unsound, RUSTSEC-2026-0386; unchanged baseline, unresolved by this change |
| inout | 0.2.3 | yanked |

The three D-Bus warnings enter the all-target lock with the new plugin's upstream
Linux backend; the application does not enable that backend. This explains their
graph location and is not a dismissal of the advisories. See the primary
[zbus_names](https://rustsec.org/advisories/RUSTSEC-2026-0371.html),
[zvariant](https://rustsec.org/advisories/RUSTSEC-2026-0370.html),
[zvariant_derive](https://rustsec.org/advisories/RUSTSEC-2026-0372.html) and
[Tokio](https://rustsec.org/advisories/RUSTSEC-2026-0386.html) records.

The [Socket comment on the initial import](https://github.com/carlos-emr/mycarlos/pull/1#issuecomment-5670042450)
flagged `jsdom@29.0.1`, `data-urls@7.0.0`, and `hyper-util@0.1.20` for possible
obfuscation. These were package-level warnings with confidence 0.90, not a claim
that 90% of the application source was obfuscated or that a package was malicious.

## Removed dependencies

Component tests now run in headless Chromium through Vitest's Playwright
provider, sharing the Playwright version/browser already used by end-to-end
tests. This removes the need for jsdom and its simulated DOM/parsing tree,
including data-urls. All existing component tests are retained. Tests use the app's CSS,
real drag-transfer objects, and accessibility checks with color contrast enabled.

The JavaScript `@tauri-apps/plugin-dialog` package is also removed. Only the
browser preview referenced it, through an unreachable native branch: the app
entry point selects `VaultApp` for native runtimes. The preview now uses browser
APIs only. Native imports/exports continue to use the Rust dialog and filesystem
plugins, which are actively needed for trusted pickers and mobile file access.

Compared with the preceding lockfile, the npm graph has **27 fewer package
entries (330 → 303)**: 36 removed and 9 added. These counts include optional
platform packages, so an individual machine installs fewer. The additions are
the version-matched `@vitest/browser-playwright@4.1.11` provider and its support
packages. Existing retained package versions are unchanged. The removed packages
are absent from both the lockfile's installed-package entries and a fresh
`npm ci`; Vitest's optional peer declaration for jsdom does not install it.

This resolves our dependency exposure to the two npm packages by removal. It
is not a conclusion that either package was malicious or a false positive, nor
a guarantee about how Socket will display historical alerts. No scanner warning
has been suppressed or marked acceptable.

## Retained dependencies

- Rust encryption, key derivation, password-strength checking, zeroization, and
  atomic file writes remain on their existing libraries. Reimplementing them to
  reduce package count would increase custom security-sensitive code.
- Tauri's native dialog/filesystem plugins remain in use. The renderer has no
  direct filesystem capability.
- `@testing-library/react`, `@testing-library/user-event`, and DOM assertions
  remain useful for existing component tests. Axe and its Playwright integration
  serve component and end-to-end accessibility checks respectively.
- SBOM generators, the formatter, compiler, and build tools retain their specific
  development/CI roles.
- Project Fluent formats the same seven checked-in catalogues in the renderer
  and Rust native boundary: exact pins `@fluent/bundle` 0.19.1 (Apache-2.0) and
  `fluent-bundle` 0.16.0 (Apache-2.0 OR MIT). Exact pin `@fluent/syntax` 0.19.0
  (Apache-2.0) is used only by development catalogue validation and tests.
  Catalogue text is bundled and never fetched at runtime. The existing build
  and check commands validate all seven resources, generated TypeScript/Rust
  bindings, rich slots and emergency copy, and run negative validator tests.
  Relative to the #119 parent, existing package versions, npm integrity values
  and Rust checksums stay unchanged; two npm and nine Rust packages are added.
  The Rust additions are:

  | Package | Version | License offered |
  | --- | --- | --- |
  | fluent-bundle | 0.16.0 | Apache-2.0 OR MIT |
  | fluent-langneg | 0.13.1 | Apache-2.0 OR MIT |
  | fluent-syntax | 0.12.0 | Apache-2.0 OR MIT |
  | intl-memoizer | 0.5.3 | Apache-2.0 OR MIT |
  | intl_pluralrules | 7.0.2 | Apache-2.0 OR MIT |
  | self_cell | 1.3.0 | Apache-2.0 OR GPL-2.0-only |
  | type-map | 0.5.1 | MIT OR Apache-2.0 |
  | unic-langid | 0.9.6 | MIT OR Apache-2.0 |
  | unic-langid-impl | 0.9.6 | MIT OR Apache-2.0 |

  `self_cell` can be used under its Apache-2.0 option. OpenCC was an offline
  translation preparation aid only; it is absent from both application graphs.
- `unicode-normalization` (0.1.25, the unicode-rs project, pure Rust) is now a
  direct dependency: passphrases are normalized to NFC before key derivation so
  the same visible passphrase derives the same key whichever composition form a
  keyboard produces. It adds one package to the Rust lockfile (485 → 486); its
  only dependency, `tinyvec`, was already locked.
- `webkit2gtk` (=2.0.2) is now a direct Linux-only dependency, pinned to the version Tauri and Wry
  already use, as `webview2-com` is on Windows: the camera dialog needs WebKitGTK's media-stream
  setting turned on and its permission requests answered (`src-tauri/src/camera_permission.rs`).
  It adds no package to the Rust lockfile.
- RustCrypto `cms` (=0.2.3), `x509-cert` (=0.2.5), `p256` (=0.14.0), `ecdsa` (=0.17.1) and
  `der` (=0.7.10) are direct dependencies, pinned exactly. They are pure Rust and all
  Apache-2.0 OR MIT. They check the signature on PDFs CARLOS signed for a patient
  (`src-tauri/src/signed_pdf.rs`, #55): the CMS SignedData, its certificate and the
  ECDSA P-256 signature, which is what "Verified" rests on. Writing a DER and ECDSA
  parser here instead would add custom security-sensitive code.
  - The CMS/X.509 format stack stays on `der` 0.7, `spki` 0.7 and `const-oid` 0.9.
    P-256 verification moves to `p256` 0.14 / `ecdsa` 0.17 / `elliptic-curve` 0.14,
    whose `crypto-bigint` 0.7.10 satisfies RUSTSEC-2026-0387 (fixed in 0.7.6+).
    The compatible 0.7.6 release is yanked; Cargo selects non-yanked 0.7.10.
  - The previous `p256` 0.13 / `elliptic-curve` 0.13 line requires `crypto-bigint` 0.5,
    so it cannot use the fixed 0.7 line through a lockfile-only update. No patched 0.5
    release is listed by RustSec.
  - `cms` 0.3 is still a pre-release; revisit the CMS/X.509 format stack separately when
    it is stable. That upgrade is not needed to remove the vulnerable EC dependency.
  - They add 22 packages to the Rust lockfile alongside the current PDF dependencies. Two of them, `tls_codec` and
    `tls_codec_derive`, are only locked: they serve `x509-cert`'s optional SCT feature, which
    nothing enables, so they are never built.

## Added for password-protected PDFs (#54)

`lopdf` 0.45.0 (MIT) opens a PDF that a sender locked with a password, so that
an unlocked copy can be stored beside the locked original. It is pinned exactly (`=0.45.0`) because it
parses untrusted input: each update is a reviewed change. Default features are
off, so neither `rayon` threads nor `chrono` come with it.

It runs only in the separate helper process (`src-tauri/src/pdf_unlock.rs`),
never next to the vault keys. Choosing it over `pdf` (whose writing is still
experimental), `qpdf` (a C++ build for each phone platform) and
`pdfium-render` (a native PDFium for each platform) is explained in the #23
design.

The lockfile grows from 486 to 515 packages. They are `lopdf`, `nom`,
`encoding_rs`, `stringprep`, `weezl`, `rangemap`, `simdutf8` and their Unicode
tables, plus newer RustCrypto releases (`aes`, `cbc`, `ecb`, `md-5`, `sha2`,
`digest`, `cipher`, `rand` and their support crates) beside the versions the
vault already uses. The vault's own encryption is unchanged.

Every new package is MIT, Apache-2.0 or BSD-3-Clause (the WHATWG data in
`encoding_rs`), all compatible with AGPL-3.0-or-later. CI's dependency job
(`cargo audit`, the SBOM and the graph check) covers them; the graph check
passes locally.

## Added for the document reader (#48)

`hayro` 0.8.0 draws a page of a PDF as a picture, so that myCarlos can show
stored documents. It is pinned exactly (`=0.8.0`) because it parses untrusted
input, and it runs only in the separate PDF helper (`src-tauri/src/pdf_view.rs`),
as `lopdf` does.

**Where there is unsafe code:**

- `hayro` and `hayro-interpret` forbid unsafe code in their own crates.
- `hayro-syntax`, the PDF parser underneath them, does not.
  - It has an unsafe lifetime extension of its own (`page.rs`).
  - `hayro-interpret` always turns on its `unsafe` feature, so turning off
    `hayro`'s default features cannot avoid it. That feature brings in `flate2`
    with the `zlib-rs` backend, `memchr`, and the SIMD paths of the JBIG2,
    JPEG 2000 and JPEG decoders.
  - `pic-scale`, `moxcms`, `zune-jpeg` and `fearless_simd` use unsafe code
    internally too.
- Turning off `hayro`'s own `simd` feature removes only `pic-scale`'s SIMD
  paths.
- Feature unification also moves the app's whole `flate2` to `zlib-rs`. Before
  this, its only other user, `png` (for the app's own trusted icons), used
  `miniz_oxide`.

This is why the desktop reader parses PDFs only in the helper, never beside the vault
keys. The helper's real sandbox is #63. `image` 0.25 (already present through
`hayro`) writes the page picture as PNG, with only the `png` feature. Before display,
the parent also uses this existing codec to decode and re-encode only RGBA8 page
pixels: at most 4096 pixels per side, 64 MiB of decoded pixel storage and a 64 MiB
decoder allocation limit, checked before decoding. Only the newly encoded picture
is sent to the webview; PDF parsing and the helper's sandbox policy are unchanged.

pdf.js was not chosen. Product decisions forbid rendering an untrusted PDF in
the privileged webview, and running it in a second webview would need CSP and
capability changes. A native PDFium or MuPDF build would add a C or C++ parser
for each platform.

The lockfile grows from 515 to 550 packages: `hayro` and its `hayro-*` parts
(fonts, CMaps, CCITT, JBIG2, JPEG 2000), the Linebender drawing crates
(`vello_cpu`, `vello_common`, `kurbo`, `peniko`, `color`, `fearless_simd`),
font readers (`skrifa`, `read-fonts`, `font-types`), image decoders
(`zune-jpeg`, `moxcms`, `pic-scale`, `pxfm`) and `zlib-rs`.

Every new package is Apache-2.0, MIT, BSD-3-Clause, Zlib or Unlicense, all
compatible with AGPL-3.0-or-later. The graph check passes locally; CI's
`cargo audit` and SBOM jobs cover the rest.

## Added for the PDF helper's sandbox (#63)

Two crates, Linux only, each pinned exactly because the sandbox depends on
what they do: each update is a reviewed change. Both are used only by the
helper's `confine` module (`src-tauri/src/pdf_unlock.rs`), before it reads a
document.

- **`landlock` 0.4.7** (MIT OR Apache-2.0, Rust 1.71). From the Landlock
  project, whose lead also maintains Landlock in the Linux kernel. It builds a
  Landlock ruleset that handles every file and network access right and the
  signal and abstract-socket scopes, with no rule allowing any of them, and
  applies it to the helper. Best-effort: a kernel without Landlock, or with an
  older Landlock, enforces what it has. Its unsafe code is the three Landlock
  system calls and `prctl`. It brings `enumflags2` and `enumflags2_derive`
  0.7.12 (MIT OR Apache-2.0); `libc` and `thiserror` were already locked.
- **`seccompiler` 0.5.0** (Apache-2.0 OR BSD-3-Clause). From rust-vmm, and
  used by Firecracker and Cloud Hypervisor. It compiles the helper's seccomp
  allowlist to a BPF program for x86_64 or aarch64 and installs it. Required:
  without it the helper reads nothing. Its unsafe code is the `prctl` and
  `seccomp` system calls. Its optional `json` feature (`serde`) is off; `libc`
  was already locked.

Hand-written BPF or `libseccomp` were not chosen: the first is easy to get
wrong (argument widths, the architecture check), and the second is a C library
to build and ship. `extrasafe` and `birdcage` wrap the same two kernel features
with more policy than the helper needs.

On Windows the AppContainer uses the `windows` crate already in the tree, with
its `Win32_Security_Isolation` feature turned on. macOS calls `sandbox_init`
from the system library; nothing is added.

The lockfile grows from 550 to 554 packages: `landlock`, `seccompiler`,
`enumflags2` and `enumflags2_derive`. All are MIT, Apache-2.0 or BSD-3-Clause,
compatible with AGPL-3.0-or-later.

## Added for the AI helper's model runtime (#72)

The AI helper's model runs in llama.cpp, built from source and linked into myCarlos. It runs
only in the model helper, a sandboxed mode of the same executable (`src-tauri/src/model_helper.rs`,
started by `local_runner` and `model_runtime`). Windows and Linux only: the dependency is limited
to those targets, so the Android, iOS and macOS builds are unchanged. macOS waits for #211:
llama.cpp needs macOS 10.15, and the app still supports 10.13.

- **`llama-cpp-2` 0.1.160 and `llama-cpp-sys-2` 0.1.160** (MIT OR Apache-2.0), pinned exactly,
  both, because llama.cpp parses the model file: each update is a reviewed change. From the
  utilityai/llama-cpp-rs project (crate commit `0dd5814c`).
  - `llama-cpp-sys-2` vendors **llama.cpp at `d81235049384534c167caea52b85a694f6103d14`**
    (MIT, ggml-org/llama.cpp) in its package. It builds it with CMake and a C++ compiler, and
    generates the C bindings with `bindgen`, which needs libclang at build time (CI installs
    `libclang-dev` on Linux; the Windows and macOS runners have it).
  - Default features are off: no OpenMP (ggml's own threads), and the CPU backend only.
  - On x86_64, `src-tauri/.cargo/config.toml` builds ggml's C/C++ for AVX2, FMA, F16C and BMI2
    through `GGML_*` CMake variables. In debug builds (the evaluation installers) the profile
    gives `llama-cpp-sys-2` opt-level 3 and no debug info, so llama.cpp is a CMake Release
    build there too. The Rust code keeps the baseline. The helper checks the
    processor before any ggml code runs, and CI runs the binary under qemu as a Nehalem.
  - RustSec does not cover C code: ggml and llama.cpp advisories are watched by hand (GitHub
    security advisories of ggml-org/llama.cpp) at each update.
  - Unsafe code: the FFI into llama.cpp, throughout `llama-cpp-2`; the C++ itself.
- **Build only:** `bindgen` 0.72.1 (BSD-3-Clause), `clang-sys` 1.9.1 (Apache-2.0),
  `libloading` 0.8.9 (ISC), `cexpr` 0.6.0, `nom` 7.1.3, `minimal-lexical` 0.2.1,
  `prettyplease` 0.2.37, `itertools` 0.13.0, `shlex` 1.3.0, `cmake` 0.1.58, `jobserver`
  0.1.35 and `find_cuda_helper` 0.2.0 (MIT and/or Apache-2.0). None of them is in the app.
- **In the app, besides the two:** `tracing-attributes` 0.1.31 and `valuable` 0.1.1 (MIT), for
  the `tracing` calls in `llama-cpp-2`. No subscriber is installed, so they record nothing.

`candle` and `mistral.rs` (pure Rust) were not chosen: they are 2-4 times slower for 4-bit
models on a CPU today. A llama.cpp release binary run as a sidecar would add a second
executable to sign and sandbox, and a downloaded binary to pin (RUNTIME-PLAN, option B).

The lockfile grows from 628 to 644 packages, all MIT, Apache-2.0, BSD-3-Clause or ISC, which
are compatible with AGPL-3.0-or-later.

## Added for keeping myCarlos running in the background (#206)

**The tray icon.** Tauri's `tray-icon` feature brings `tray-icon` 0.24.2 (MIT OR Apache-2.0)
and, on Linux only, `libappindicator` and `libappindicator-sys` 0.9.0 (Apache-2.0 OR MIT), which
load the desktop's AppIndicator library at run time. Menus already came with Tauri (`muda`).

**One myCarlos per user, Windows only: #133's transport, not its own.** This draft adds no dependency
for it. A second launch (the Start menu, or "Open with") is handed to the running myCarlos by the
reviewed, vendored and patched `tauri-plugin-single-instance` of #133 (same user, same executable,
bounded framing; see that draft's `vendor/README.md`), which must merge first. This draft only puts
its own rule in that callback: a start from the login entry (`--background`) that finds myCarlos
already running changes nothing on screen, and any other second launch brings the running window
forward (still locked if it was locked). macOS keeps one copy of an app by itself; Linux is not
covered. The lockfile follows #133.

## Native remediation

### Mobile live reload restored

At the user's request, mobile live reload is restored using the original upstream
Tauri 2.11.5 release. The local Tauri source snapshot and proxy-removal patch are
removed. Its reqwest/hyper/hyper-util chain and supporting dependencies return to
the lockfile, restoring the original 485-package Rust graph with only glib patched.
Original locked versions are preserved. The npm dependency cleanup remains intact.

The earlier removal saved 20 packages but disabled Android/iOS live reload and
introduced a Tauri fork to maintain. Fast mobile iteration is the chosen tradeoff
for now. The proxy is used in Tauri's mobile development configuration; packaged
apps continue loading bundled assets. This does not assert that the HTTP packages
are malicious, risk-free, or a false positive, and no Socket alert is suppressed.

All **51 Rust files** in the published hyper-util 0.1.20 crate were previously
compared byte-for-byte with recorded upstream revision
`b23a13e2b7ee73e15ba008cd9b19dcd2d3861957`; they match. Socket's detailed organization
alert view was inaccessible, so the precise detection rationale remains unknown.
The warning may return now that the dependency is restored.

The development CSP permits the selected computer's HMR WebSocket on port 1421,
including physical-device connections. The production CSP remains unchanged. A
browser regression checks a hot update without navigation at a non-localhost
address; CI compiles the mobile development proxy on Android and iOS in addition
to building standalone packages. UI updates are distinct from Rust edits, which
require an automatic rebuild and app relaunch.

### Linux glib fix backported

The pinned local glib 0.18.5 source contains exactly the two-line fix from
[gtk-rs-core PR #1343](https://github.com/gtk-rs/gtk-rs-core/pull/1343) for
[RUSTSEC-2024-0429](https://rustsec.org/advisories/RUSTSEC-2024-0429.html).
The affected iterator now passes an explicitly mutable output pointer. A separate
optimized regression suite covers every affected iterator method; debug-only
testing is insufficient for this optimizer-sensitive defect. The identical suite
against the unpatched published release crashed with SIGSEGV; all five tests pass
with the backport.

A compatible stable upgrade was considered: Tauri 2.11.5 still depends on GTK's
older glib line, while Tauri 3 is an alpha. We chose the narrow backport over
introducing an alpha framework across every platform. Linux remains an evaluation
pending review and device validation; fixing one defect does not approve release.

### Wry patched for the Apple camera and microphone decision (#359)

The pinned local wry 0.55.1 source differs from the crates.io release in three files under
`src/wkwebview/class/`. Upstream grants every `getUserMedia` request on macOS and iOS; the patch
grants only video, alone or with sound, from the main frame of the app's own `tauri://localhost`,
and denies everything else without a prompt, as the Linux and Windows handlers already do. It is
not a security fix for a published advisory; it narrows what the page the app serves may do, so a
page that was somehow loaded cannot turn the microphone on for sound alone. The decision is
a plain function that the app's tests run on every host. The delegate itself is Apple-only code
and is not compiled or run on the Linux build host; it needs the macOS and iOS builds and the device
steps in TESTING.md. WebKit calls the patched method only on macOS 12 and later and iOS 15 and
later; on older systems (the app's iOS minimum is 14.5) WebKit's own default answers, as before the
patch. Carrying the patch to a new Wry is described in the
[native patch notes](src-tauri/vendor/README.md).

### Provenance, audit, and maintenance

[Native patch notes](src-tauri/vendor/README.md) contain the exact deltas, pinned
archive checksums/source revisions, development tradeoff, and retirement criteria.
CI reconstructs the complete glib and wry source snapshots from their checksum-verified releases
plus patches, then checks that Cargo selects the glib backport, the patched wry and upstream Tauri. Licenses are preserved;
package versions are not changed to impersonate upstream fixed releases.

Local source patches can disappear from registry-only advisory scanning. Our
audit helper restores the glib and wry upstream identities in a temporary audit lockfile,
retaining the original glib warning and future advisories for both. It does not change the
real lockfile or ignore an advisory. The source verification and optimized tests
are the evidence for this specific backport, independent of scanner status.

The remaining glib patch adds maintenance responsibility. Retire it once a
compatible stable upstream release provides the same fix. Encryption libraries,
our vault implementation, encrypted format, and native file handling are unchanged.

### Remaining advisory warnings

The [native dependency CI run](https://github.com/carlos-emr/mycarlos/actions/runs/34980156900)
on the patched sources passes the existing audit gate, but is not warning-free.
It reports six unmaintained-package warnings (`proc-macro-error` and five `unic-*`
crates), plus the original glib unsoundness warning retained for upstream tracking.
The glib source fix is verified separately as described above. The unmaintained
packages still need an upstream migration or replacement review before release;
a passing default audit does not establish that every dependency is maintained.

### Tokio I/O safety advisory (RUSTSEC-2026-0386)

Tokio is locked to 1.53.3, the patched release on the existing 1.53 line for
[RUSTSEC-2026-0386](https://rustsec.org/advisories/RUSTSEC-2026-0386.html).
The update preserves the other locked packages, dependency edges and features.
Tauri and its transitive dependencies use Tokio; the application uses Tauri's
async runtime.

The affected `AsyncFd` APIs are Unix-specific. The upstream change deprecates the
old constructors and adds unsafe registration APIs: callers must keep the file
descriptor valid, open and unchanged throughout the registration. Upgrading does
not itself enforce that ownership requirement in callers. Source inspection found
no application `AsyncFd` use; this is not proof of exploitability or its absence.
Other advisory warnings remain visible through the existing native audit command.

### Dalek 3 and HPKE 0.14 (RUSTSEC-2026-0620, 30 November 2026)

[RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620.html) (a scalar multiplication
bug in curve25519-dalek's AVX-512 backend, affecting 1.1.0 to 5.0.0, patched in `>=5.1.0`, no 4.x
backport) is cleared by selection, not by an ignore. `ed25519-dalek` 3.0.0, `x25519-dalek` 3.0.0
and `hpke` 0.14.0, all exact-pinned in `src-tauri/Cargo.toml`, resolve `curve25519-dalek` 5.1.0 (one
copy in the lock). Licences are unchanged (BSD-3-Clause for the dalek crates, MIT OR Apache-2.0 for
`hpke`).

| Package | Before | After | Note |
|---|---|---|---|
| curve25519-dalek | 4.1.3 | 5.1.0 | the patched release; MSRV 1.85, below the pinned toolchain |
| ed25519-dalek | 2.2.0 | 3.0.0 | features now `zeroize` only: the `std` feature no longer exists |
| x25519-dalek | 2.0.1 | 3.0.0 | features now `static_secrets`, `zeroize`: the `alloc` feature no longer exists |
| hpke | 0.13.0 | 0.14.0 | features now `alloc`, `x25519`, `chacha`: no `std` feature; ChaCha20-Poly1305 is behind `chacha`, and `seal`/`open` need `alloc`; defaults stay off, so post-quantum KEMs, the P-256 KEM and AES-GCM are not selected |

The lock also gains `aead` 0.6.1, `chacha20poly1305` 0.11.0, `hkdf` 0.13.0, `poly1305` 0.9.1 and
`universal-hash` 0.6.1 (the RustCrypto 0.11 generation that `hpke` 0.14 uses), and updates `ed25519`
3.0.0 and `fiat-crypto` 0.3.0. It drops `aes` 0.8.4, `aes-gcm`, `ctr`, `ghash`, `polyval`,
`pkcs8` 0.10.2 and `signature` 2.2.0 entirely as versions; `aes` 0.9.3 (used by `lopdf`),
`pkcs8` 0.11.0 and `signature` 3.0.0 were already locked and stay. So the AES-GCM stack that
`hpke` 0.13 carried even though only ChaCha20-Poly1305 is used is gone. `hpke` is pinned at 0.14.0,
the release whose source and tests were read and compiled against here; 0.14.1 (5 September 2026)
only improves zeroization in the KEMs and is a candidate follow-up bump, not a known requirement. The application's own `chacha20poly1305` 0.10, `hkdf` 0.12 and
`rand` 0.8 stay; the dalek crates and `hpke` now use `rand_core` 0.10 beside the 0.6 line, so the
two RNG generations coexist.

Wire and storage formats are unchanged: Ed25519 (RFC 8032), X25519 (RFC 7748) and HPKE (RFC 9180)
are fixed by their specifications, and the app stores seeds and bytes, not library types. The RFC
9180 A.2.1 vector test and the delivery fixtures run unchanged. The only source change is test
code: the test sender's RNG shim in `portal_delivery.rs` and `hpke::setup_sender_with_rng`.

This selection needs no ignore: the audit helper ignores no advisory. Until #594, the audit script
carried a reasoned risk acceptance instead (the affected backend is selected only on nightly or by
a backend flag, and this build uses stable with neither). This change removes that ignore
(`IGNORED_ADVISORIES` in `scripts/audit-native-dependencies.py`) and its "Reviewed advisory:
RUSTSEC-2026-0620" entry, as that entry said to do when the dalek 3 line was adopted. Source metadata and lock resolution are not a build or an advisory clearance:
the native audit job and the platform builds are what establish it.

### ECDSA 0.17.1 (RUSTSEC-2026-0675, 14 December 2026)

[RUSTSEC-2026-0675](https://rustsec.org/advisories/RUSTSEC-2026-0675.html), dated 9 December 2026:
P-521 prehash signing in `ecdsa` 0.17.0 reuses the RFC 6979 nonce and discloses the private key. Severity 7.4
(high); patched in `>=0.17.1`. It is cleared by upgrading, not by an ignore.

| Package | Before | After | Note |
|---|---|---|---|
| ecdsa | 0.17.0 | 0.17.1 | the patched release, exact-pinned in `src-tauri/Cargo.toml`; licence unchanged (Apache-2.0 OR MIT) |

`p256` stays at 0.14.0: it requires `ecdsa` `^0.17`, so 0.17.1 serves both the direct dependency and `p256`.
The lock changes only the `ecdsa` version and checksum: its dependencies are the same, and no package is added
or removed.

The vulnerable path was not reachable. P-256 is the only ECDSA curve in use: no `p384` or `p521` crate is in
the lock. The app only verifies P-256 signatures (`signed_pdf.rs`, `clinic_key_proofs.rs`,
`portal_delivery.rs`); it signs with ECDSA only in tests, also on P-256. The P-384 key in
`clinic_key_proofs.rs` is test data showing that such a key is refused. The upgrade is still the fix: the
audit helper ignores no advisory.

### Previous removal validation (historical)

All seven jobs passed in the linked run for code commit `c5f682b`: Windows, macOS,
Linux, Android, iOS simulator, browser tests, and dependency/SBOM checks. Windows
passed 59 native tests and Linux passed 62 (four subprocess helpers are ignored in
the main run and invoked by their parent tests); Linux also passed all five optimized
backport regressions. Windows installation and the GUI subsystem check passed.
This run predates restoration of mobile live reload and is historical evidence.
The restoration triggers fresh checks, including both mobile development builds.
Device testing and release review remain separate gates.

## Draft iPhone PDF preview

`src-tauri/ios-pdf` is a first-party Tauri mobile plugin; it adds no third-party PDF engine
or new registry packages. It uses Apple's `WKWebView.load(Data, mimeType:...)`, a separate
configuration without Tauri scripts/message handlers, JavaScript disabled and a nonpersistent
data store. The app writes no plaintext temporary file. Input is limited to 10 MiB (half of
Android's, until the memory is measured on a device) before export and again in Swift; URLs, new windows, downloads and external context-menu actions
are refused. Cancellation is checked in both Rust and the native presentation queue.

This is a different boundary from the desktop helper: WebKit controls PDF implementation
and process placement. No desktop-equivalent parser sandbox or process isolation is claimed.
Mac/iOS compilation, lifecycle, rendering and accessibility checks remain draft gates.
API references: [Tauri mobile plugins](https://v2.tauri.app/develop/plugins/develop-mobile/),
[Apple WKWebView](https://developer.apple.com/documentation/webkit/wkwebview),
[nonpersistent data store](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/nonpersistent()).

## Current signed-PDF digest and import analysis (#101)

The pinned RustCrypto versions remain unchanged. CMS signed attributes are decoded as
strict DER `Any`/`SET OF` values, preserving their exact encoded bytes, so the agreed UUID
OID `2.25.132515939282652475535231260060469025505` does not pass through const-oid 0.9's
`u32` arc conversion. OID values must be minimally encoded and terminated; duplicate OIDs,
multiple values and a manifest digest other than one 32-byte OCTET STRING fail closed.
ECDSA verifies the original signed-attribute values under the SET tag; no attribute is
substituted or dropped. The digest is SHA-256 of the exact extracted manifest bytes.

The existing confined PDF helper has a bounded two-stage protocol. A conservative range
preflight supplies no manifest and uses no PDF password. Main authenticates CMS and a
trusted pin before the second stage can parse full PDF structure and decrypt/extract the
matching AF/Data + EmbeddedFiles attachment. Existing lopdf is reused only in that helper.
Input is capped at 100 MiB, output at 128 KiB, the manifest at 16 KiB and decompressed
object streams at 16 MiB; existing helper time/memory/confinement limits still apply.

The import pipeline captures its already authenticated object-verification read within
the same input cap. It preserves the original object and returns optional ephemeral
unverified diagnostics, without raw manifest/name/date-of-birth/key data. No authenticated
clinic links exist in the app yet: production supplies no pins and cannot grant Verified.
FAKE fixture pins are test inputs only. No new network access or vault format is introduced.

The embedded v1 producer contract permits explicit null for clinic/recipient IDs and
unknown descriptive metadata (CARLOS `DocumentManifest` Javadoc, lines 35–54). The Rust
reader accepts those null values but still requires every member; unknown members, missing
members and wrong value types fail closed. Neither an absent clinic claim nor an absent
recipient can become Verified. This changes no outer portal delivery schema or vault format.

## Future native linking dependency selection (#55)

(Superseded on 30 November 2026: both are now 3.0.0, see "Dalek 3 and HPKE 0.14"; the next
sentences describe the 2.x selection.) This separate evaluation branch selects exact
`ed25519-dalek` 2.2.0 and `x25519-dalek` 2.0.1 (BSD-3-Clause). Their 2.x APIs share the existing
rand_core 0.6 / rand 0.8 and SHA-256 0.10 lines. Signing uses a seed-derived public key;
`hazmat`, legacy compatibility and batch verification are not enabled. Zeroize
is explicit on both libraries. RustSec RUSTSEC-2022-0093 is fixed from Ed25519
2.0; this selection does not assert the dependency graph has no other advisories.

The optional network feature selects `reqwest` 0.13.5 (MIT OR Apache-2.0),
default features off and rustls-no-provider only. Its async exchange is cancelled
by dropping the send/body future after a native session change. The upstream
patch also fixes a blocking timeout panic used by other consumers. It shares Tauri's existing reqwest 0.13 line
but adds a production TLS graph when explicitly enabled. The already locked
Tokio runtime is a direct optional dependency for the cancellation timer/select. `rustls` 0.23.46
(Apache-2.0 OR ISC OR MIT) selects ring/std/TLS1.2; no aws-lc build or HTTP/3,
compression, cookies, HTTP/2 or system-proxy feature is requested. The explicit
crypto provider avoids process-global provider installation.
`rustls-platform-verifier` 0.7.1 (MIT OR Apache-2.0) uses the platform trust
services and requires a JNI 0.22 integration on Android. Its fixes to Android CRL
fetching, disabled trust anchors and Windows hostname verification take priority
over retaining the existing JNI 0.21 line.
On Android the Kotlin verifier component (`org.rustls:rustls-platform-verifier`, fetched from the
crate authors' Maven archive at a named commit, its bytes checked by Gradle dependency verification)
and the native initialisation are wired by the `tauri-plugin-android-trust` crate, which hands the
application context to the verifier once. The portal client opens on Android only once that has
succeeded (`portal_client::available()`), and builds no client before it has; the platform verifier
panics if asked without it. The emulator test, not a host test, is what proves a handshake there:
see TESTING.md, "Linking a clinic on Android".

The resolved graph, licenses and feature unification require independent review
before compiling this feature. No HPKE implementation or delivery-v2 dependency
is introduced by the initial linking slice. Primary selection sources:
- https://docs.rs/crate/ed25519-dalek/2.2.0
- https://docs.rs/crate/ed25519-dalek/2.2.0/source/LICENSE
- https://docs.rs/crate/x25519-dalek/2.0.1/features
- https://rustsec.org/advisories/RUSTSEC-2022-0093.html
- https://github.com/seanmonstar/reqwest/releases/tag/v0.13.5
- https://crates.io/crates/rustls/0.23.46
- https://github.com/rustls/rustls-platform-verifier/releases/tag/v/0.7.1

Resolved source-only graph review: 576 packages on the integrated baseline,
602 now (27 additions, one old reqwest entry removed; 26 net). The inherited
Tauri edges also enable reqwest JSON/stream; default application features remain
empty and do not enable TLS. With portal-linking, only rustls-no-provider/TLS
are added to that reqwest edge. ring is 0.17.14 (Apache-2.0 AND ISC); other new
licenses are BSD-3-Clause, MIT/Apache-2.0, ISC and the bundled root data's
CDLA-Permissive-2.0. Source metadata/lock resolution is not a build or advisory
scan. No independent final dependency approval or feature build has passed yet.

### Gated native pickup and first-device approval (26 October 2026)

(Superseded on 30 November 2026: `hpke` is now 0.14.0 with `alloc,x25519,chacha`, see "Dalek 3
and HPKE 0.14"; the rest of this paragraph describes 0.13.0.)
The `portal-linking` feature now also selects pinned `hpke = 0.13.0`
(MIT OR Apache-2.0), with defaults disabled and only `std,x25519`. The frozen
suite is DHKEM(X25519, HKDF-SHA256), HKDF-SHA256, ChaCha20-Poly1305, base mode,
sequence zero. Curve operations and HPKE composition use the upstream library;
there is no custom curve or HPKE implementation. Its optional P256 KEM is OFF,
so it does not restore the older P256/crypto-bigint stack removed in #122.

The resolved additions are hpke 0.13.0, aes 0.8.4, aes-gcm 0.10.3, ctr 0.9.2,
ghash 0.5.1 and polyval 0.6.2. AES-GCM is a nonoptional upstream dependency even
though this application selects ChaCha20-Poly1305 only. Existing X25519, SHA256,
HKDF, HMAC, ChaCha20Poly1305 and zeroize lines are reused. HPKE private keys,
shared secrets, AEAD keys/nonces and exporter secrets zeroize on drop; opened
plaintext is held in `Zeroizing` buffers. The upstream crate reports a review
of its earlier 0.8 implementation, not a paid audit of this pinned version.

Primary source: https://github.com/rozbb/rust-hpke/tree/v0.13.0
and https://docs.rs/crate/hpke/0.13.0/source/Cargo.toml.orig .
Unchanged shared M0 package vectors and RFC 9180 A.2.1 sequence zero have passed
on Linux. Actual Java-produced PAdES package opening and retained receipt
verification have also passed with explicit FAKE test trust. This is neither
an independent dependency approval nor Windows/native portal enablement.

### Linking dependencies in every build (4 November 2026)

The `portal-linking`, `document-notifications` and `document-automatic-checks`
Cargo features are gone. `reqwest`, `rustls`, `rustls-platform-verifier`,
`tokio` and `hpke` are normal dependencies with the same versions and features,
so `Cargo.lock` is unchanged; every build, Android and iOS included, now
compiles them, and `ring` 0.17.14 with them. The Windows notice APIs
(`Data_Xml_Dom`, `UI_Notifications`, `Win32_System_WinRT`) moved into the
`windows` dependency's own feature list. Android still does not call the
platform verifier (see SECURITY_OPERATIONS.md).

The optional Android push build pins Gradle dependency
`com.google.firebase:firebase-messaging:26.0.1`. Its manifest disables Firebase
Messaging auto-init and Analytics collection. The normal APK excludes the SDK.
The synthetic push test APK also removes the Firebase initialization provider.
In a live deployment Google would receive an installation's registration token,
delivery timing, the fixed generic notice, and an opaque reconciliation token.

## Added for screen-reader tests (28 October 2026)

`@guidepup/virtual-screen-reader` **0.33.0** (MIT), a dev dependency only, pinned
exactly. Published 20 September 2026, more than two weeks before it was added.
It reads a rendered component as a screen reader would, in order, with roles,
states, descriptions and polite/assertive live-region announcements, so the
component tests in `src/native/screenReader.test.tsx` can check what is heard. It
runs in the Vitest browser tests (headless Chromium) on the real DOM, and does
not bring back jsdom.

The lockfile gains three entries, all MIT:
- `@guidepup/virtual-screen-reader` 0.33.0;
- its own nested `dom-accessibility-api` 0.7.1 (published 27 November 2025); the
  copies already in the tree (0.5.x for Testing Library, 0.6.3 under jest-dom)
  are unchanged;
- `html-aria` 0.5.3 (published 27 July 2025).

Its other dependencies, `@testing-library/dom` and `@testing-library/user-event`,
were already in the tree, at the same versions. Because `@testing-library/dom`
is now a direct dependency of the new package, not only a peer, npm drops the
`"peer": true` marker from it and its existing dependencies (nine entries after
the 11 November merge with main, where `@babel/helper-validator-identifier` is
already a normal entry); their versions and sources did not change.
npm also re-sorted `package.json`'s dependency lists alphabetically on save,
which moved the two `@fluent/*` entries; no version changed. Installed with
`npm install --save-dev --save-exact` under Node 22.14 (the
project's minimum for its native bundler binding), then checked with `npm ci`.
Nothing ships in the app.

## Added for scanning the portal's link QR code (#639, 1 December 2026)

A phone can fill the Connect form from the QR code on the patient portal's Link myCarlos page. **The reason for
the split below: no Google in the regular Android build.** Tauri's own barcode-scanner plugin reads QR codes on
Android through `com.google.android.gms:play-services-mlkit-barcode-scanning:18.1.0`, that is, Google Play
services' ML Kit module (plus CameraX). That would put Play services into every Android build and make
scanning impossible on phones without it. The owner chose (1 December): the official plugin on iPhone only, and on
Android a small first-party scanner on CameraX and ZXing, both bundled and offline. The regular Android build
still has no Play services (Firebase push stays the optional, off-by-default profile above).

**Android: `src-tauri/android-scanner` (first-party, path crate `tauri-plugin-android-scanner`).** Rust side:
`tauri` and `serde`, both already in `Cargo.lock`; no new third-party crate. Kotlin side, new Gradle
dependencies:

- **`com.google.zxing:core` 3.5.4** (Apache-2.0; the POM's own licence header says Apache-2.0, the parent POM that
  would carry the `<licenses>` block was not read). Published 11 November 2025, more than two weeks before it was
  added; 3.5.3 (31 January 2024) is the version before it. A plain Java library: no network access, no
  model download, no native code. The ZXing project lists no published security advisory and a search of OSV for
  `com.google.zxing` returned nothing; that is a negative search, not an audit. The group id is ZXing's, not a
  Google service.
- **AndroidX CameraX 1.5.1** (`camera-core`, `camera-camera2`, `camera-lifecycle`, `camera-view`; Apache-2.0).
  `camera-core`'s POM also names a BSD licence for libyuv (its native image conversion): the notice for it has
  to ship with CameraX. This is the version Tauri's own barcode plugin builds against with `compileSdk` 36. The
  newest stable is 1.7.0 (18 November 2026), which is under two weeks old and so not taken; 1.6.2 (26 August
  2026) is newer than 1.5.1 and is a one-line change once the build has been tried on a phone. CameraX talks to
  the phone's own camera stack; it is not Google Play services. Its transitive androidx and Kotlin libraries
  (core, lifecycle, annotation, concurrent-futures, tracing, exifinterface, kotlinx-coroutines, jspecify,
  listenablefuture, auto-value annotations) are Apache-2.0 and mostly already in the app through Tauri's own
  Android project.
- `androidx.core:core-ktx` 1.9.0 and `androidx.appcompat:appcompat` 1.6.0: the same two versions Tauri's own
  plugins build against.

What the code does with the camera: it opens only from the patient's tap, asks for the CAMERA permission at that
moment (never at install; a refusal leaves typing working), shows its own full-screen window, reads each frame
for a QR code only and drops it (nothing is saved, shown again or sent), releases the camera when the window
closes or the app goes to the background, and returns only the text of the first code to the app, where native
code checks it (`portal_link::qr`) before anything is filled in. The manifest adds `CAMERA` and
`uses-feature camera.any` with `required="false"`. The app already declares CAMERA for its photo features
(`configure-android-security.mjs`), so the merged manifest does not change.

**iPhone: `tauri-plugin-barcode-scanner`** (Apache-2.0 OR MIT, from tauri-apps/plugins-workspace; the npm
package `@tauri-apps/plugin-barcode-scanner` is MIT OR Apache-2.0). On iOS it uses AVFoundation's
`AVCaptureMetadataOutput`, which runs on the device, with no third-party package; the Swift sources import
`AVFoundation`, `UIKit`, `WebKit` and Tauri's own package. Its Rust crate is compiled only for mobile
(`#![cfg(mobile)]`) and has no Rust-side scan call, so the page drives it. The iOS usage text
(`NSCameraUsageDescription`) is localized in all seven languages; since #422 it names only Take photo and Record
video, so adding the iPhone scanner means adding `"ios"` to `QR_SCAN_PLATFORMS` (`src/native/photo.ts`), and
`npm run check:purpose-strings` then fails until the prompt names Scan the QR code too. **Not yet added to this repository:** the
crate and the npm package are not in `Cargo.lock` or `package-lock.json` yet. The release on the plugins
workspace's `v2` branch needs `tauri` 2.13 and Rust 1.94; this repository has `tauri` 2.11.5 and Rust 1.98, so
the crate release that matches 2.11 has to be found and checked on crates.io before it is added
(licence, publication date at least two weeks, `cargo audit`, `cargo deny`, the SBOM and the notices).

**Notices.** Third-party notices for ZXing and CameraX (including libyuv's BSD licence) are added to
`scripts/notices/extra-components.json` and `src/native/notices/third-party-notices.json` is regenerated, in the
commit that follows the first CI run that produces the CycloneDX inventories: `cargo-cyclonedx` is not installed on
the machines that wrote this change, so the generator cannot be run there.

## Added for the microphone test's speaker on a Mac (#636 follow-up)

**`cpal` 0.18.2 (Apache-2.0), macOS only.** `[target.'cfg(target_os = "macos")'.dependencies] cpal =
{ version = "=0.18.2", default-features = false }`: no JACK and no ASIO feature. It lists the Mac's
output devices and plays the microphone test's clip once on the chosen one
(`src-tauri/src/audio_output.rs`). Every other platform compiles the module's stub, so nothing is
added to the Linux, Windows or Android build, and the Linux jobs need no ALSA headers.

Its macOS dependencies, all with a permissive licence: `coreaudio-rs` 0.14.2 (MIT or Apache-2.0),
`mach2` 0.6.0 (BSD-2-Clause, MIT or Apache-2.0), `dasp_sample` 0.11.0 and `num-derive` 0.4.2 (MIT or
Apache-2.0), and the `objc2-audio-toolbox`, `objc2-avf-audio`, `objc2-core-audio` and
`objc2-core-audio-types` 0.3.2 crates (Zlib, Apache-2.0 or MIT). `objc2-core-foundation` and
`objc2-foundation` were already in the tree.

**What the lockfile records.** `Cargo.lock` is for every target, so it also lists cpal's own
dependencies for other platforms (`alsa` 0.11.0 and `alsa-sys` 0.4.0 for Linux, `ndk-context` 0.1.1 for
Android, and `windows` 0.62.2 with `windows-collections`, `-future`, `-numerics` and `-threading` for
Windows). No build of those platforms compiles them; they are in the lock and in the notices only
because cpal names them. 17 packages are new in the lock in all.

**Checks.** The macOS backend was type-checked and clippy-checked against the real cpal 0.18.2 API for
`aarch64-apple-darwin` from Linux; macOS CI builds the whole app. `third-party-notices.json` is
regenerated (`npm run notices:generate`, 699 components, `notices:check` passes). `cargo audit` was **not**
run for this addition (the tool is not installed in this environment, and the workflow runs it only on the
`glib-variant` lock), so no advisory check of the new packages has been made: please run it, or add the
lock to that step. The module reads and writes nothing outside memory and the sound device: the clip
arrives as a command argument and is dropped when played.
