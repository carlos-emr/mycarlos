# Licence

- **Covers:** myCarlos's licence, where it is stated, and the app-store terms still to settle.
- **For:** contributors, the publisher and reviewers.
- **Source of truth:** `LICENSE`; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: links, file paths and commands.

myCarlos is licensed under the **GNU Affero General Public License, version 3 or (at your option)
any later version** (`AGPL-3.0-or-later`): the licence whose text this repository's `LICENSE` file
held from its first commit.

| Where | What it says |
| --- | --- |
| [LICENSE](LICENSE) | The text of the GNU Affero General Public License, version 3: the same text as in this repository's first commit |
| `src-tauri/Cargo.toml`, `security-tests/glib-variant/Cargo.toml` | `license = "AGPL-3.0-or-later"` |
| `package.json` | `"license": "AGPL-3.0-or-later"` |
| [UPSTREAM_NOTICE.md](UPSTREAM_NOTICE.md) | The CARLOS repository's project-wide notice, retained |

Source files carry no licence headers; these declarations cover them.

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

The application was written in the CARLOS repository by its author, Ben Heerema, who relicensed it
on 2026-09-29, and declared there `GPL-2.0-or-later`. Copies already published under that licence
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

## Open: app stores

Whether an AGPL or GPL app may be distributed through Apple's App Store is **not settled**. The
store's terms add restrictions that the Free Software Foundation regards as incompatible with
version 3 of these licences, and apps under them have been withdrawn from it over this. The
copyright holders can grant an additional permission for store distribution, which takes the
agreement of every one of them, those of any code that came from CARLOS included, and of every
later contributor. While the author is the only known holder, it is theirs alone to grant; each
outside contribution adds a holder.
**This needs a lawyer's view before any release through a store.** Until then, no store release is
planned. Google Play's terms are not known to conflict in the same way, but should be part of the
same review.

## History

- The application was developed in the CARLOS repository and declared `GPL-2.0-or-later`; see
  [docs/STATUS.md](docs/STATUS.md#where-this-repository-came-from-the-former-handoffmd) for the source revision and the original contribution history. It
  moved here with that declaration, and the GPL version 2 text in a `COPYING` file.
- This repository started with a `LICENSE` file holding the AGPL version 3 text. Until this change
  the application was not declared to be under it.
- The application's author relicensed it `AGPL-3.0-or-later` on 2026-09-29. `LICENSE` holds the
  same text as at the start, and `COPYING`, which held the GPL version 2 text for the earlier
  declaration, is gone.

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
