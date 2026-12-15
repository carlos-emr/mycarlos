import { defineConfig } from "@playwright/test";

// Attach to the installed WebView2 app. No Vite server or mocked native bridge.
export default defineConfig({
  testDir: "./tests/native-windows",
  outputDir: "test-results/windows-native",
  timeout:
    // The dialog tests start the app afresh ten times instead of waiting out the set-aside
    // limit (#722); the CI step allows 15 minutes.
    process.env.MYCARLOS_WINDOWS_DIALOG_TESTS === "1" ? 720_000 : 180_000,
  expect: { timeout: 10_000 },
  workers: 1,
  retries: 0,
  reporter: [
    ["list"],
    [
      "html",
      { outputFolder: "test-results/windows-native-report", open: "never" },
    ],
  ],
});
