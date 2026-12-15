package ca.carlos.mycarlos.trust

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/**
 * One run of the periodic check (#643): everything the worker does, in order, with no WorkManager type
 * in it, so a push wake-up, the debug "Check now" and the hourly job all run exactly this.
 *
 * 1. Read the choice; off (or unreadable) means nothing runs and nothing is asked.
 * 2. Read the wrap key from the Keystore ([NoticeWrapKey.get]); no key, or a damaged one, means nothing
 *    to ask with; the Keystore not being ready (before the first unlock after a boot) means "try again".
 * 3. [NoticeCheck.prepare]: the signed requests of the Portals due now. Rust decides everything with
 *    meaning (which Portals, the backoff, the keys).
 * 4. Send each over [NoticeHttp] and collect `{linkId, status, body, retryAfter}`.
 * 5. [NoticeCheck.finish]: what to do (show the notice, whether the Keystore item is to go).
 * 6. Wipe the key bytes.
 *
 * It opens no vault, reads no document and sends nothing that names a clinic, person or document; the
 * only secret in this process is the 32-byte wrap key, held for the length of the run.
 */
internal object NoticeRun {
    /** What the caller (the worker) does next. */
    enum class Next {
        /** Finished for now: wait for the next scheduled run. */
        DONE,

        /** The phone was not ready (storage or Keystore locked): try again soon. */
        RETRY,
    }

    fun once(context: Context): Next {
        if (!NoticeSetting.storageReady(context)) return Next.RETRY
        val setting = NoticeSetting.read(context)
        if (!setting.on) {
            // The choice is off (or was never made): a stray schedule is not ours to keep.
            NoticeScheduler.cancel(context)
            return Next.DONE
        }
        val key = when (val read = NoticeWrapKey.get(context)) {
            is NoticeWrapKey.Read.Key -> read.bytes
            NoticeWrapKey.Read.Unavailable -> return Next.RETRY
            // Nothing was ever kept, or what is kept does not open: there is nothing to ask with.
            NoticeWrapKey.Read.None, NoticeWrapKey.Read.Damaged -> return Next.DONE
        }
        try {
            val now = System.currentTimeMillis() / 1000
            val mayRun = !NoticeProcess.inFront()
            val prepared = JSONObject(NoticeCheck.prepare(setting.dir, key, now, mayRun))
            val asOf = prepared.getLong("now")
            val requests = prepared.getJSONArray("requests")
            val results = JSONArray()
            for (index in 0 until requests.length()) {
                val request = requests.getJSONObject(index)
                val answer = NoticeHttp.send(
                    NoticeHttp.Wire(
                        linkId = request.getString("linkId"),
                        url = request.getString("url"),
                        method = request.getString("method"),
                        header = request.getString("header"),
                        assertion = request.getString("assertion"),
                        body = request.getString("body"),
                        maxReply = request.getInt("maxReply"),
                    ),
                )
                val result = JSONObject()
                    .put("linkId", answer.linkId)
                    .put("status", answer.status)
                    .put("body", answer.body)
                // Rust's field is optional: leave it out when the Portal did not say.
                answer.retryAfter?.let { result.put("retryAfter", it) }
                results.put(result)
            }
            val finished = JSONObject(NoticeCheck.finish(setting.dir, key, asOf, mayRun, results.toString()))
            if (finished.optBoolean("announce")) NoticeNotifier.show(context, finished.optString("unlockBy"))
            if (finished.optBoolean("wrapKeyGone")) {
                // Every Portal forgot its key: the Keystore item goes, and so does the schedule (turning
                // the notices on again makes new keys and a new item).
                NoticeWrapKey.delete(context)
                NoticeScheduler.cancel(context)
            }
            return Next.DONE
        } finally {
            key.fill(0)
        }
    }
}
