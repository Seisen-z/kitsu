import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:package_info_plus/package_info_plus.dart';
import 'package:path_provider/path_provider.dart';

/// Where new versions are listed. Another address can be built in to try an update without publishing one.
const _releases = String.fromEnvironment('KITSU_RELEASES', defaultValue: 'https://api.github.com/repos/Seisen-z/kitsu/releases?per_page=30');

const _updaterChannel = MethodChannel('kitsu/updater');

/// A newer mobile release on GitHub.
class UpdateInfo {
  const UpdateInfo({required this.version, required this.url});

  final String version;

  /// The APK to download, or the release page when the release has no APK.
  final String url;

  bool get isApk => url.toLowerCase().split('?').first.endsWith('.apk');
}

/// Stops a download that is under way.
class UpdateCancel {
  bool cancelled = false;
}

/// Downloads the update into the app's cache. When the connection drops it carries on from where it was.
/// Returns null when it was cancelled.
Future<File?> downloadUpdate(UpdateInfo info, {required void Function(int received, int total) onProgress, UpdateCancel? cancel}) async {
  final dir = Directory('${(await getTemporaryDirectory()).path}/updates');
  if (await dir.exists()) await dir.delete(recursive: true);
  await dir.create(recursive: true);
  final file = File('${dir.path}/kitsu-${info.version}.apk');
  await fetchWithResume(Uri.parse(info.url), file, onProgress: onProgress, cancel: cancel);
  return cancel?.cancelled ?? false ? null : file;
}

/// Saves [url] to [file]. Each time some more arrived, the tries start over; five in a row without any is a failure.
Future<void> fetchWithResume(Uri url, File file, {required void Function(int received, int total) onProgress, UpdateCancel? cancel, Duration pause = const Duration(seconds: 2)}) async {
  final client = HttpClient()..connectionTimeout = const Duration(seconds: 15);
  var received = 0, total = 0, misses = 0;
  bool stopped() => cancel?.cancelled ?? false;
  try {
    while (!stopped()) {
      final before = received;
      try {
        final req = await client.getUrl(url);
        req.headers.set('User-Agent', 'Kitsu');
        if (received > 0) req.headers.set('Range', 'bytes=$received-');
        final res = await req.close().timeout(const Duration(seconds: 30));
        if (res.statusCode != 200 && res.statusCode != 206) throw HttpException('Download failed (status ${res.statusCode})');
        // A server that does not carry on sends the whole file again.
        if (res.statusCode == 200) received = 0;
        if (res.contentLength > 0) total = received + res.contentLength;
        onProgress(received, total);
        final sink = file.openWrite(mode: received > 0 ? FileMode.append : FileMode.write);
        try {
          await for (final chunk in res.timeout(const Duration(seconds: 30))) {
            if (stopped()) return;
            sink.add(chunk);
            received += chunk.length;
            onProgress(received, total);
          }
        } finally {
          await sink.close();
        }
        if (total == 0 || received >= total) return;
        throw const HttpException('The connection dropped');
      } catch (_) {
        misses = received > before ? 0 : misses + 1;
        if (misses >= 5) rethrow;
        // What reached the disk is what counts.
        received = await file.exists() ? await file.length() : 0;
        await Future<void>.delayed(pause);
      }
    }
  } finally {
    client.close(force: true);
  }
}

/// Hands the file to Android. Kitsu closes when the install succeeds and opens again by itself.
/// [onFailed] gets null when the viewer said no to Android's question, otherwise what went wrong.
Future<void> installUpdate(File file, void Function(String? why) onFailed) async {
  _updaterChannel.setMethodCallHandler((call) async {
    if (call.method == 'installFailed') onFailed(call.arguments as String?);
  });
  try {
    await _updaterChannel.invokeMethod('installApk', {'path': file.path});
  } on PlatformException catch (e) {
    onFailed(e.message ?? 'Android could not install the update');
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
    final req = await client.getUrl(Uri.parse(_releases));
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
