import 'dart:convert';
import 'dart:io';

import 'package:package_info_plus/package_info_plus.dart';

/// A newer mobile release on GitHub.
class UpdateInfo {
  const UpdateInfo({required this.version, required this.url});

  final String version;

  /// The APK to download, or the release page when the release has no APK.
  final String url;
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
      final apk = (r['assets'] as List<dynamic>? ?? const []).cast<Map<String, dynamic>>().where((a) => (a['name'] as String? ?? '').endsWith('.apk')).firstOrNull;
      best = UpdateInfo(version: version, url: (apk?['browser_download_url'] ?? r['html_url']) as String);
    }
    return best;
  } finally {
    client.close();
  }
}
