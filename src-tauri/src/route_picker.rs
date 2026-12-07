//! What the page is told about the iPhone's sound-route sheet (Apple's AirPods/speaker/AirPlay
//! chooser) for the Record dialog's microphone test. One answer for every platform: only an iPhone
//! build ever says `ready`, and the page shows its button only on `ready`, so a button is never
//! shown that would do nothing (desktop, Android, an iOS whose system view changed).

/// The three answers, as the renderer reads them (camelCase words).
// `Ready` and `Unavailable` are only ever answered by an iPhone build; elsewhere the commands answer
// `NotAnIphone` and the other two are only built by the tests.
#[cfg_attr(not(any(test, target_os = "ios")), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RoutePickerState {
    /// The sheet can be shown: show the button.
    Ready,
    /// This is an iPhone, but its system view has no button the plugin can press, or the plugin
    /// did not answer: show nothing.
    Unavailable,
    /// Not an iPhone build: show nothing.
    NotAnIphone,
}

/// The state for the plugin's raw `{state}` reply. Anything but the one word `ready` (a missing,
/// misspelt or unexpected answer, or a failed call) is `Unavailable`, so a button is only ever
/// shown on the plugin's own say-so.
#[cfg(any(test, target_os = "ios"))]
pub fn from_plugin<E>(reply: Result<serde_json::Value, E>) -> RoutePickerState {
    match reply
        .ok()
        .as_ref()
        .and_then(|value| value.get("state"))
        .and_then(|state| state.as_str())
    {
        Some("ready") => RoutePickerState::Ready,
        _ => RoutePickerState::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::{from_plugin, RoutePickerState};
    use serde_json::json;

    #[test]
    fn the_page_reads_the_three_answers_as_camel_case_words() {
        let words = |state| serde_json::to_string(&state).unwrap();
        assert_eq!(words(RoutePickerState::Ready), "\"ready\"");
        assert_eq!(words(RoutePickerState::Unavailable), "\"unavailable\"");
        assert_eq!(words(RoutePickerState::NotAnIphone), "\"notAnIphone\"");
    }

    #[test]
    fn only_the_one_word_ready_shows_a_button() {
        let reply = |value| from_plugin::<()>(Ok(value));
        assert_eq!(reply(json!({"state": "ready"})), RoutePickerState::Ready);
        for not_ready in [
            json!({"state": "unavailable"}),
            json!({"state": "Ready"}),
            json!({"state": true}),
            json!({"state": null}),
            json!({}),
            json!(null),
            json!("ready"),
        ] {
            assert_eq!(
                reply(not_ready.clone()),
                RoutePickerState::Unavailable,
                "{not_ready}"
            );
        }
        assert_eq!(from_plugin(Err(())), RoutePickerState::Unavailable);
    }

    /// The Swift half cannot be built here, so what keeps the page from a dead button is read from
    /// its source: `button()` finds nothing unless the picker was really added and is in a window,
    /// and both `probe` and `show` answer through it.
    #[test]
    fn the_swift_half_never_offers_a_picker_that_is_not_in_a_window() {
        let swift = include_str!("../ios-audio-route/ios/Sources/RoutePickerPlugin.swift");
        let button = swift
            .split("private func button()")
            .nth(1)
            .and_then(|rest| rest.split("/// Whether the sheet can be shown").next())
            .expect("the button() helper");
        assert!(
            button.contains("picker.window != nil") && button.contains("else { return nil }"),
            "button() must return nil unless the picker is in a window"
        );
        // A picker is kept only once it was added to a host view.
        assert!(swift.contains("guard let host = webview.superview else { return }"));
        assert!(swift.contains("host.addSubview(picker)"));
        assert!(!swift.contains("webview.superview?.addSubview"));
        // Both answers go through button(): probe says ready only when it found one, and show
        // presses nothing and says unavailable when it did not.
        assert!(swift.contains(r#"self.button() == nil ? "unavailable" : "ready""#));
        assert!(swift.contains("guard let button = self.button() else {"));
    }
}
