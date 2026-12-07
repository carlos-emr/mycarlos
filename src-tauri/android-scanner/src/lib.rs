//! Native-only Android QR scanner (#639). No commands are exposed to JavaScript: the app's own
//! Rust code calls this plugin (`vault_scan_link_qr`), which shows a camera dialog of its own, built
//! on CameraX for the preview and ZXing's QR reader for the decoding. Both are bundled in the app:
//! there is no Google Play services, no ML Kit and no network. The plugin returns the text of the
//! first QR code it reads and nothing else (no image, no frame, no file); the app then has native
//! code check that text (`portal_link::qr`) before any field of the Connect form is filled.
use serde::{Deserialize, Serialize};
use tauri::{plugin::PluginHandle, Manager, Runtime};

const PLUGIN_IDENTIFIER: &str = "ca.carlos.mycarlos.scanner";

struct Scanner<R: Runtime>(PluginHandle<R>);

pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("android-scanner")
        .setup(|app, api| {
            app.manage(Scanner(
                api.register_android_plugin(PLUGIN_IDENTIFIER, "ScannerPlugin")?,
            ));
            Ok(())
        })
        .build()
}

/// The words the scan window shows and speaks, in the patient's language.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Labels<'a> {
    /// The window's title: "Scan the QR code".
    pub title: &'a str,
    /// One line under the picture: what the camera is looking for.
    pub hint: &'a str,
    /// The button that closes the window.
    pub cancel: &'a str,
}

/// What the scan window gave back.
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Outcome {
    /// The text of the first QR code the camera read; not yet checked.
    Text { text: String },
    /// The camera permission was refused (typing still works).
    Denied,
    /// The window was closed without a scan, or the app went to the background.
    Cancelled,
}

/// Asks for the camera permission if it is not yet granted, then shows the window and resolves
/// when it has a code or is closed. `None` means the plugin could not run at all.
pub async fn scan<R: Runtime>(app: &tauri::AppHandle<R>, labels: Labels<'_>) -> Option<Outcome> {
    app.state::<Scanner<R>>()
        .0
        .run_mobile_plugin_async::<Outcome>("scan", labels)
        .await
        .ok()
}
