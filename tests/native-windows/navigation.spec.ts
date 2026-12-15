import { expect, test, type Browser, type Page } from "@playwright/test";
import { testNativeDialogs } from "./dialogs";
import { stopAppTree } from "./processTree";
import { spawn, execFile } from "node:child_process";
import { access, mkdir, mkdtemp, rm } from "node:fs/promises";
import { createServer, type Server } from "node:http";
import { tmpdir } from "node:os";
import { isAbsolute, join } from "node:path";
import { promisify } from "node:util";

async function listen(server: Server, port = 0): Promise<number> {
  await new Promise<void>((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, "127.0.0.1", resolve);
  });
  const address = server.address();
  if (!address || typeof address === "string") throw new Error("No local port");
  return address.port;
}

async function close(server: Server) {
  server.closeAllConnections();
  await new Promise<void>((resolve, reject) =>
    server.close((error) => (error ? reject(error) : resolve())),
  );
}

/** Whether a local listener could take this port now. */
async function portIsFree(port: number): Promise<boolean> {
  const probe = createServer();
  try {
    await listen(probe, port);
  } catch {
    return false;
  }
  await close(probe);
  return true;
}

async function bounded<T>(work: Promise<T>, label: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      work,
      new Promise<never>((_, reject) => {
        timer = setTimeout(
          () => reject(new Error(`${label} timed out`)),
          10_000,
        );
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

function invoke(page: Page, command: string) {
  return page.evaluate((name) => {
    const native = window as unknown as {
      __TAURI_INTERNALS__: { invoke: (name: string) => Promise<unknown> };
    };
    return native.__TAURI_INTERNALS__.invoke(name);
  }, command);
}

test("installed app keeps navigation and popups inside its native boundary", async ({
  playwright,
}, testInfo) => {
  // A wrong runner must fail, rather than silently report a skipped security test.
  expect(process.platform, "Run this suite on Windows").toBe("win32");
  const executable = process.env.MYCARLOS_WINDOWS_APP;
  expect(
    executable,
    "Set MYCARLOS_WINDOWS_APP to the installed executable",
  ).toBeTruthy();
  expect(isAbsolute(executable!)).toBe(true);
  await access(executable!);

  // CI sets matching machine-policy values for its elevated WebView2 host.
  // Refuse an existing directory so cleanup can only remove a profile we created.
  const policyProfile = process.env.MYCARLOS_WINDOWS_WEBVIEW_PROFILE;
  if (policyProfile) {
    expect(isAbsolute(policyProfile)).toBe(true);
    await mkdir(policyProfile);
  }
  const profile =
    policyProfile ?? (await mkdtemp(join(tmpdir(), "mycarlos-webview-test-")));
  const requests: string[] = [];
  const sink = createServer((request, response) => {
    requests.push(`${request.method} ${request.url}`);
    response.writeHead(200, { "Content-Type": "text/html" });
    response.end("<!doctype html><title>Untrusted test destination</title>");
  });
  let browser: Browser | undefined;
  let tracing = false;
  let safeToCapture = false;
  const errors: unknown[] = [];
  let app: ReturnType<typeof spawn> | undefined;
  let launchError: Error | undefined;
  let appExited: Promise<void> | undefined;
  // Kill only the process tree launched here (the latest launch), including its WebView children.
  async function stopApp() {
    if (app?.pid && app.exitCode === null && app.signalCode === null) {
      await stopAppTree(
        app.pid,
        (file, args) => promisify(execFile)(file, args, { timeout: 10_000 }),
        () =>
          bounded(appExited!, "App shutdown").then(
            () => true,
            () => false,
          ),
        {
          rootGone: async () => {
            try {
              process.kill(app!.pid!, 0);
              return false;
            } catch (error) {
              // ESRCH: no such process. EPERM would mean it is still there.
              return (error as NodeJS.ErrnoException).code === "ESRCH";
            }
          },
          describeApp: () =>
            `exitCode=${app!.exitCode}, signalCode=${app!.signalCode}`,
        },
      );
      await bounded(appExited!, "App shutdown");
    }
  }
  try {
    const sinkPort = await listen(sink);
    const outside = `http://127.0.0.1:${sinkPort}/navigation-canary`;
    // Verify that the request detector works before testing for zero requests.
    await fetch(outside);
    expect(requests).toEqual(["GET /navigation-canary"]);
    requests.length = 0;

    let debugPort = Number(process.env.MYCARLOS_WINDOWS_CDP_PORT ?? 0);
    if (process.env.MYCARLOS_WINDOWS_CDP_PORT) {
      expect(
        Number.isInteger(debugPort),
        `Invalid CDP port: ${debugPort}`,
      ).toBe(true);
      expect(debugPort).toBeGreaterThan(0);
      expect(debugPort).toBeLessThan(65536);
    }
    // Recheck CI's chosen port immediately before launch; local runs choose one.
    // Releasing it cannot eliminate the bind race, but catches an occupied port.
    const reservation = createServer();
    try {
      debugPort = await listen(reservation, debugPort);
    } catch (cause) {
      throw new Error(
        `CDP port ${debugPort} is unavailable before app launch`,
        { cause },
      );
    }
    await close(reservation);
    const endpoint = `http://127.0.0.1:${debugPort}`;
    // Starts the installed app and attaches to its one WebView2 page. The dialog test starts it
    // again between its set-asides (#722), with the same profile and port (CI's machine policy
    // names both).
    const launchAndAttach = async () => {
      launchError = undefined;
      const launched = spawn(executable!, [], {
        shell: false,
        stdio: "ignore",
        env: {
          ...process.env,
          WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${debugPort} --remote-debugging-address=127.0.0.1`,
          WEBVIEW2_USER_DATA_FOLDER: profile,
        },
      });
      app = launched;
      launched.on("error", (error) => {
        launchError = error;
      });
      appExited = new Promise((resolve) =>
        launched.once("exit", () => resolve()),
      );
      await expect
        .poll(
          async () => {
            if (launchError) throw launchError;
            expect(
              launched.exitCode,
              "App exited before WebView2 was ready",
            ).toBeNull();
            try {
              const response = await fetch(`${endpoint}/json/version`, {
                signal: AbortSignal.timeout(1000),
              });
              return response.ok;
            } catch {
              return false;
            }
          },
          { timeout: 45_000 },
        )
        .toBe(true);
      browser = await playwright.chromium.connectOverCDP(endpoint);
      expect(browser.contexts()).toHaveLength(1);
      const context = browser.contexts()[0];
      await expect.poll(() => context.pages().length).toBe(1);
      const page = context.pages()[0];
      page.setDefaultTimeout(10_000);
      await expect
        .poll(() => page.url())
        .toMatch(/^http:\/\/tauri\.localhost\//);
      await page.waitForFunction(() => "__TAURI_INTERNALS__" in window);
      return { context, page };
    };
    const { context, page } = await test.step(
      "launch installed app and attach to WebView2",
      launchAndAttach,
    );
    const origin = "http://tauri.localhost";
    await test.step("native IPC works with no existing vault", async () => {
      // A fresh WebView profile does not relocate Rust's vault. Use a disposable
      // Windows account (as CI does).
      expect(
        await invoke(page, "vault_status"),
        "Requires an empty test account",
      ).toBe("absent");
      expect(await invoke(page, "runtime_info")).toMatchObject({
        platform: "windows",
      });
      safeToCapture = true;
      await expect(
        page.getByRole("heading", {
          name: "Make myCarlos comfortable for you",
        }),
      ).toBeVisible();
    });
    await context.tracing.start({ screenshots: true, snapshots: true });
    tracing = true;
    const escaped: string[] = [];
    const popups: Page[] = [];
    page.on("framenavigated", (frame) => {
      if (frame === page.mainFrame() && new URL(frame.url()).origin !== origin)
        escaped.push(frame.url());
    });
    context.on("page", (popup) => popups.push(popup));
    await test.step("bundled pages can reload and still call Rust", async () => {
      await page.goto(`${origin}/index.html?navigation-smoke=1`);
      await expect(
        page.getByRole("heading", {
          name: "Make myCarlos comfortable for you",
        }),
      ).toBeVisible();
      expect(await invoke(page, "vault_status")).toBe("absent");
    });
    const bundledUrl = page.url();
    await page.evaluate(() => {
      document.documentElement.dataset.navigationMarker = "original-document";
    });
    const assertContained = async () => {
      // A refused navigation has no load event to await. Allow native navigation
      // and popup callbacks to run, and retain events to catch transient escapes.
      await page.waitForTimeout(750);
      expect(escaped, "No transient external navigation").toEqual([]);
      expect(popups, "No additional webviews").toEqual([]);
      expect(context.pages()).toHaveLength(1);
      expect(page.url()).toBe(bundledUrl);
      expect(
        await page.evaluate(
          () => document.documentElement.dataset.navigationMarker,
        ),
      ).toBe("original-document");
      expect(requests, "No request reached the untrusted destination").toEqual(
        [],
      );
    };
    const targets = [
      outside,
      "https://example.invalid/navigation-canary",
      "http://localhost:1420/",
      `http://tauri.localhost:${sinkPort}/`,
      "http://tauri.localhost.example.invalid/",
      "http://user@tauri.localhost/",
      "tauri://localhost/",
      "data:text/html,<title>Untrusted</title>",
      "about:blank",
    ];
    for (const target of targets) {
      await test.step(`refuse location navigation to ${target}`, async () => {
        await page.evaluate((url) => {
          window.location.href = url;
        }, target);
        await assertContained();
      });
    }
    for (const [target, newWindow] of [
      [outside, false],
      [outside, true],
      [origin, true],
    ] as const) {
      await test.step(`refuse clicked ${newWindow ? "popup" : "link"} to ${target}`, async () => {
        const point = await page.evaluate(
          ({ url, popup }) => {
            const link = document.createElement("a");
            link.id = "navigation-probe";
            link.textContent = "Synthetic navigation probe";
            link.href = url;
            link.style.cssText =
              "position:fixed;top:0;left:0;padding:12px;z-index:2147483647;background:white;color:black";
            link.addEventListener("click", (event) => {
              document.documentElement.dataset.navigationProbeClicked = String(
                event.isTrusted,
              );
            });
            delete document.documentElement.dataset.navigationProbeClicked;
            if (popup) link.target = "_blank";
            document.body.prepend(link);
            const rect = link.getBoundingClientRect();
            const x = rect.left + rect.width / 2;
            const y = rect.top + rect.height / 2;
            if (document.elementFromPoint(x, y) !== link)
              throw new Error("Navigation probe is not the mouse target");
            return { x, y };
          },
          { url: target, popup: newWindow },
        );
        // WebView2 can leave CDP's navigation pending after a native refusal.
        // Locator click's prechecks wait on it even with noWaitAfter. Send a real
        // mouse click to the verified target and prove the trusted event arrived.
        await page.mouse.click(point.x, point.y);
        expect(
          await page.evaluate(
            () => document.documentElement.dataset.navigationProbeClicked,
          ),
        ).toBe("true");
        await assertContained();
        await page.evaluate(() =>
          document.querySelector("#navigation-probe")?.remove(),
        );
      });
    }
    await test.step("app and native IPC still work after refused navigation", async () => {
      await assertContained();
      expect(await invoke(page, "vault_status")).toBe("absent");
      await expect(
        page.getByRole("heading", {
          name: "Make myCarlos comfortable for you",
        }),
      ).toBeVisible();
      await page.screenshot({ path: testInfo.outputPath("native-window.png") });
    });
    if (process.env.MYCARLOS_WINDOWS_DIALOG_TESTS === "1") {
      // For the dialog test only: keep this app's trace, stop it, and start the app again.
      let launch = 1;
      const relaunch = async () => {
        if (tracing) {
          tracing = false;
          await bounded(
            browser!.contexts()[0].tracing.stop({
              path: testInfo.outputPath(`trace-launch-${launch}.zip`),
            }),
            "Trace capture",
          );
        }
        await stopApp();
        await bounded(browser?.close() ?? Promise.resolve(), "CDP disconnect");
        browser = undefined;
        // The next app listens on the same port, once the stopped one has let it go.
        await expect
          .poll(() => portIsFree(debugPort), {
            message: `CDP port ${debugPort} is still in use after the app stopped`,
            timeout: 30_000,
          })
          .toBe(true);
        launch++;
        const next = await launchAndAttach();
        await next.context.tracing.start({
          screenshots: true,
          snapshots: true,
        });
        tracing = true;
        return { page: next.page, appPid: app!.pid! };
      };
      await test.step("native destructive dialogs preserve the vault on cancellation", async () => {
        await testNativeDialogs(
          { page, appPid: app!.pid! },
          relaunch,
          testInfo,
        );
      });
    }
  } catch (error) {
    errors.push(error);
  } finally {
    try {
      const context = browser?.contexts()[0];
      if (safeToCapture && errors.length) {
        await context
          ?.pages()[0]
          ?.screenshot({
            path: testInfo.outputPath("failure.png"),
            timeout: 5000,
          })
          .catch(() => {});
      }
      if (tracing)
        await bounded(
          context!.tracing.stop({ path: testInfo.outputPath("trace.zip") }),
          "Trace capture",
        );
    } catch (error) {
      errors.push(error);
    } finally {
      // Kill only the process tree launched above, including its WebView children.
      // Stop it before disconnecting CDP so the native PID still owns that tree.
      try {
        await stopApp();
      } catch (error) {
        errors.push(error);
      } finally {
        // Attempt each cleanup even if the native process closed CDP first.
        const cleanup = await Promise.allSettled([
          bounded(browser?.close() ?? Promise.resolve(), "CDP disconnect"),
          sink.listening
            ? bounded(close(sink), "Local server shutdown")
            : Promise.resolve(),
          rm(profile, {
            recursive: true,
            force: true,
            maxRetries: 10,
            retryDelay: 200,
          }),
        ]);
        errors.push(
          ...cleanup.flatMap((result) =>
            result.status === "rejected" ? [result.reason] : [],
          ),
        );
      }
    }
  }
  // Keep the first assertion/startup failure as Playwright's primary error.
  // Cleanup failures still fail a successful test, and remain visible alongside
  // an earlier failure instead of replacing it from inside a finally block.
  for (const error of errors.slice(1))
    console.error("Additional cleanup failure:", error);
  if (errors.length) throw errors[0];
});
