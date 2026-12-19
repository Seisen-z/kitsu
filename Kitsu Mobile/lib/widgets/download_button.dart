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

  Future<void> _tap(BuildContext context, Json? d) async {
    final messenger = ScaffoldMessenger.of(context);
    if (d != null && d['state'] != 'failed') {
      Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const DownloadsScreen()));
      return;
    }
    messenger.hideCurrentSnackBar();
    String? magnet;
    if (!isCinema(anime)) {
      try {
        final list = await findReleases(anime, episode);
        if (list.isEmpty) {
          messenger.showSnackBar(const SnackBar(content: Text('No stream found for this episode yet.')));
          return;
        }
        magnet = list.first['magnet'] as String;
      } catch (e) {
        messenger.showSnackBar(SnackBar(content: Text(friendly(e))));
        return;
      }
    } else {
      magnet = await _pickMirror(context);
      if (magnet == null) return;
    }
    if (d != null) await downloads.remove(anime, episode);
    final problem = await downloads.start(anime, episode, magnet);
    messenger.showSnackBar(SnackBar(content: Text(problem ?? 'Downloading ${isMovie(anime) ? anime['title'] : episodeLabel(episode, cinema: isCinema(anime))}')));
  }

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
          if (state == 'done') {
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
