import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "./tests",
  testIgnore: "**/native-windows/**",
  outputDir: "test-results",
  timeout: 90_000,
  reporter: [["list"], ["html", { open: "never" }]],
  use: {
    baseURL: "http://127.0.0.1:4173",
    screenshot: "only-on-failure",
    trace: "retain-on-failure",
  },
  webServer: [
    {
      // Build first so a newly started preview never serves a missing or stale dist/.
      command: "npm run build && npm run preview -- --host 127.0.0.1",
      // VITE_SHOW_SPEED_TEST: the testers' speed test is in development builds only, and
      // speed-test.spec.ts needs it in this production build. Set here rather than in the
      // command so that it works in Windows shells too. An evaluation build, as every build is
      // unless MYCARLOS_BUILD_TYPE says otherwise (#728).
      env: { VITE_SHOW_SPEED_TEST: "1" },
      port: 4173,
      timeout: 120_000,
      reuseExistingServer: !process.env.CI,
    },
    {
      // A release build (#728), for build-type.spec.ts only: built on its own into dist-release/
      // (npm run build above has already checked the strings and the types).
      command:
        "npx vite build --outDir dist-release && npx vite preview --outDir dist-release --host 127.0.0.1 --port 4174 --strictPort",
      env: { MYCARLOS_BUILD_TYPE: "release" },
      port: 4174,
      timeout: 120_000,
      reuseExistingServer: !process.env.CI,
    },
  ],
  projects: [
    {
      name: "desktop",
      use: { ...devices["Desktop Chrome"] },
    },
    {
      name: "phone",
      use: { ...devices["Pixel 7"] },
    },
  ],
});
