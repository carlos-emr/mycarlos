package ca.carlos.mycarlos.trust

import android.content.Context
import android.os.UserManager
import java.io.File

/**
 * The patient's choice for the periodic "is a new document waiting?" check (#643), kept where the
 * worker can read it with the app closed and no Tauri: one small file in the app's no-backup folder.
 *
 * Two lines: `on` or `off`, then (when on) the folder that holds `notice-keys.v1`, which only the
 * running app knows (its data folder) and writes here when the switch is turned on. The worker hands
 * it to Rust as it is. It holds no secret: the notice keys stay sealed in that folder and the wrap key
 * stays in the Keystore.
 *
 * Off by default: a missing, cut or unreadable file is "off", so nothing ever runs by accident. The
 * file is replaced as a whole (written aside, then renamed), so a reader sees the old choice or the
 * new one, never a half. It is in the no-backup folder, so a restore onto another phone finds it off.
 */
internal object NoticeSetting {
    private const val FILE = "notice-setting.v1"

    /** What the file says. `dir` is empty unless `on`. */
    class State(val on: Boolean, val dir: String)

    private fun file(context: Context) = File(context.noBackupFilesDir, FILE)

    /**
     * False before the phone's first unlock after a boot: credential-encrypted storage is not there
     * yet, so a missing file would mean nothing (not "off"). A worker that wakes early tries again later.
     */
    fun storageReady(context: Context): Boolean {
        val users = context.getSystemService(UserManager::class.java)
        return users == null || users.isUserUnlocked
    }

    @Synchronized
    fun read(context: Context): State {
        val off = State(false, "")
        val lines = try {
            val f = file(context)
            if (!f.exists()) return off
            f.readText(Charsets.UTF_8).split("\n")
        } catch (_: Exception) {
            return off
        }
        if (lines.firstOrNull() != "on") return off
        val dir = lines.getOrNull(1)?.trim().orEmpty()
        // A choice that names no folder cannot be run: off.
        return if (dir.isEmpty()) off else State(true, dir)
    }

    /** Keeps the choice. False when it could not be kept (the caller then says the switch did not change). */
    @Synchronized
    fun write(context: Context, on: Boolean, dir: String): Boolean {
        if (on && dir.isBlank()) return false
        if (!storageReady(context)) return false
        return try {
            val target = file(context)
            val aside = File(target.parentFile, "$FILE.new")
            aside.writeText(if (on) "on\n${dir.trim()}\n" else "off\n", Charsets.UTF_8)
            aside.renameTo(target)
        } catch (_: Exception) {
            false
        }
    }
}
