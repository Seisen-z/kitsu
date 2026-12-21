import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:package_info_plus/package_info_plus.dart';
import 'package:path_provider/path_provider.dart';

import 'alerts.dart';

const _updaterChannel = MethodChannel('kitsu/updater');

/// A newer mobile release on GitHub.
class UpdateInfo {
  const UpdateInfo({required this.version, required this.url});

  final String version;

  /// The APK to download, or the release page when the release has no APK.
  final String url;

  bool get isApk => url.toLowerCase().split('?').first.endsWith('.apk');
}

/// Downloads the update APK into the app cache, shows ongoing progress in the notification shade,
/// and launches the Android package installer when complete.
Future<void> downloadAndInstallUpdate(
  UpdateInfo info, {
  void Function(int received, int total)? onProgress,
}) async {
  final dir = Directory('${(await getTemporaryDirectory()).path}/updates');
  if (!await dir.exists()) await dir.create(recursive: true);
  final file = File('${dir.path}/kitsu-${info.version}.apk');
  if (await file.exists()) await file.delete();

  final client = HttpClient()..connectionTimeout = const Duration(seconds: 15);
  try {
    final req = await client.getUrl(Uri.parse(info.url));
    req.headers.set('User-Agent', 'Kitsu');
    final res = await req.close().timeout(const Duration(seconds: 30));
    if (res.statusCode != 200) {
      throw HttpException('Download failed (status ${res.statusCode})');
    }
    final total = res.contentLength > 0 ? res.contentLength : 0;
    var received = 0;
    var lastNotifyAt = DateTime.fromMillisecondsSinceEpoch(0);
    var lastPct = -1;
    await showUpdateProgress(info.version, 0, total);
    onProgress?.call(0, total);

    final sink = file.openWrite();
    try {
      await for (final chunk in res) {
        sink.add(chunk);
        received += chunk.length;
        onProgress?.call(received, total);
        final now = DateTime.now();
        final pct = total > 0 ? ((received * 100) ~/ total).clamp(0, 100) : -1;
        if (pct != lastPct && now.difference(lastNotifyAt) >= const Duration(milliseconds: 300)) {
          lastPct = pct;
          lastNotifyAt = now;
          await showUpdateProgress(info.version, received, total);
        }
      }
      await sink.flush();
    } finally {
      await sink.close();
    }
    await showUpdateDone(info.version);
    await _updaterChannel.invokeMethod('installApk', {'path': file.path});
  } catch (e) {
    await showUpdateDone(info.version, error: 'Could not download update.');
    rethrow;
  } finally {
    client.close();
  }
}

/// The app version the phone is running, such as `1.0.0`.
Future<String> installedVersion() async => (await PackageInfo.fromPlatform()).version;

List<int> _parts(String v) => v.split(RegExp(r'[^0-9]+')).where((p) => p.isNotEmpty).map(int.parse).toList();

/// True when `a` is a newer version than `b`.
bool isNewer(String a, String b) {
  final x = _parts(a), y = _parts(b);
  for (var i = 0; i < 3; i++) {
    final p = i < x.length ? x[i] : 0, q = i < y.length ? y[i] : 0;
    if (p != q) return p > q;
  }
  return false;
}

/// Looks for a mobile release (tag `mobile-vX.Y.Z`) newer than the installed app. Null when this app is current.
/// Throws when GitHub cannot be reached.
Future<UpdateInfo?> checkForUpdate() async {
  final mine = await installedVersion();
  final client = HttpClient()..connectionTimeout = const Duration(seconds: 10);
  try {
    final req = await client.getUrl(Uri.parse('https://api.github.com/repos/Seisen-z/kitsu/releases?per_page=30'));
    req.headers.set('Accept', 'application/vnd.github+json');
    req.headers.set('User-Agent', 'Kitsu');
    final res = await req.close().timeout(const Duration(seconds: 20));
    if (res.statusCode != 200) throw HttpException('GitHub answered ${res.statusCode}');
    final releases = (jsonDecode(await res.transform(utf8.decoder).join()) as List<dynamic>).cast<Map<String, dynamic>>();
    UpdateInfo? best;
    for (final r in releases) {
      final tag = r['tag_name'] as String? ?? '';
      if (r['draft'] == true || !tag.startsWith('mobile-v')) continue;
      final version = tag.substring('mobile-v'.length);
      if (!isNewer(version, mine) || (best != null && !isNewer(version, best.version))) continue;
      final apk = (r['assets'] as List<dynamic>? ?? const []).cast<Map<String, dynamic>>().where((a) => Platform.isAndroid && (a['name'] as String? ?? '').endsWith('.apk')).firstOrNull;
      best = UpdateInfo(version: version, url: (apk?['browser_download_url'] ?? r['html_url']) as String);
    }
    return best;
  } finally {
    client.close();
  }
}
