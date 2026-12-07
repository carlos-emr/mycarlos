# The plugin entry, and the verifier's Kotlin half: R8 cannot see the JNI calls into it, so it
# must be kept by name (the crate's own instruction).
-keep class ca.carlos.mycarlos.trust.PortalTrustPlugin { *; }
# The periodic worker's two native calls (`NoticeCheck.prepare` / `finish`): found by name from the
# app library's JNI symbols.
-keep class ca.carlos.mycarlos.trust.NoticeCheck { *; }
# WorkManager creates the periodic check's worker by its class name (kept in its own database), so
# R8 must not rename or remove it.
-keep class ca.carlos.mycarlos.trust.NoticeWorker { *; }
# The plugin's command argument class is filled in by reflection (Tauri's `parseArgs`).
-keep class ca.carlos.mycarlos.trust.NoticeWrapKeyArgs { *; }
-keep class ca.carlos.mycarlos.trust.NoticeScheduleArgs { *; }
-keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }
