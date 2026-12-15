package ca.carlos.mycarlos.trust

import java.net.HttpURLConnection
import java.net.URL
import javax.net.ssl.HttpsURLConnection

/**
 * Sends the ONE signed question of the periodic check (#643) and reads the answer, nothing more.
 *
 * What it will and will not do, because the request comes from Rust's signing and goes to a clinic's
 * Portal, and this is the only network code of the check:
 *
 * - `https` only: anything else is not sent (status 0). The certificate checks are the phone's own
 *   (`HttpsURLConnection` and the app's network security configuration: the system authorities in a
 *   release build, the FAKE test root also in a debug build); this code installs no trust manager and no
 *   host-name verifier of its own.
 * - No redirect is followed (a Portal that redirects is a failure, not a place to send the signed
 *   assertion to).
 * - Only the one header Rust names carries the assertion, plus a content type for the JSON body.
 * - At most `maxReply` bytes of the reply are read (one more is read, so the caller can tell "longer
 *   than allowed" from "exactly allowed"; Rust treats a longer body as a failure).
 * - Time-boxed (connect and read), never logs a value, and never throws: any failure is status 0.
 *
 * It asks one Portal at a time; the worker calls it once per request.
 */
internal object NoticeHttp {
    private const val CONNECT_MS = 15_000
    private const val READ_MS = 15_000

    /** One request, as `NoticeCheck.prepare` returns it. */
    class Wire(
        val linkId: String,
        val url: String,
        val method: String,
        val header: String,
        val assertion: String,
        val body: String,
        val maxReply: Int,
    )

    /** What came back: `status` is 0 when the request did not complete. */
    class Answer(val linkId: String, val status: Int, val body: String, val retryAfter: Long?)

    private fun failed(wire: Wire) = Answer(wire.linkId, 0, "", null)

    fun send(wire: Wire): Answer {
        var connection: HttpsURLConnection? = null
        try {
            if (wire.method != "POST" || wire.maxReply < 0 || wire.maxReply > 4096) return failed(wire)
            val url = URL(wire.url)
            if (url.protocol != "https") return failed(wire)
            val opened = url.openConnection()
            if (opened !is HttpsURLConnection) return failed(wire)
            connection = opened
            connection.instanceFollowRedirects = false
            connection.useCaches = false
            connection.connectTimeout = CONNECT_MS
            connection.readTimeout = READ_MS
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.setRequestProperty(wire.header, wire.assertion)
            connection.setRequestProperty("Content-Type", "application/json")
            // Ask for the earliest expiry too (#726), as the desktop does (`WAITING_EXPIRY_OPT_IN`).
            connection.setRequestProperty("X-MyCarlos-Waiting-Expiry", "1")
            val payload = wire.body.toByteArray(Charsets.UTF_8)
            connection.setFixedLengthStreamingMode(payload.size)
            connection.outputStream.use { it.write(payload) }
            val status = connection.responseCode
            val stream = if (status >= HttpURLConnection.HTTP_BAD_REQUEST) connection.errorStream else connection.inputStream
            val body = stream?.use { readUpTo(it, wire.maxReply + 1) } ?: ""
            return Answer(wire.linkId, status, body, retryAfter(connection.getHeaderField("Retry-After")))
        } catch (_: Exception) {
            return failed(wire)
        } finally {
            connection?.disconnect()
        }
    }

    /** At most `limit` bytes of `stream`, as text (a reply that is not UTF-8 text is a failure to Rust, which sees the bytes' length). */
    private fun readUpTo(stream: java.io.InputStream, limit: Int): String {
        val out = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(256)
        while (out.size() < limit) {
            val n = stream.read(buffer, 0, minOf(buffer.size, limit - out.size()))
            if (n < 0) break
            out.write(buffer, 0, n)
        }
        return String(out.toByteArray(), Charsets.UTF_8)
    }

    /** `Retry-After` as whole seconds, or null (a date form, a negative or a non-number is not used). */
    internal fun retryAfter(value: String?): Long? {
        val text = value?.trim() ?: return null
        if (text.isEmpty() || text.length > 9 || !text.all { it in '0'..'9' }) return null
        return text.toLong()
    }
}
