import 'package:flutter/material.dart';

import '../format.dart';
import '../theme.dart';
import 'download_button.dart';
import 'ui.dart';

/// One episode: thumbnail, title, and a note. Not-yet-aired rows are muted and do nothing.
class EpisodeRow extends StatelessWidget {
  const EpisodeRow({super.key, required this.anime, required this.episode, required this.cinema, required this.onTap});

  /// The show this episode belongs to, so it can be downloaded.
  final Json anime;
  final Json episode;
  final bool cinema;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final aired = episode['aired'] == true;
    final number = episode['number'] as int;
    final label = episodeLabel(number, cinema: cinema);
    final title = episode['title'] as String?;
    final minutes = episode['duration_min'];
    final note = !aired ? 'Not aired yet' : [if (title != null) label, if (minutes != null) '$minutes min'].join('  ·  ');
    return Padding(
      padding: const EdgeInsets.only(right: pagePad),
      child: Row(children: [
        Expanded(child: Tappable(
      onTap: aired ? onTap : null,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(pagePad, 6, 0, 6),
        child: Row(
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(10),
              child: SizedBox(
                width: 120,
                height: 68,
                child: Stack(
                  fit: StackFit.expand,
                  children: [
                    Art(episode['thumb_url'] as String?, fallback: (anime['banner_url'] ?? anime['cover_url']) as String?, preview: anime['cover_url'] as String?),
                    if (episode['thumb_url'] == null && anime['banner_url'] == null && anime['cover_url'] == null)
                      Center(child: Text('$number', style: const TextStyle(color: muted, fontWeight: FontWeight.w600, fontSize: 18))),
                    if (aired) const Center(child: Icon(Icons.play_arrow_rounded, size: 28, color: Color(0xCCFFFFFF))),
                  ],
                ),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(title ?? label, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 15, fontWeight: FontWeight.w600, color: aired ? Colors.white : muted)),
                  if (note.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 3), child: Text(note, style: const TextStyle(fontSize: 13, color: muted))),
                ],
              ),
            ),
          ],
        ),
      ),
        )),
        if (aired) DownloadButton(anime: anime, episode: number),
      ]),
    );
  }
}
