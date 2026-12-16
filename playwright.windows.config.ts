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
  projects: [
    {
      name: "installed-app",
      testIgnore: "**/uninstall-reinstall.spec.ts",
    },
    // It uninstalls the app the job installed (and installs it again), so it runs after every
    // other spec, never between them (#23).
    {
      name: "uninstall-reinstall",
      testMatch: "**/uninstall-reinstall.spec.ts",
      dependencies: ["installed-app"],
    },
  ],
  reporter: [
    ["list"],
    [
      "html",
      { outputFolder: "test-results/windows-native-report", open: "never" },
    ],
  ],
});
