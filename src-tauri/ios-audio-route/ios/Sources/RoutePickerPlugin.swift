import AVKit
import SwiftRs
import Tauri
import UIKit
import WebKit

/// Shows Apple's sound-route sheet (iPhone, speaker, AirPods, other Bluetooth, AirPlay) for the
/// Record dialog's microphone test. Nothing here touches the app's audio session: WebKit sets its
/// category, and the route the patient picks is the system's route for it. UNVERIFIED until macOS
/// CI builds it and a real iPhone shows the sheet.
///
/// `AVRoutePickerView` is a native view that cannot live inside the page, and Apple documents
/// the view, not the button inside it. So one picker is kept in the view hierarchy, out of sight,
/// and its inner button is pressed when the patient taps the page's own button. If the button is
/// not found (a later iOS may change the view), `probe` and `show` answer `unavailable` and the
/// page shows no button. The documented alternative, if this ever stops working, is to lay a
/// picker over the page at the button's rectangle.
class RoutePickerPlugin: Plugin {
  private var picker: AVRoutePickerView?

  override func load(webview: WKWebView) {
    DispatchQueue.main.async {
      // Beside the web view, not inside its scrolling content. Not hidden (a hidden view may not
      // be allowed to present), but one point big, almost clear, out of the way of touches and of
      // VoiceOver; the page's own button is what the patient reaches.
      let picker = AVRoutePickerView(frame: CGRect(x: 0, y: 0, width: 1, height: 1))
      picker.alpha = 0.011
      picker.isUserInteractionEnabled = false
      picker.accessibilityElementsHidden = true
      picker.prioritizesVideoDevices = false
      // No host view, no picker: it is only kept once it was really added.
      guard let host = webview.superview else { return }
      host.addSubview(picker)
      self.picker = picker
    }
  }

  /// The button Apple's view holds, if this iOS has one we can find AND the view is in a window
  /// (a picker that was never added, or was removed, cannot present a sheet: the page must be told
  /// `unavailable`, not shown a button that does nothing).
  private func button() -> UIButton? {
    func find(in view: UIView) -> UIButton? {
      if let button = view as? UIButton { return button }
      for child in view.subviews {
        if let button = find(in: child) { return button }
      }
      return nil
    }
    guard let picker = picker, picker.window != nil else { return nil }
    return find(in: picker)
  }

  /// Whether the sheet can be shown, without showing it.
  @objc public func probe(_ invoke: Invoke) {
    DispatchQueue.main.async {
      invoke.resolve(["state": self.button() == nil ? "unavailable" : "ready"])
    }
  }

  /// Shows the sheet, as if the patient had touched Apple's own button.
  @objc public func show(_ invoke: Invoke) {
    DispatchQueue.main.async {
      guard let button = self.button() else {
        invoke.resolve(["state": "unavailable"])
        return
      }
      button.sendActions(for: .touchUpInside)
      invoke.resolve(["state": "ready"])
    }
  }
}

@_cdecl("init_plugin_ios_audio_route")
func initPlugin() -> Plugin {
  return RoutePickerPlugin()
}
