package ca.carlos.mycarlos.trust

/**
 * The two native calls of the periodic "is anything waiting?" worker (part of #643), implemented in
 * the app's own library (`src-tauri/src/android_trust.rs`, over `worker_check.rs`). The worker is a
 * cold process with no Tauri and no vault:
 *
 * 1. read the wrap key from the Keystore ([NoticeWrapKey.get]; nothing on "none", "damaged" or
 *    "unavailable");
 * 2. [prepare]: the signed requests of the Portals that are due, as JSON;
 * 3. send each one over `HttpsURLConnection` (https only, no redirect, the one header, at most
 *    `maxReply` bytes: the phone's own certificate checks apply) and collect
 *    `{linkId, status, body, retryAfter}` (`status` 0 if it did not complete);
 * 4. [finish]: what to do (show the notice, when to run next, whether the Keystore item is to go);
 * 5. wipe the key bytes (`fill(0)`).
 *
 * The worker itself, the notice and the scheduling are the next pieces: until they exist nothing calls
 * this. A push message would be one more reason to run the same worker once (see `waiting_check.rs`).
 */
internal object NoticeCheck {
    init {
        // The app's own library: in a cold process nothing has loaded it yet. (Loading the whole
        // library costs startup time and memory; moving these two calls into a library of their own
        // is the planned follow-up, and changes only this name.)
        System.loadLibrary("mycarlos_tauri_poc_lib")
    }

    /** JSON `{now, requests: [{linkId, url, method, header, assertion, body, maxReply}]}`. */
    @JvmStatic
    external fun prepare(dir: String, wrapKey: ByteArray, now: Long, mayRun: Boolean): String

    /** JSON `{announce, waiting, asked, gone, nextDueSecs, wrapKeyGone, failed}`; `now` is the one `prepare` returned. */
    @JvmStatic
    external fun finish(dir: String, wrapKey: ByteArray, now: Long, mayRun: Boolean, results: String): String
}
