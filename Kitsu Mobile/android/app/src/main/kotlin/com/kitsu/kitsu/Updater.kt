package com.kitsu.kitsu

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.core.app.NotificationCompat
import java.io.File

/**
 * Installs a downloaded update from inside the app and opens Kitsu again afterwards.
 * Android itself asks "Install?" once. On Android 12 and later, updates after the first one need no question.
 */
object Updater {
    private const val PREFS = "kitsu_updater"
    private const val RESTART = "restart_until"
    private const val NOTE = 900003
    const val STATUS = "com.kitsu.kitsu.INSTALL_STATUS"

    /** Told when the install did not go through: null when the viewer said no, otherwise what went wrong. */
    var onFailed: ((String?) -> Unit)? = null

    fun install(context: Context, file: File) {
        val installer = context.packageManager.packageInstaller
        // A session left over from an update that was cut off only takes up space.
        installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        params.setAppPackageName(context.packageName)
        params.setSize(file.length())
        if (Build.VERSION.SDK_INT >= 31) {
            params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val id = installer.createSession(params)
        try {
            installer.openSession(id).use { session ->
                session.openWrite("kitsu.apk", 0, file.length()).use { out ->
                    file.inputStream().use { it.copyTo(out, 1 shl 16) }
                    session.fsync(out)
                }
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
                val status = PendingIntent.getBroadcast(context, id, Intent(context, InstallStatusReceiver::class.java).setAction(STATUS), flags)
                expectRestart(context, true)
                session.commit(status.intentSender)
            }
        } catch (e: Exception) {
            expectRestart(context, false)
            runCatching { installer.abandonSession(id) }
            throw e
        }
    }

    fun failed(context: Context, message: String?) {
        expectRestart(context, false)
        Handler(Looper.getMainLooper()).post { onFailed?.invoke(message) }
    }

    /** Remembers, over the restart, that this update was started from inside the app. */
    private fun expectRestart(context: Context, on: Boolean) {
        val until = if (on) System.currentTimeMillis() + 30 * 60 * 1000 else 0L
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putLong(RESTART, until).commit()
    }

    /** Opens the new version, but only after an update that the viewer started in the app. */
    fun reopen(context: Context) {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val wanted = prefs.getLong(RESTART, 0L) > System.currentTimeMillis()
        expectRestart(context, false)
        if (!wanted) return
        File(context.cacheDir, "updates").deleteRecursively()
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName)
            ?: context.packageManager.getLeanbackLaunchIntentForPackage(context.packageName) ?: return
        open.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        // Android 10 and later may not let an app open itself, so there is also something to tap. It goes away on opening.
        if (Build.VERSION.SDK_INT >= 29) runCatching { notifyUpdated(context, open) }
        runCatching { context.startActivity(open) }
    }

    fun clearNote(context: Context) {
        (context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager)?.cancel(NOTE)
    }

    private fun notifyUpdated(context: Context, open: Intent) {
        val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        manager.createNotificationChannel(NotificationChannel("updates", "App updates", NotificationManager.IMPORTANCE_HIGH))
        val tap = PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        manager.notify(
            NOTE,
            NotificationCompat.Builder(context, "updates")
                .setSmallIcon(R.mipmap.ic_launcher)
                .setContentTitle("Kitsu is updated")
                .setContentText("Tap to open it again.")
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .setContentIntent(tap)
                .setAutoCancel(true)
                .build(),
        )
    }
}

/** Hears from Android how the install is going. */
class InstallStatusReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Updater.STATUS) return
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val ask = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
                try {
                    context.startActivity(ask!!.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                } catch (e: Exception) {
                    Updater.failed(context, "Android could not open its installer")
                }
            }
            PackageInstaller.STATUS_SUCCESS -> {}
            PackageInstaller.STATUS_FAILURE_ABORTED -> Updater.failed(context, null)
            PackageInstaller.STATUS_FAILURE_CONFLICT, PackageInstaller.STATUS_FAILURE_INCOMPATIBLE ->
                Updater.failed(context, "This copy of Kitsu cannot be updated over. Install the new version by hand once")
            PackageInstaller.STATUS_FAILURE_STORAGE -> Updater.failed(context, "There is not enough free space")
            else -> Updater.failed(context, "Android could not install the update")
        }
    }
}

/** Runs in the new version, right after it replaced the old one. */
class UpdatedReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) Updater.reopen(context)
    }
}
