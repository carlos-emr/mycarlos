// swift-tools-version:5.3
// The Tauri plugin half of the iPhone sound-route sheet. It has no logic of its own that needs a
// separate core package: it finds a button in Apple's view and presses it.
import PackageDescription

let package = Package(
  name: "tauri-plugin-ios-audio-route",
  platforms: [
    .macOS(.v10_15),
    .iOS(.v14),
  ],
  products: [
    .library(
      name: "tauri-plugin-ios-audio-route",
      type: .static,
      targets: ["tauri-plugin-ios-audio-route"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "tauri-plugin-ios-audio-route",
      dependencies: [
        .byName(name: "Tauri")
      ],
      path: "Sources")
  ]
)
