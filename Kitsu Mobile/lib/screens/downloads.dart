import 'package:flutter/material.dart';

import '../core.dart';
import '../downloads.dart';
import '../playback.dart';
import '../format.dart';
import '../theme.dart';
import '../tv.dart';
import '../widgets/ui.dart';

/// Everything saved on the phone, and what is downloading now.
class DownloadsScreen extends StatefulWidget {
  const DownloadsScreen({super.key});

  @override
  State<DownloadsScreen> createState() => _DownloadsScreenState();
}

class _DownloadsScreenState extends State<DownloadsScreen> {
  @override
  void initState() {
    super.initState();
    downloads.refresh();
  }

  @override
  Widget build(BuildContext context) => SafeArea(
        bottom: false,
        child: ListenableBuilder(
          listenable: downloads,
          builder: (context, _) {
            final empty = downloads.items.isEmpty;
            final header = [
              const Text('Downloads', style: TextStyle(fontSize: 28, fontWeight: FontWeight.w700, letterSpacing: -0.4)),
              const SizedBox(height: 4),
              const Text('Watch these without internet.', style: TextStyle(color: muted)),
              const SizedBox(height: 10),
              const _FolderLine(),
            ];
            if (empty) {
              return Padding(
                padding: const EdgeInsets.fromLTRB(pagePad, 16, pagePad, 0),
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  ...header,
                  Expanded(
                    child: Center(
                      child: Padding(
                        padding: EdgeInsets.only(bottom: navClearance(context)),
                        child: Column(mainAxisSize: MainAxisSize.min, children: [
                          Image.asset('assets/mascot/sleep.png', width: 190),
                          const SizedBox(height: 20),
                          const Text('Nothing downloaded yet', style: TextStyle(fontSize: 18, fontWeight: FontWeight.w700)),
                          const SizedBox(height: 8),
                          Text(
                            isTv
                                ? 'Open a title and hold OK on an episode, or choose Download on a movie. It will show up here, ready to watch offline.'
                                : 'Tap the download icon on an episode or a movie and it will show up here, ready to watch offline.',
                            textAlign: TextAlign.center,
                            style: const TextStyle(color: muted, height: 1.4),
                          ),
                        ]),
                      ),
                    ),
                  ),
                ]),
              );
            }
            return ListView(
              padding: EdgeInsets.fromLTRB(pagePad, 16, pagePad, navClearance(context)),
              children: [
                ...header,
                const SizedBox(height: 12),
                for (final d in downloads.items) _Row(item: d, onChanged: downloads.refresh),
              ],
            );
          },
        ),
      );
}

/// One download: poster, name, progress or size, and a delete button.
class _Row extends StatelessWidget {
  const _Row({required this.item, required this.onChanged});

  final Json item;
  final VoidCallback onChanged;

  @override
  Widget build(BuildContext context) {
    final a = item['anime'] as Json;
    final episode = item['episode'] as int;
    final state = item['state'] as String;
    final progress = (item['progress'] as num).toDouble();
    final done = state == 'done';
    final total = (item['total'] as num).toInt();
    final bytes = (item['bytes'] as num).toInt();
    final note = switch (state) {
      'done' => 'Saved  ·  ${sizeLabel(total)}',
      'failed' => (item['message'] as String?) ?? 'Could not download',
      'starting' => 'Starting',
      _ => '${(progress * 100).round()}%  ·  ${sizeLabel(bytes)} of ${sizeLabel(total)}',
    };
    final label = isMovie(a) ? null : episodeLabel(episode, cinema: isCinema(a));
    return Row(children: [
      Expanded(child: Tappable(
      onTap: done ? () => playEpisode(context, a, episode) : null,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: Row(children: [
          ClipRRect(borderRadius: BorderRadius.circular(10), child: SizedBox(width: 60, height: 86, child: Art(a['cover_url'] as String?))),
          const SizedBox(width: 14),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(a['title'] as String, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600, height: 1.2)),
              if (label != null) Padding(padding: const EdgeInsets.only(top: 2), child: Text(label, style: const TextStyle(color: muted, fontSize: 13))),
              const SizedBox(height: 6),
              if (!done && state != 'failed')
                ClipRRect(borderRadius: BorderRadius.circular(2), child: LinearProgressIndicator(value: progress > 0 ? progress : null, minHeight: 3, backgroundColor: const Color(0x33FFFFFF), color: accent)),
              Padding(padding: const EdgeInsets.only(top: 4), child: Text(note, style: TextStyle(color: state == 'failed' ? accent : muted, fontSize: 13))),
            ]),
          ),
          if (done) const Padding(padding: EdgeInsets.only(left: 6), child: Icon(Icons.play_arrow_rounded, size: 26)),
        ]),
      ),
      )),
      Tappable(
        onTap: () async {
          await downloads.remove(a, episode);
          onChanged();
        },
        child: const Padding(padding: EdgeInsets.all(10), child: Icon(Icons.delete_outline_rounded, size: 24, color: muted)),
      ),
    ]);
  }
}

/// Where downloads are saved on the phone.
class _FolderLine extends StatelessWidget {
  const _FolderLine();

  @override
  Widget build(BuildContext context) => FutureBuilder<dynamic>(
        future: ask('download_folder'),
        builder: (context, snap) {
          final path = snap.data is String ? snap.data as String : '';
          if (path.isEmpty) return const SizedBox.shrink();
          return Row(children: [
            const Icon(Icons.folder_outlined, size: 16, color: muted),
            const SizedBox(width: 6),
            Expanded(child: Text(path, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: muted, fontSize: 12))),
          ]);
        },
      );
}
