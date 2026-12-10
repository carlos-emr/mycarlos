# Windows evaluation download

- **Covers:** downloading and installing the Windows evaluation build, and what signing will change.
- **For:** testers on Windows.
- **Source of truth:** `.github/workflows/mycarlos.yml` (job "Windows native build"); where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: links, file paths and commands.

This is an **unsigned synthetic-data evaluation**, not a patient release. Signing and the
security/privacy/device release gates remain open.

## Download and install

1. Sign in to GitHub and open the [Windows evaluation builds](https://github.com/carlos-emr/mycarlos/actions/workflows/mycarlos.yml?query=branch%3Amain+event%3Apush).
2. Choose the newest run with a successful **Windows native build** job. In its summary, click **Download Windows x64 evaluation
   installer**, or select **myCarlos-Windows-x64-Evaluation** under **Artifacts**. If its downloads
   have expired, use the newest of the [weekly builds](https://github.com/carlos-emr/mycarlos/actions/workflows/mycarlos.yml?query=branch%3Amain+event%3Aschedule).
3. Extract the ZIP and run `myCarlos-Evaluation-Windows-x64-setup.exe`.
4. Launch **myCarlos Evaluation** from Start. Create a fictional profile and test passphrase,
   then import PDFs from the ZIP's `sample-files` folder.

The x64 installer targets ordinary Intel/AMD Windows PCs. It installs for the current user and
includes the WebView2 bootstrapper; if the runtime is missing, setup needs internet access to
install it. No development tools are required. Windows on ARM has not been validated here.

The ZIP includes `START-HERE.txt`, the installer, sample PDFs, its SHA-256 checksum, and a
`BUILD.txt` identifying the exact source commit and workflow run. Downloads are retained for
30 days. Updates are manual; use the same link to find a newer build. Another job, such as the
unsupported Linux compatibility monitor, can fail while the Windows job succeeds; use any run
whose **Windows native build** job succeeded. These artifacts are for synthetic-data evaluation
only.

Windows may warn about an unknown publisher or block this unsigned build, particularly on
managed computers. Do not disable Windows security controls to install it. An installer produced
successfully by CI is build evidence; physical-device installation testing remains required.

The application uses the Windows GUI subsystem even in evaluation/debug builds, so opening it
from Start does not also open a terminal. CI checks the installed executable's subsystem before
publishing the download. Earlier evaluation installers only hid the console in release builds;
install a newer build if a terminal appears alongside the app.

To remove evaluation data, close myCarlos and delete its vault folder,
`%LOCALAPPDATA%\ca.carlos.mycarlos\vault-home`, before uninstalling. Starting again
(**Forgot your passphrase?** > **Set vault aside**, on the unlock screen) does not remove anything (#71): it moves the vault, whole and encrypted, into a `set-aside` folder
there. App removal can leave app-data files behind, and nothing in the app removes readable
exports.

## Optional document arrival notices

Document arrival notices are optional and stay off until you turn them on. Every Windows build has the controls.

In Settings > Preferences, turn on **Show a notice when a document arrives** to allow a generic Windows notice after a clinic document is verified and saved in your vault. Open myCarlos normally to read the document. The notice is one fixed sentence in the language myCarlos was last using when Preferences was open; it does not include patient, clinic, or document details, and a successful submission to Windows does not guarantee that you will see it.

Automatic checks are a separate choice that does not need the notices: **Check for clinic documents automatically while unlocked**. Turning it on lets myCarlos contact your clinic's portal on a schedule; it allows checks of saved, approved clinic links while myCarlos is running and the vault is unlocked, with at least two minutes between attempts. Locking the vault or closing the app stops further checks. Turning notices on or off leaves automatic checks as they were, and the other way round. Windows blocking notices does not turn off automatic checks you have allowed. New documents appear in your library either way; the notice is only the add-on that says so. Automatic checks are offered on every desktop system, the notice only where the system can show one.

If automatic checks are paused, open Security > Connected clinics and choose **Check for new documents**. This feature does not deliver notices or fetch documents while the app is closed.

myCarlos keeps a small plain file beside its settings (`vault-home/document-notifications-v1.json`) with your two choices, the language, and a fingerprint and outcome for each of the newest 512 notices so the same arrival is not announced twice; it holds no document names or contents. A build from this version on still reads a file that a later build wrote and ignores the parts it does not know; going back to a build from before this version needs the file removed first. A file with automatic checks on and notices off is read by such an older build as damaged, and it then keeps both off.

## Opening locked documents and reading documents

myCarlos opens and draws PDFs in a separate helper program, which Windows runs in an
AppContainer: a sandbox with no network and no access to your files (#63). The helper's only
environment is a placeholder LOCALAPPDATA (`C:\mycarlos-none`), which Windows needs to start an
AppContainer. It is not a real folder, and none of your settings or folders is passed to the helper. The installer allows that
sandbox to start myCarlos's own program, by letting `ALL APPLICATION PACKAGES` read and run the
install folder. If myCarlos ever says a document cannot be opened or shown "safely on this system",
the helper could not be started in its sandbox, and nothing was opened. Reinstalling with this
installer restores the permission.

Developers running a build from source give their build folder the same permission once, from the
repository folder:

```powershell
icacls src-tauri\target\debug /grant "*S-1-15-2-1:(OI)(CI)(RX)"
```

The Rust tests do this for the test programs they start as the helper.

## Moving documents with drag and drop

Use **Choose files to import** to bring PDFs into the vault. Dragging files from Windows File
Explorer into the app is not implemented. Once imported, drag a document or folder onto a folder
in the main view or sidebar to move it. Drop onto **My records** to move it back to the root.
Selected documents can be moved together. The **Move selected to** control is also available.

The window sets `dragDropEnabled: false` so HTML drag events reach the interface. Tauri's default
native file-drop handler intercepts these events on Windows; see the
[Tauri configuration reference](https://v2.tauri.app/reference/config/#windowconfig).
The earlier evaluation build from September 14 omitted this setting. Install a newer build to
receive the fix. Browser event tests cannot validate Windows WebView2 drag routing, so physical
Windows testing must include document and folder moves in both list and grid views, sidebar/root
drops, and confirmation that external file drops do not navigate away from the vault.

## Renaming folders and documents

Choose **Rename** beside a folder in list or grid view, or open it and choose **Rename folder**.
Open an imported document's details and choose **Rename document** to edit its file name.
Choose **Save name** to commit, or **Cancel** / Escape to leave the name unchanged.

Renames persist in the encrypted vault and update search, sorting, navigation, and the suggested
export name. Folder locations, document contents, and original files outside myCarlos are unchanged.
A PDF keeps its `.pdf` extension: only the name before it can be changed, and a name without `.pdf`
cannot gain it. Empty names are rejected. Document names that contain a path or an unsafe Windows
file name are rejected and limited to 240 UTF-8 bytes, including the extension; folder names are
limited to 120 characters.
Renaming is unavailable while the vault is locked or in read-only recovery mode.

## Getting a trusted Windows signature

Use **Azure Artifact Signing (Public Trust)** for direct Windows downloads. Microsoft's
[code-signing guidance](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)
lists approximately US$9.99/month and supports Canadian organizations and individuals. A
consistent publisher identity matters: signed new builds can still show SmartScreen warnings
while reputation develops. DCO sign-off on Git commits is separate from executable signing.

The account owner must complete the [Azure setup and identity validation](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart):

1. Choose the legal publisher name that should appear in Windows and create the Azure subscription
   and Artifact Signing account under that owner.
2. Complete public identity validation and create a **Public Trust** certificate profile.
3. Configure a [GitHub Actions federated identity](https://github.com/Azure/artifact-signing-action/blob/main/docs/OIDC.md)
   with signing permission scoped to that profile.
   Keep signing in a protected release environment on a trusted branch, separate from PR builds.
4. Connect that identity and profile to Tauri's Windows `signCommand`, following the
   [Tauri Windows signing guide](https://v2.tauri.app/distribute/sign/windows/). Sign the application
   executable before packaging, then sign and timestamp the finished installer.
5. Verify both signatures with Windows `Get-AuthenticodeSignature`/SignTool before uploading
   signed downloads. Publish from the approved release pipeline after the remaining release gates.

No signing account, paid subscription, certificate, or credentials are created by this PR.
The current PR workflow intentionally has no signing permissions or credentials.

For an open-source alternative, the [SignPath Foundation](https://signpath.org/)
offers signing to qualifying projects. Eligibility and onboarding are separate from this build.
