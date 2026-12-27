import 'package:flutter/material.dart';

import 'core.dart';
import 'format.dart';
import 'screens/details.dart';
import 'screens/player.dart';

/// Bumped when a video is closed, so lists such as Last watched refresh.
final watchedChanged = ValueNotifier<int>(0);

/// The single entry point for playing something. Every Play button and episode
/// row calls this. [episode] is the core's episode number (for movies, 1).
void playEpisode(BuildContext context, Json anime, int episode) {
  Navigator.of(context).push(PageRouteBuilder(
    opaque: true,
    transitionDuration: const Duration(milliseconds: 200),
    pageBuilder: (_, _, _) => PlayerScreen(anime: anime, episode: episode),
    transitionsBuilder: (_, a, _, child) => FadeTransition(opacity: a, child: child),
  ));
}

/// Plays from a list that is not the title's own page (Last watched, Downloads). The title's page goes
/// underneath the player, so Back lands there and not on the list it came from.
void playFromList(BuildContext context, Json anime, int episode) {
  Navigator.of(context).push(PageRouteBuilder(
    opaque: true,
    transitionDuration: Duration.zero,
    reverseTransitionDuration: Duration.zero,
    pageBuilder: (_, _, _) => DetailsScreen(summary: anime),
  ));
  playEpisode(context, anime, episode);
}

/// The format the viewer prefers for movies and shows: H.264 plays everywhere and is the default.
Future<String> preferredCodec() async => (await ask('get_setting', {'key': 'codec'}) as String?) == 'H.265' ? 'H.265' : 'H.264';

/// Releases of the chosen codec. Lists with no codec info (anime) pass through. When the title has none of the
/// chosen codec, everything it has is shown instead of an empty list. Same rule as the PC app.
List<Json> byCodec(List<Json> list, String codec) {
  if (!list.any((c) => (c['codec'] as String?)?.isNotEmpty == true)) return list;
  // Releases that do not name a codec stay in the list with the chosen one.
  final chosen = list.where((c) => c['codec'] == codec || (c['codec'] as String?)?.isNotEmpty != true).toList();
  return chosen.isNotEmpty ? chosen : list;
}

String _mirrorKey(Json anime, int episode) => 'mirror-${anime['id']}-$episode';

/// The magnet last used for an episode, so it opens the same way next time.
Future<String?> savedMirror(Json anime, int episode) async {
  final v = await ask('get_setting', {'key': _mirrorKey(anime, episode)}) as String?;
  return (v == null || v.isEmpty) ? null : v;
}

Future<void> saveMirror(Json anime, int episode, String magnet) =>
    ask('set_setting', {'key': _mirrorKey(anime, episode), 'value': magnet});

/// What to warn about in a mirror list: a raw has no subtitles, and a batch's size is the whole season's.
String mirrorTags(Json r) {
  final tags = (r['subtitles'] as List<dynamic>? ?? const []).where((t) => t == 'Raw' || t == 'Batch');
  return tags.map((t) => t == 'Raw' ? '  ·  No subtitles' : '  ·  Season pack').join();
}

/// All releases for one episode in the viewer's codec, best first.
Future<List<Json>> findReleases(Json anime, int episode) async {
  final all = ((await ask('releases', {'anime': anime, 'episode': episode})) as List<dynamic>).cast<Json>();
  final list = byCodec(all, await preferredCodec());
  return isCinema(anime) ? autoOrder(list) : list;
}

const _autoQualities = ['1080p', '720p', '2160p', '480p', '360p'];

/// The order Auto tries movie and TV releases in: 1080p, then 720p, then 4K. Inside a quality, files that play
/// easily (MP4, H.264) come before HEVC, remux, HDR, Dolby Vision and DTS.
List<Json> autoOrder(List<Json> list) {
  final hard = RegExp(r'hevc|x265|h\.?265|\bav1\b|truehd|remux|\bdv\b|dolby vision|hdr|10.?bit|dts', caseSensitive: false);
  final mp4 = RegExp('mp4', caseSensitive: false);
  int score(Json c) {
    final q = _autoQualities.indexOf(c['quality'] as String? ?? '');
    final label = c['label'] as String? ?? '';
    return (q == -1 ? _autoQualities.length : q) * 10 + (hard.hasMatch(label) ? 5 : 0) + (mp4.hasMatch(label) ? -2 : 0);
  }

  final indexed = [for (var i = 0; i < list.length; i++) (i, list[i])];
  indexed.sort((a, b) {
    final d = score(a.$2) - score(b.$2);
    return d != 0 ? d : a.$1 - b.$1;
  });
  return [for (final e in indexed) e.$2];
}
