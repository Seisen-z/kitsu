package com.kitsu.kitsu

import android.app.UiModeManager
import android.content.pm.PackageManager
import android.content.res.Configuration
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File
import kotlin.concurrent.thread

class MainActivity : FlutterActivity() {
    private fun isTelevision(): Boolean {
        val uiMode = getSystemService(UI_MODE_SERVICE) as? UiModeManager
        if (uiMode?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION) return true
        val pm = packageManager
        return pm.hasSystemFeature(PackageManager.FEATURE_LEANBACK) ||
            pm.hasSystemFeature("amazon.hardware.fire_tv")
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "kitsu/device")
            .setMethodCallHandler { call, result ->
                if (call.method == "isTv") {
                    result.success(isTelevision())
                } else {
                    result.notImplemented()
                }
            }
        Updater.clearNote(this)
        val updater = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "kitsu/updater")
        Updater.onFailed = { updater.invokeMethod("installFailed", it) }
        updater.setMethodCallHandler { call, result ->
            if (call.method != "installApk") return@setMethodCallHandler result.notImplemented()
            val path = call.argument<String>("path")
            if (path.isNullOrEmpty()) return@setMethodCallHandler result.error("INVALID_ARGS", "Missing APK path", null)
            // Copying the file takes a few seconds on a TV, so it happens off the main thread.
            thread {
                try {
                    Updater.install(applicationContext, File(path))
                    runOnUiThread { result.success(true) }
                } catch (e: Exception) {
                    runOnUiThread { result.error("INSTALL_FAILED", "Android could not install the update", null) }
                }
            }
        }
    }
}
