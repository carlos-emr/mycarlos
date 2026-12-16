package ca.carlos.mycarlos.trust

import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.Proxy
import java.net.Socket
import java.net.URL
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory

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
 * - Only the one header Rust names carries the assertion, plus a content type for the JSON body. The
 *   platform's own additions are overridden (#689): an empty `User-Agent` (it would name the phone's
 *   model and build to every Portal), `Accept-Encoding: identity` and `Connection: close`; no cookie
 *   store is consulted (`useCaches` off, and the app installs no `CookieHandler`).
 * - No proxy (#689, NET-07): the connection goes straight to the Portal, as the Rust client's does, so a
 *   Wi-Fi network's proxy never learns which Portals this phone is linked to.
 * - TLS 1.2 or later only (#689, NET-02): Android 7 to 9 still offer TLS 1.0 and 1.1 by default, so
 *   every socket is limited to TLS 1.2 and 1.3. Only the protocol list changes: the sockets come from
 *   the platform's default factory, so the certificate checks above are unchanged.
 * - The URL is the waiting-check path of an `https` Portal with a host and no user name or password in
 *   it (#689); anything else is not sent.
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
            if (url.userInfo != null || url.host.isNullOrEmpty() || url.query != null || url.ref != null) return failed(wire)
            if (!url.path.endsWith(WAITING_PATH)) return failed(wire)
            val opened = url.openConnection(Proxy.NO_PROXY)
            if (opened !is HttpsURLConnection) return failed(wire)
            connection = opened
            connection.sslSocketFactory = Tls12Only(HttpsURLConnection.getDefaultSSLSocketFactory())
            connection.instanceFollowRedirects = false
            connection.useCaches = false
            connection.connectTimeout = CONNECT_MS
            connection.readTimeout = READ_MS
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.setRequestProperty(wire.header, wire.assertion)
            connection.setRequestProperty("Content-Type", "application/json")
            // Overrides what the platform would add (#689): no phone model, no compression, no reuse.
            connection.setRequestProperty("User-Agent", "")
            connection.setRequestProperty("Accept-Encoding", "identity")
            connection.setRequestProperty("Connection", "close")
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

    /** The path every waiting check asks (`portal_client::waiting_api`'s endpoint). */
    private const val WAITING_PATH = "/api/mycarlos/availability/waiting"

    /** The protocols a socket may use: TLS 1.2 and 1.3, whichever of them the phone has. */
    private val ALLOWED_PROTOCOLS = setOf("TLSv1.2", "TLSv1.3")

    /**
     * The platform's default socket factory with every socket limited to TLS 1.2 and 1.3 (#689). It
     * changes the protocol list and nothing else: trust, host names and the app's network security
     * configuration stay the platform's. A socket that would be left with no allowed protocol is closed
     * and refused, so the request fails (status 0) rather than going out over TLS 1.0 or 1.1.
     */
    private class Tls12Only(private val platform: SSLSocketFactory) : SSLSocketFactory() {
        private fun limited(socket: Socket): Socket {
            if (socket is SSLSocket) {
                val allowed = socket.supportedProtocols.filter { it in ALLOWED_PROTOCOLS }
                if (allowed.isEmpty()) {
                    socket.close()
                    throw java.io.IOException("no TLS 1.2 or later")
                }
                socket.enabledProtocols = allowed.toTypedArray()
            }
            return socket
        }

        override fun getDefaultCipherSuites(): Array<String> = platform.defaultCipherSuites
        override fun getSupportedCipherSuites(): Array<String> = platform.supportedCipherSuites
        override fun createSocket(s: Socket?, host: String?, port: Int, autoClose: Boolean): Socket =
            limited(platform.createSocket(s, host, port, autoClose))
        override fun createSocket(host: String?, port: Int): Socket = limited(platform.createSocket(host, port))
        override fun createSocket(host: String?, port: Int, localHost: InetAddress?, localPort: Int): Socket =
            limited(platform.createSocket(host, port, localHost, localPort))
        override fun createSocket(host: InetAddress?, port: Int): Socket = limited(platform.createSocket(host, port))
        override fun createSocket(address: InetAddress?, port: Int, localAddress: InetAddress?, localPort: Int): Socket =
            limited(platform.createSocket(address, port, localAddress, localPort))
        override fun createSocket(): Socket = limited(platform.createSocket())
    }

    /** `Retry-After` as whole seconds, or null (a date form, a negative or a non-number is not used). */
    internal fun retryAfter(value: String?): Long? {
        val text = value?.trim() ?: return null
        if (text.isEmpty() || text.length > 9 || !text.all { it in '0'..'9' }) return null
        return text.toLong()
    }
}
