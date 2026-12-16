import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

// The Android periodic "is a new document waiting?" check (#643, piece 4). The Kotlin is compiled only
// by CI's Android build, so these tests pin, from the source, what a reviewer would otherwise have to
// remember: the notice's words equal the desktop's, nothing of it depends on Google services, the one
// request is https-only with no redirect and no custom trust, and nothing is logged.
const KOTLIN =
  "src-tauri/android-trust/android/src/main/java/ca/carlos/mycarlos/trust/";
const RES = "src-tauri/android-trust/android/src/main/res/";
const NOTICE_FILES = [
  "NoticeSetting.kt",
  "NoticeProcess.kt",
  "NoticeHttp.kt",
  "NoticeNotifier.kt",
  "NoticeRun.kt",
  "NoticeScheduler.kt",
  "NoticeWorker.kt",
];
const kotlin = Object.fromEntries(
  await Promise.all(
    NOTICE_FILES.map(async (name) => [
      name,
      await readFile(KOTLIN + name, "utf8"),
    ]),
  ),
);
const strip = (text) =>
  text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");

const LOCALES = {
  en: "values",
  es: "values-es",
  fr: "values-fr",
  pl: "values-pl",
  "pt-BR": "values-pt-rBR",
  "zh-CN": "values-zh-rCN",
  "zh-TW": "values-zh-rTW",
};
const unescapeXml = (text) =>
  text.replace(/\\'/g, "'").replace(/&lt;/g, "<").replace(/&amp;/g, "&");

test("the notice's words are the desktop tray's sentence in every language", async () => {
  let english;
  for (const [locale, dir] of Object.entries(LOCALES)) {
    const fluent = await readFile(
      `src/i18n/locales/fluent/${locale}.ftl`,
      "utf8",
    );
    const message = fluent.match(/^native-tray-waiting = (.+)$/m);
    assert.ok(message, `${locale}.ftl has native-tray-waiting`);
    const xml = await readFile(
      `${RES}${dir}/mycarlos_notice_strings.xml`,
      "utf8",
    );
    const text = xml.match(
      /<string name="mycarlos_notice_waiting">([^<]+)<\/string>/,
    );
    assert.ok(text, `${dir} has the string`);
    assert.equal(unescapeXml(text[1]), message[1], `${locale} matches Fluent`);
    if (locale === "en") english = message[1];
    else assert.notEqual(message[1], english, `${locale} is translated`);
    // The dated sentence (#726): the same words, the date where Fluent's placeholder is.
    const dated = fluent.match(/^native-tray-waitingBy = (.+)$/m);
    assert.ok(dated, `${locale}.ftl has native-tray-waitingBy`);
    const datedXml = xml.match(
      /<string name="mycarlos_notice_waiting_by">([^<]+)<\/string>/,
    );
    assert.ok(datedXml, `${dir} has the dated string`);
    assert.equal(
      unescapeXml(datedXml[1]),
      dated[1].replace("{ $date }", "%1$s"),
      `${locale} dated string matches Fluent`,
    );
  }
});

test("the notice reads its words from the resource and is private on the lock screen with the same public sentence", () => {
  const notifier = strip(kotlin["NoticeNotifier.kt"]);
  assert.match(notifier, /getString\(R\.string\.mycarlos_notice_waiting\)/);
  // With a date, the dated sentence, its one argument the day worded by the phone.
  assert.match(
    notifier,
    /getString\(R\.string\.mycarlos_notice_waiting_by, it\)/,
  );
  assert.match(notifier, /getBestDateTimePattern\(locale, "dMMM"\)/);
  // The header that asks a Portal for that date (#726).
  assert.match(
    strip(kotlin["NoticeHttp.kt"]),
    /setRequestProperty\("X-MyCarlos-Waiting-Expiry", "1"\)/,
  );
  assert.doesNotMatch(
    notifier,
    /setContentText\("/,
    "no literal text in the notice",
  );
  assert.match(notifier, /setVisibility\(Notification\.VISIBILITY_PRIVATE\)/);
  assert.match(
    notifier,
    /lockscreenVisibility = Notification\.VISIBILITY_PRIVATE/,
  );
  assert.match(notifier, /setPublicVersion\(publicVersion\)/);
  // The public version carries the same sentence, not a different or empty one.
  const publicBlock = notifier.match(
    /val publicVersion = [\s\S]*?\.build\(\)/,
  )[0];
  assert.match(publicBlock, /setContentText\(text\)/);
  // A tap opens the ordinary launch intent: no extras, no data.
  assert.doesNotMatch(notifier, /putExtra|setData|setAction/);
  assert.match(notifier, /FLAG_IMMUTABLE/);
  // It never asks for the permission itself: the setting does, when the patient turns it on.
  assert.doesNotMatch(
    notifier,
    /requestPermissions|shouldShowRequestPermissionRationale/,
  );
});

test("nothing of the check depends on Google services or logs a value", () => {
  for (const [name, source] of Object.entries(kotlin)) {
    const code = strip(source);
    assert.doesNotMatch(
      code,
      /com\.google|firebase|gms/i,
      `${name} uses no Google service`,
    );
    assert.doesNotMatch(
      code,
      /android\.util\.Log|\bLog\.[a-z]\(|println\(|printStackTrace/,
      `${name} logs nothing`,
    );
  }
});

test("the one request is https only, follows no redirect and installs no trust of its own", () => {
  const http = strip(kotlin["NoticeHttp.kt"]);
  assert.match(http, /url\.protocol != "https"/);
  assert.match(http, /instanceFollowRedirects = false/);
  assert.match(http, /wire\.method != "POST"/);
  assert.match(http, /maxReply \+ 1/);
  assert.doesNotMatch(
    http,
    /TrustManager|HostnameVerifier|SSLContext|setSSLSocketFactory|setHostnameVerifier|setDefaultSSL|setDefaultHostnameVerifier/,
  );
  assert.doesNotMatch(http, /allowInsecure|http:\/\//);
  // Any failure is status 0, and the connection is closed.
  assert.match(http, /catch \(_: Exception\) \{\s*return failed\(wire\)/);
  assert.match(http, /connection\?\.disconnect\(\)/);
});

test("the one request uses no proxy, TLS 1.2 or later, and names nothing of the phone (#689)", async () => {
  const http = strip(kotlin["NoticeHttp.kt"]);
  // Straight to the Portal (NET-07): never the default openConnection(), which takes a proxy.
  assert.match(http, /url\.openConnection\(Proxy\.NO_PROXY\)/);
  assert.doesNotMatch(http, /openConnection\(\)/);
  // TLS 1.2 and 1.3 only (NET-02), from the platform's own factory (its trust is unchanged).
  assert.match(
    http,
    /sslSocketFactory = Tls12Only\(HttpsURLConnection\.getDefaultSSLSocketFactory\(\)\)/,
  );
  assert.match(http, /setOf\("TLSv1\.2", "TLSv1\.3"\)/);
  assert.match(http, /socket\.enabledProtocols = allowed\.toTypedArray\(\)/);
  assert.match(
    http,
    /if \(allowed\.isEmpty\(\)\) \{\s*socket\.close\(\)\s*throw/,
  );
  // Every createSocket of the factory goes through the limit.
  const creates = http.match(/override fun createSocket\(/g) ?? [];
  const limited = http.match(/=\s*limited\(platform\.createSocket\(/g) ?? [];
  assert.equal(creates.length, 6);
  assert.equal(limited.length, creates.length);
  // What the platform would add, overridden (NET-05).
  assert.match(http, /setRequestProperty\("User-Agent", ""\)/);
  assert.match(http, /setRequestProperty\("Accept-Encoding", "identity"\)/);
  assert.match(http, /setRequestProperty\("Connection", "close"\)/);
  // Only the waiting check's path, with no user name, query or fragment.
  assert.match(http, /url\.userInfo != null/);
  assert.match(http, /url\.host\.isNullOrEmpty\(\)/);
  assert.match(http, /url\.path\.endsWith\(WAITING_PATH\)/);
  // The same path the Rust client signs (`tray_notices::WAITING`).
  const rust = await readFile("src-tauri/src/tray_notices.rs", "utf8");
  const signed = /pub\(crate\) const WAITING: &str = "([^"]+)";/.exec(rust);
  assert.ok(signed, "tray_notices::WAITING is defined");
  assert.ok(
    http.includes(`WAITING_PATH = "${signed[1]}"`),
    `NoticeHttp checks ${signed[1]}`,
  );
});

test("a run follows the plan: the choice, the Keystore, Rust prepare, the sends, Rust finish, the key wiped", () => {
  const run = strip(kotlin["NoticeRun.kt"]);
  const order = [
    "NoticeSetting.read(context)",
    "NoticeWrapKey.get(context)",
    "NoticeCheck.prepare(",
    "NoticeHttp.send(",
    "NoticeCheck.finish(",
    'NoticeNotifier.show(context, finished.optString("unlockBy"))',
    "key.fill(0)",
  ].map((needle) => {
    const at = run.indexOf(needle);
    assert.ok(at >= 0, `${needle} is in NoticeRun`);
    return at;
  });
  assert.deepEqual(
    [...order].sort((a, b) => a - b),
    order,
    "in that order",
  );
  assert.match(run, /val mayRun = !NoticeProcess\.inFront\(\)/);
  // The wrap key is wiped in a finally, whatever happens.
  assert.match(run, /finally \{\s*key\.fill\(0\)/);
  // An off setting asks nothing; every Portal forgetting its key removes the Keystore item and the schedule.
  assert.match(run, /if \(!setting\.on\)/);
  assert.match(
    run,
    /wrapKeyGone[\s\S]*?NoticeWrapKey\.delete\(context\)[\s\S]*?NoticeScheduler\.cancel\(context\)/,
  );
  // A phone that is not ready is retried, never treated as "off" or "no key".
  assert.match(run, /storageReady\(context\)\) return Next\.RETRY/);
  assert.match(run, /NoticeWrapKey\.Read\.Unavailable -> return Next\.RETRY/);
});

test("the schedule is hourly, unique, network-only and needs no Google service", async () => {
  const scheduler = strip(kotlin["NoticeScheduler.kt"]);
  assert.match(
    scheduler,
    /PeriodicWorkRequest\.Builder\(NoticeWorker::class\.java, 60, TimeUnit\.MINUTES, 15, TimeUnit\.MINUTES\)/,
  );
  assert.match(scheduler, /ExistingPeriodicWorkPolicy\.KEEP/);
  assert.match(scheduler, /NetworkType\.CONNECTED/);
  const gradle = await readFile(
    "src-tauri/android-trust/android/build.gradle.kts",
    "utf8",
  );
  assert.match(
    gradle,
    /implementation\("androidx\.work:work-runtime:2\.9\.1"\)/,
  );
  assert.doesNotMatch(
    gradle,
    /play-services|firebase|com\.google\.android\.gms/,
  );
  const rules = await readFile(
    "src-tauri/android-trust/android/consumer-rules.pro",
    "utf8",
  );
  assert.match(
    rules,
    /-keep class ca\.carlos\.mycarlos\.trust\.NoticeWorker \{ \*; \}/,
  );
});

test("the library asks for no permission but the notification one", async () => {
  const manifest = await readFile(
    "src-tauri/android-trust/android/src/main/AndroidManifest.xml",
    "utf8",
  );
  const lines = [...manifest.matchAll(/<uses-permission ([^>]*)\/>/g)].map(
    (m) => m[1],
  );
  const name = (line) => /android:name="([^"]+)"/.exec(line)[1];
  const removing = (line) => /tools:node="remove"/.test(line);
  assert.deepEqual(lines.filter((l) => !removing(l)).map(name), [
    "android.permission.POST_NOTIFICATIONS",
  ]);
  // WorkManager's foreground service and its permission are removed in the merge (#422): the worker is
  // never put in the foreground or expedited, so the store build declares no foreground service.
  assert.deepEqual(lines.filter(removing).map(name), [
    "android.permission.FOREGROUND_SERVICE",
  ]);
  assert.match(
    manifest,
    /<service android:name="androidx\.work\.impl\.foreground\.SystemForegroundService" tools:node="remove" \/>/,
  );
  assert.match(manifest, /xmlns:tools="http:\/\/schemas\.android\.com\/tools"/);
  const scheduler = strip(kotlin["NoticeScheduler.kt"]);
  assert.doesNotMatch(scheduler, /setExpedited|setForeground|ForegroundInfo/);
  for (const [file, source] of Object.entries(kotlin))
    assert.doesNotMatch(strip(source), /setForeground|ForegroundInfo/, file);
});

test("the setting is off unless the file says on and names a folder", () => {
  const setting = strip(kotlin["NoticeSetting.kt"]);
  assert.match(setting, /if \(lines\.firstOrNull\(\) != "on"\) return off/);
  assert.match(setting, /if \(dir\.isEmpty\(\)\) off else State\(true, dir\)/);
  assert.match(setting, /noBackupFilesDir/);
});

// The Rust host (`android_notices.rs`, `PluginHost`) talks to the Kotlin plugin by command name; a
// rename on one side only would fail closed at run time ("not connected"), so pin both sides here.
test("the Rust host and the Kotlin plugin agree on the four commands", async () => {
  const rust = await readFile("src-tauri/src/android_notices.rs", "utf8");
  const plugin = strip(await readFile(KOTLIN + "PortalTrustPlugin.kt", "utf8"));
  for (const [constant, command] of [
    ["STATE", "noticeState"],
    ["REQUEST_PERMISSION", "noticeRequestPermission"],
    ["SCHEDULE", "noticeSchedule"],
    ["RUN_NOW", "noticeRunNow"],
  ]) {
    assert.match(rust, new RegExp(`const ${constant}: &str = "${command}";`));
    assert.match(
      plugin,
      new RegExp(`@Command\\s+fun ${command}\\(invoke: Invoke\\)`),
    );
  }
});

test("the notification permission is requested in one place only, and only on turning the switch on", async () => {
  const plugin = strip(await readFile(KOTLIN + "PortalTrustPlugin.kt", "utf8"));
  assert.equal(plugin.match(/requestPermissionForAlias\(/g).length, 1);
  const request = plugin.match(
    /fun noticeRequestPermission\([\s\S]*?\n    \}\n/,
  )[0];
  assert.match(
    request,
    /requestPermissionForAlias\("notices", invoke, "noticePermissionResult"\)/,
  );
  // Earlier phones and phones that already allow notices are not asked.
  assert.match(
    request,
    /Build\.VERSION\.SDK_INT < 33 \|\| NoticeNotifier\.allowed\(/,
  );
  assert.match(
    plugin,
    /Permission\(strings = \[Manifest\.permission\.POST_NOTIFICATIONS\], alias = "notices"\)/,
  );
  assert.match(plugin, /@PermissionCallback\s+fun noticePermissionResult/);
  // Only an allowed phone is a "granted".
  assert.match(
    plugin,
    /if \(NoticeNotifier\.allowed\(activity\.applicationContext\)\) "granted" else "refused"/,
  );
  // Reading the state asks nothing.
  const state = plugin.match(/fun noticeState\([\s\S]*?\n    \}\n/)[0];
  assert.doesNotMatch(state, /requestPermission/);
});

test("turning the check on keeps the choice first and puts the earlier choice back if it cannot be scheduled", async () => {
  const plugin = strip(await readFile(KOTLIN + "PortalTrustPlugin.kt", "utf8"));
  const schedule = plugin.match(/fun noticeSchedule\([\s\S]*?\n    \}\n/)[0];
  const write = schedule.indexOf(
    "NoticeSetting.write(context, true, args.dir)",
  );
  const enable = schedule.indexOf("NoticeScheduler.enable(context)");
  const revert = schedule.indexOf(
    "NoticeSetting.write(context, before.on, before.dir)",
  );
  assert.ok(
    write >= 0 && enable > write && revert > enable,
    "write, then enable, then revert on failure",
  );
  // Off: the choice is kept as off before the job is cancelled.
  assert.match(
    schedule,
    /val kept = NoticeSetting\.write\(context, false, ""\)\s+if \(kept\) NoticeScheduler\.cancel\(context\)/,
  );
  // A malformed call is a failure, never an "on".
  assert.match(
    schedule,
    /catch \(_: Exception\) \{\s*answer\(invoke, "failed"\)/,
  );
});
