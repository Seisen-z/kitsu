import 'package:flutter/material.dart';

import '../core.dart';
import '../downloads.dart';
import '../playback.dart';
import '../format.dart';
import '../screens/downloads.dart';
import '../theme.dart';
import 'ui.dart';

/// Download icon for one episode or movie. Saves it on tap, shows progress, then a check when it is on the phone.
class DownloadButton extends StatelessWidget {
  const DownloadButton({super.key, required this.anime, required this.episode, this.size = 44, this.boxed = false});

  final Json anime;
  final int episode;
  final double size;

  /// Draws it in a square, for the movie page.
  final bool boxed;

  /// The same as tapping the button, for places that offer the download another way.
  Future<void> press(BuildContext context) => _tap(context, downloads.find(anime, episode));

  Future<void> _tap(BuildContext context, Json? d) async {
    if (d != null && d['state'] != 'failed') {
      Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const Scaffold(body: DownloadsScreen())));
      return;
    }
    if (downloads.isPending(anime, episode)) return;
    final what = isMovie(anime) ? '${anime['title']}' : episodeLabel(episode, cinema: isCinema(anime));
    String? magnet;
    if (!isCinema(anime)) {
      // The button spins at once and the lookup runs behind it, so a tap never feels dead.
      downloads.begin(anime, episode);
      showToast(context, 'Starting $what', icon: Icons.download_rounded, duration: const Duration(seconds: 2));
      try {
        final list = await findReleases(anime, episode);
        if (list.isEmpty) {
          if (context.mounted) showToast(context, 'No stream found for this episode yet.', error: true);
          downloads.end(anime, episode);
          return;
        }
        magnet = list.first['magnet'] as String;
        // Streams hold several qualities. Ask which one to save when there is a choice.
        final heights = ((await ask('download_qualities', {'input': magnet}).catchError((_) => <dynamic>[])) as List<dynamic>).cast<int>();
        if (heights.length > 1 && context.mounted) {
          final h = await _pickQuality(context, heights);
          if (h == null) {
            downloads.end(anime, episode);
            return;
          }
          if (h > 0) magnet = '$magnet#q=$h';
        }
      } catch (e) {
        if (context.mounted) showToast(context, friendly(e), error: true);
        downloads.end(anime, episode);
        return;
      }
    } else {
      magnet = await _pickMirror(context);
      if (magnet == null) return;
    }
    downloads.begin(anime, episode);
    if (d != null) await downloads.remove(anime, episode);
    final problem = await downloads.start(anime, episode, magnet);
    downloads.end(anime, episode);
    if (context.mounted) showToast(context, problem ?? 'Downloading $what', error: problem != null, icon: problem == null ? Icons.download_rounded : null);
  }

  /// Asks which picture quality to save. Returns the height, 0 for the best one, or null when dismissed.
  Future<int?> _pickQuality(BuildContext context, List<int> heights) => showModalBottomSheet<int>(
        context: context,
        backgroundColor: surface,
        shape: const RoundedRectangleBorder(borderRadius: BorderRadius.vertical(top: Radius.circular(16))),
        builder: (sheet) => SafeArea(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            const Padding(padding: EdgeInsets.fromLTRB(20, 18, 20, 4), child: Text('Download quality', style: sectionStyle)),
            const Padding(padding: EdgeInsets.fromLTRB(20, 0, 20, 8), child: Text('Higher quality looks sharper and takes more space.', style: TextStyle(color: muted, fontSize: 13))),
            for (final entry in [(0, 'Best available (${heights.first}p)'), for (final h in heights) (h, '${h}p')])
              Tappable(
                autofocus: entry.$1 == 0,
                onTap: () => Navigator.of(sheet).pop(entry.$1),
                child: Padding(padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 14), child: Text(entry.$2, style: const TextStyle(fontSize: 16))),
              ),
            const SizedBox(height: 12),
          ]),
        ),
      );

  /// Lists the mirrors with their sizes, so the viewer chooses what to download. Returns the magnet, or null.
  Future<String?> _pickMirror(BuildContext context) {
    final releasesFuture = findReleases(anime, episode);
    return showModalBottomSheet<String>(
      context: context,
      backgroundColor: surface,
      isScrollControlled: true,
      shape: const RoundedRectangleBorder(borderRadius: BorderRadius.vertical(top: Radius.circular(16))),
      builder: (sheet) => SafeArea(
        child: ConstrainedBox(
          constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(sheet).height * 0.75),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              const Padding(padding: EdgeInsets.fromLTRB(20, 18, 20, 4), child: Text('Choose a mirror to download', style: sectionStyle)),
              const Padding(padding: EdgeInsets.fromLTRB(20, 0, 20, 8), child: Text('Bigger files look sharper and take more space.', style: TextStyle(color: muted, fontSize: 13))),
              Flexible(
                child: FutureBuilder<List<Json>>(
                  future: releasesFuture,
                    builder: (_, s) {
                      if (s.hasError) return Padding(padding: const EdgeInsets.all(20), child: Text(friendly(s.error!), style: const TextStyle(color: muted)));
                      if (!s.hasData) return const Padding(padding: EdgeInsets.all(28), child: Center(child: SizedBox(width: 28, height: 28, child: CircularProgressIndicator(strokeWidth: 3, color: accent))));
                      final list = s.data!;
                      if (list.isEmpty) return const Padding(padding: EdgeInsets.all(20), child: Text('No releases found for this episode yet.', style: TextStyle(color: muted)));
                      return ListView.builder(
                        shrinkWrap: true,
                        itemCount: list.length,
                        itemBuilder: (_, i) {
                          final r = list[i];
                          final mirror = list.take(i + 1).where((m) => m['quality'] == r['quality']).length;
                          final codec = r['codec'] as String?;
                          return Tappable(
                            autofocus: i == 0,
                            onTap: () => Navigator.of(sheet).pop(r['magnet'] as String),
                            child: Padding(
                              padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 13),
                              child: Row(children: [
                                Expanded(child: Text('${r['quality']}  ·  Mirror $mirror${codec != null && codec.isNotEmpty ? '  ·  $codec' : ''}${mirrorTags(r)}', style: const TextStyle(fontSize: 16))),
                                Text(sizeLabel(r['size_bytes'] as num), style: const TextStyle(color: muted, fontSize: 14)),
                              ]),
                            ),
                          );
                        },
                      );
                    },
                  ),
                ),
              const SizedBox(height: 12),
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: downloads,
        builder: (context, _) {
          final d = downloads.find(anime, episode);
          final state = d?['state'] as String?;
          final Widget icon;
          if (d == null && downloads.isPending(anime, episode)) {
            icon = const SizedBox(width: 22, height: 22, child: CircularProgressIndicator(strokeWidth: 2.5, color: accent));
          } else if (state == 'done') {
            icon = const Icon(Icons.download_done_rounded, color: accent, size: 24);
          } else if (state == 'failed') {
            icon = const Icon(Icons.error_outline_rounded, color: accent, size: 24);
          } else if (d != null) {
            final p = (d['progress'] as num).toDouble();
            icon = SizedBox(
              width: 22,
              height: 22,
              child: CircularProgressIndicator(strokeWidth: 2.5, color: accent, backgroundColor: const Color(0x33FFFFFF), value: p > 0 ? p : null),
            );
          } else {
            icon = const Icon(Icons.download_rounded, size: 24);
          }
          return Tappable(
            onTap: () => _tap(context, d),
            child: Container(
              width: size,
              height: size,
              alignment: Alignment.center,
              decoration: boxed ? BoxDecoration(color: field, borderRadius: BorderRadius.circular(12)) : null,
              child: icon,
            ),
          );
        },
      );
}

/// Shows that a video is saved or being saved, without being a button. Nothing when it is neither.
class DownloadMark extends StatelessWidget {
  const DownloadMark({super.key, required this.anime, required this.episode});

  final Json anime;
  final int episode;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: downloads,
        builder: (context, _) {
          final d = downloads.find(anime, episode);
          if (d == null && !downloads.isPending(anime, episode)) return const SizedBox.shrink();
          final p = (d?['progress'] as num?)?.toDouble() ?? 0;
          final Widget icon = switch (d?['state']) {
            'done' => const Icon(Icons.download_done_rounded, size: 18),
            'failed' => const Icon(Icons.error_outline_rounded, size: 18, color: accent),
            _ => Padding(padding: const EdgeInsets.all(2), child: CircularProgressIndicator(strokeWidth: 2, color: Colors.white, value: p > 0 ? p : null)),
          };
          return Container(width: 28, height: 28, padding: const EdgeInsets.all(5), decoration: BoxDecoration(color: const Color(0xCC0E0E0E), borderRadius: BorderRadius.circular(8)), child: icon);
        },
      );
}
