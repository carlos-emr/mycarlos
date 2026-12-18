# Licence

- **Covers:** myCarlos's licence, where it is stated, and the additional permission for app stores.
- **For:** contributors, the publisher and reviewers.
- **Source of truth:** `LICENSE` and `LICENSE_APP_STORE_PERMISSION.md`; where this page and they differ, they win.
- **Last verified** against `main` at `ae510ce8`, 15 December 2026: the declarations in the table below, links and file paths.

myCarlos is licensed under the **GNU Affero General Public License, version 3 or (at your option)
any later version** (`AGPL-3.0-or-later`): the licence whose text this repository's `LICENSE` file
held from its first commit. Its copyright holder is to grant one additional permission under the
licence's section 7, for app stores: see [below](#app-stores-the-additional-permission).

Copyright holder: [NONPROFIT NAME PENDING], a nonprofit being set up to hold myCarlos's copyright. myCarlos was
written under contract; its author does not hold the copyright.

| Where | What it says |
| --- | --- |
| [LICENSE](LICENSE) | The text of the GNU Affero General Public License, version 3: the same text as in this repository's first commit |
| [LICENSE_APP_STORE_PERMISSION.md](LICENSE_APP_STORE_PERMISSION.md) | The additional permission for app stores (section 7) |
| `src-tauri/Cargo.toml`, the platform crates `src-tauri/android-pdf`, `android-scanner`, `android-trust`, `ios-audio-route`, `ios-pdf` and `ios-push`, and `security-tests/glib-variant/Cargo.toml` | `license = "AGPL-3.0-or-later"` |
| `package.json` | `"license": "AGPL-3.0-or-later"` |
| [README.md](README.md#licence), [CONTRIBUTING.md](CONTRIBUTING.md#licence) | The same licence and permission, in brief |
| In the app: **Settings > Preferences > About > Open-source notices** | myCarlos's own licence and its full text, with where to get the source |
| [UPSTREAM_NOTICE.md](UPSTREAM_NOTICE.md) | The CARLOS repository's project-wide notice, retained |

Source files carry no licence headers; these declarations cover them. The vendored crates under
`src-tauri/vendor/` keep their upstream licences. There is no `COPYING` file and no store listing
text in this repository yet.

The SPDX identifiers above stay `AGPL-3.0-or-later`: SPDX has no identifier for this permission,
and recipients may remove it (section 7), so the licence those fields name is still the right one.

The AGPL is the GPL, version 3, with one duty more (its section 13): whoever runs a modified
version for users who reach it over a network must offer those users its source. The app itself
runs on the patient's device, so this matters mainly for any server part built later. A server
written as a separate program is under the licence its authors choose: talking to the app over a
network does not by itself make it part of myCarlos. One that contains myCarlos code, or is
combined with it in another way (linked to it, for example), is a different case, to be checked
against the licence's terms when it arises. Sharing with CARLOS now goes one way: myCarlos code
can go into CARLOS under CARLOS's own licence only if its author offers it under that licence as
well.

## The libraries the apps are built with

The app lists every shipped library with its licence and licence text under **Settings > Preferences > About > Open-source notices**, with myCarlos's own licence and where to get its source. The list is generated from the locked SBOMs and checked against them; see [NOTICES.md](NOTICES.md).

Some libraries that Tauri brings in carry the terms of the Apache License 2.0 with no alternative
that GPL version 2 would accept: `tao` (its window layer), under Apache-2.0 alone, in every build; `dpi`, which
declares "Apache-2.0 AND MIT", so that both sets of terms apply, in every build; and
`sync_wrapper`, under Apache-2.0 alone, in the Android and iOS builds. In the Free Software
Foundation's view, Apache-2.0 is compatible with version 3 of the GPL and of the AGPL, and not with
version 2 of the GPL, so the built apps can be passed on under the AGPL, version 3. Under GPL
version 2 alone they could not.

The other dependencies that were checked are under permissive licences (MIT, Apache-2.0 offered
with MIT, BSD, 0BSD, ISC, Zlib, Unicode, CC0, Unlicense) or the Mozilla Public License 2.0, which
can be combined with the AGPL. This was taken from the licences the packages declare, for the
packages the supported builds use. It does not cover the platforms' own webviews and system
libraries, nor tools used only to build (such as `target-lexicon`, under Apache-2.0 with the LLVM
exception), and it has to be checked again when dependencies change. The licences stay recorded in
the packages and in the generated SBOMs; see [DEPENDENCY_REVIEW.md](DEPENDENCY_REVIEW.md).

The Windows and Linux builds also contain llama.cpp and ggml (MIT, "The ggml authors"), built from
source by `llama-cpp-sys-2` for the AI helper's model helper (#72). Their MIT notice must go with
those builds, as the other MIT libraries' do. The AI model a patient adds is not part of myCarlos;
its own licence and any notice it requires are shown with the accepted-model list (the install
step, D201).

## Code from CARLOS

The application was written in the CARLOS repository by Ben Heerema, under contract, and was
relicensed on 2026-09-29, and declared there `GPL-2.0-or-later`. Copies already published under that licence
(in CARLOS, and in this repository before this change) remain available under it. Code by anyone else is not known to be in it, but it has not
been checked line by line. Any that is would keep its own terms: under GPL-2.0-or-later it can be
taken under version 3 and combined with the AGPL, which section 13 of the AGPL and of GPL version 3
allow, and would carry the GPL version 3 text; under GPL version 2 alone it could not be. This is part of the review below.

## The app icon (the CARLOS logo)

The app icon on every platform is the CARLOS EMR project's logo (the "birdman"), used here with the
CARLOS project's permission. It is the project's mark and is **not covered by the code's open
licence**: the AGPL does not grant any right to it. Anyone who forks or redistributes myCarlos under
another name replaces it (the files are listed in [src-tauri/icons/source/README.md](src-tauri/icons/source/README.md):
`src-tauri/icons/`, including `android/` and `ios/`, and the copy kept under `source/`). Its origin is the
CARLOS GitHub organisation's picture, 460 px (`src-tauri/icons/source/carlos-logo-460.jpg`).
The same picture is bundled for the screens as `src/brand/carlos-logo.jpg` (the unlock screen and the title bar), under the same terms: a fork replaces it too.

## App stores: the additional permission

App stores' terms add restrictions on what a person who installs an app may do with it (how many
devices, copying, passing it on). The Free Software Foundation regards such terms as further
restrictions that version 3 of the GPL and AGPL do not allow (their sections 10 and 12), and apps
under these licences have been withdrawn from Apple's App Store over this. A copyright holder can
grant an additional permission under section 7 that allows it.

**The permission.** The copyright holder of myCarlos, [NONPROFIT NAME PENDING], is to grant one, in
[LICENSE_APP_STORE_PERMISSION.md](LICENSE_APP_STORE_PERMISSION.md): executable versions may be
conveyed through the Apple App Store, Google Play, the Microsoft Store or another store even where
its terms add such restrictions, as long as everything else the AGPL requires is done; above all,
the complete source stays available to everyone under the AGPL alone.

**The model it follows.** Signal's, the best known. On 13 June 2016 Open Whisper Systems added an
additional permission for the Apple App Store to its GPLv3 library `libsignal-protocol-c`
("License update", https://signal.org/blog/license-update/); it is recorded in ScanCode's licence
database as `signal-gpl-3.0-exception`
(https://scancode-licensedb.aboutcode.org/signal-gpl-3.0-exception.LICENSE). Its text in full:

> Additional Permissions For Submission to Apple App Store: Provided that you are otherwise in
> compliance with the GPLv3 for each covered work you convey (including without limitation making
> the Corresponding Source available in compliance with Section 6 of the GPLv3), Open Whisper
> Systems also grants you the additional permission to convey through the Apple App Store
> non-source executable versions of the Program as incorporated into each applicable covered work
> as Executable Versions only under the Mozilla Public License version 2.0
> (https://www.mozilla.org/en-US/MPL/2.0/).

myCarlos keeps its condition (full compliance otherwise, the Corresponding Source above all) and
its grant (non-source executable versions, as incorporated into each covered work), and changes
three things:

- it names the AGPL, and its section 13 source offer where that applies;
- it covers Google Play, the Microsoft Store and other stores, not only Apple's;
- it does not move the store copies to the Mozilla Public License. It permits the store's own
  restrictions instead, naming the sections (10 and 12) they would otherwise breach, so the store
  copy stays under the AGPL.

Mosh's `COPYING.iOS` (for example https://sources.debian.org/src/mosh/1.2.4a-1/COPYING.iOS) takes a different route: its copyright
holders say they will not pursue a violation that arises only from the App Store's terms. That is a
promise not to enforce rather than a licence term, so myCarlos follows Signal's form.

**Who can grant it.** Only the holders of the copyright in the code it covers. Ben Heerema wrote
the application, in the CARLOS repository and then here, under contract; its copyright is to be
held by [NONPROFIT NAME PENDING], a nonprofit still being formed, and the permission takes effect only when the
nonprofit holds it and is named. Whether that needs a written assignment, or the contract already
provides for it, is for a lawyer to confirm. The only commit
in this repository by another person is the repository's initial commit, by Michael Yingbull (the
`LICENSE` text and two lines of `README.md`). Git also names two other authors, neither of them a
person or a third party:

- "Claude": 27 commits (26 and 27 November 2026) were made with Claude Code, an AI coding tool,
  working at Ben Heerema's direction in his own sessions, as part of the contracted work. To the
  extent they are protected by copyright, they are part of that work, as is the rest of the code
  written with that tool's help.
- "GitHub": only as the committer, never the author, of merges made on GitHub's website.

Code by anyone else is not known to be in it (see [Code from CARLOS](#code-from-carlos)); any that
is found is not covered until its author grants the same permission. Each outside contribution
adds a holder, so contributions are accepted only under the AGPL together with this permission
([CONTRIBUTING.md](CONTRIBUTING.md#licence)). The third-party libraries are under their own
licences (above); none of those that ship is GPL-family, and `npm run notices:check` refuses one
that is ([NOTICES.md](NOTICES.md#what-fails-the-build)). That check is not yet run by CI.

**Still to do before a store release.** A lawyer should read the permission's wording. Each store's
terms at the time of release should be checked against it, and each release must keep its source
offer: the app's "Get the source code" entry and the source address for that version.

## History

- The application was developed in the CARLOS repository and declared `GPL-2.0-or-later`; see
  [docs/STATUS.md](docs/STATUS.md#where-this-repository-came-from-the-former-handoffmd) for the source revision and the original contribution history. It
  moved here with that declaration, and the GPL version 2 text in a `COPYING` file.
- This repository started with a `LICENSE` file holding the AGPL version 3 text. Until this change
  the application was not declared to be under it.
- The application was relicensed `AGPL-3.0-or-later` on 2026-09-29. `LICENSE` holds the
  same text as at the start, and `COPYING`, which held the GPL version 2 text for the earlier
  declaration, is gone.
- On 2026-12-15 the additional permission for app stores was drafted
  (`LICENSE_APP_STORE_PERMISSION.md`, issue #24). It takes effect when the nonprofit that is to
  hold the copyright exists, holds it, and is named there.

This file records what the project declares. It is not legal advice.

## Anonymizer gazetteers (src/deidentify/gazetteers)

Contains information licensed under the Open Government Licence – Canada (https://open.canada.ca/en/open-government-licence-canada): Statistics Canada, Open Database of Healthcare Facilities, version 1.1; and Statistics Canada, Standard Geographical Classification (SGC) 2021. The names were tidied and filtered for use as an on-device list; Statistics Canada does not endorse this product.

### Given names and surnames (given-names-en, -fr, -pl, -es and surnames-zh)

Built by `scripts/build-given-names.py` from the sources pinned, with their SHA-256 and licences, in `scripts/given-names-sources.json`. The lists only gate one rule of the on-device anonymizer (a header such as "Home-care plan for Avery Example" is a person when its first word is a known given name; for Chinese, when it starts with a known surname). They hold lower-case names, no counts and no person's data. The names were tidied and cut to the commonest (98 % of the births or people counted) for use as an on-device list; none of the publishers endorses this product.

- **English:** Contains information licensed under the Open Government Licence – Ontario (https://www.ontario.ca/page/open-government-licence-ontario): Ontario top baby names (male) and (female), Government of Ontario. The US Social Security Administration's "Baby Names from Social Security Card Applications – National Data" is a US federal government work, not protected by copyright (17 U.S.C. §105); it is added to this list only when its row appears in the file's `sources` (a person downloads the file; the SSA site refuses scripts).
- **French:** Insee, "Fichier des prénoms" (births in France to 2022), reused under the Licence Ouverte 2.0 (Etalab, https://www.etalab.gouv.fr/licence-ouverte-open-licence/); and Retraite Québec, "Banque de prénoms – Filles" and "– Garçons" (Données Québec), reused under the Creative Commons Attribution 4.0 licence (https://creativecommons.org/licenses/by/4.0/); the data were tidied and cut, not endorsed by Insee or Retraite Québec.
- **Polish:** "Lista imion występujących w rejestrze PESEL" (first names, as at 20 January 2026), Ministry of Digital Affairs, dane.gov.pl, released under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/); no attribution is required.
- **Chinese:** the Ministry of the Interior of Taiwan's "姓氏排名與人數按三階段年齡分" (data.gov.tw dataset 126774), released under the Government Open Data License, version 1 (https://data.gov.tw/license), the commonest surnames only; and the Hundred Family Surnames (百家姓), a Song-dynasty text in the public domain, in the project's own transcription (`scripts/hundred-family-surnames.txt`).

- **Spanish:** "Nombres de personas físicas", Registro Nacional de las Personas (RENAPER), Argentina, datos.gob.ar, reused under the Creative Commons Attribution 4.0 licence (https://creativecommons.org/licenses/by/4.0/), tidied and cut (not endorsed by RENAPER); and "Elaboración propia con datos extraídos del sitio web del INE: www.ine.es" (Estadística del Padrón Continuo, 1 January 2022, names held by 20 or more people), reused under the INE legal notice (https://ine.es/dyngs/AYU/en/index.htm?cid=125) with the source cited; INE does not take part in, sponsor or support this reuse.

Brazilian Portuguese has no list yet: no source with a clear licence has been approved for it. (Portuguese names that also appear in the other lists, such as Maria, Pedro or Ana, are matched through them.)
