//! iPhone-only: shows Apple's own sound-route sheet (iPhone, speaker, AirPods, other Bluetooth,
//! AirPlay) so the patient can choose where the Record dialog's microphone test is heard.
//!
//! The plugin changes nothing about the app's audio session: no category, no options. WebKit sets
//! the session itself (`PlayAndRecord` allowing Bluetooth and AirPlay while the microphone is
//! live), and the route the patient picks is the system's route for it. It keeps one hidden
//! `AVRoutePickerView` and triggers its inner button; Apple documents the view, not that button,
//! so the Swift half answers `{state: "unavailable"}` when the button is not found. No command is
//! exposed to JavaScript from here: the app's own Rust code calls it, and reads the raw reply
//! with its `route_picker` module (tested on every platform), which treats anything but the one
//! word `ready` as "show nothing".
//!
//! UNVERIFIED until macOS CI compiles it and a real iPhone shows the sheet: the Swift half cannot
//! be built on Linux, and the simulator has no AirPods.
use tauri::{
    plugin::{mobile::PluginInvokeError, PluginHandle},
    Manager, Runtime,
};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_ios_audio_route);

struct Route<R: Runtime>(PluginHandle<R>);

/// Why the plugin gave no answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The call itself failed (the webview, serialisation, a rejected ask).
    Other,
    /// This build has no iPhone route plugin.
    NotAnIphone,
}

pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("ios-audio-route")
        .setup(|_app, _api| {
            #[cfg(target_os = "ios")]
            _app.manage(Route(
                _api.register_ios_plugin(init_plugin_ios_audio_route)?,
            ));
            Ok(())
        })
        .build()
}

fn failure(_error: PluginInvokeError) -> Failure {
    Failure::Other
}

async fn ask<R: Runtime>(
    app: &tauri::AppHandle<R>,
    command: &str,
) -> Result<serde_json::Value, Failure> {
    let route = app.try_state::<Route<R>>().ok_or(Failure::NotAnIphone)?;
    route
        .0
        .run_mobile_plugin_async::<serde_json::Value>(command, ())
        .await
        .map_err(failure)
}

/// Whether the sheet can be shown, without showing it: the raw reply, `{state}`.
pub async fn probe<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<serde_json::Value, Failure> {
    ask(app, "probe").await
}

/// Shows the system's route sheet (the patient's own tap on the page's button started this): the
/// raw reply, `{state}`.
pub async fn show<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<serde_json::Value, Failure> {
    ask(app, "show").await
}
