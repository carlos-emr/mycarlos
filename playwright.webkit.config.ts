import { defineConfig, devices } from "@playwright/test";

// The video player's key and button matrix (tests/video-keys.spec.ts) in WebKit, the engine of
// macOS and iOS web views. It is not part of the default config because WebKit needs its own browser
// download (`npx playwright install webkit`) and, on Linux, GTK libraries that the CI image and the
// development container do not have; a macOS machine needs neither. Run it there with
//
//   npx playwright install webkit
//   npx playwright test -c playwright.webkit.config.ts tests/video-keys.spec.ts
//
// The spec is the same file the default config runs in Chromium; nothing in it is specific to an engine.
// The whole matrix (every focus place); the default run keeps the core ones to fit the CI job's time.
process.env.VIDEO_KEYS_FULL ??= "1";

export default defineConfig({
  testDir: "./tests",
  testMatch: "**/video-keys.spec.ts",
  outputDir: "test-results-webkit",
  timeout: 60_000,
  reporter: [["list"]],
  use: {
    baseURL: "http://127.0.0.1:4173",
    screenshot: "only-on-failure",
    trace: "retain-on-failure",
  },
  webServer: {
    command: "npm run build && npm run preview -- --host 127.0.0.1",
    env: { VITE_SHOW_SPEED_TEST: "1" },
    port: 4173,
    timeout: 120_000,
    reuseExistingServer: !process.env.CI,
  },
  projects: [{ name: "webkit", use: { ...devices["Desktop Safari"] } }],
});
