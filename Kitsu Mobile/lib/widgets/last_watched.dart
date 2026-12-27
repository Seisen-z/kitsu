import 'package:flutter/material.dart';

import '../core.dart';
import '../format.dart';
import '../playback.dart';
import '../theme.dart';
import '../tv.dart';
import 'shelf.dart';
import 'ui.dart';

/// The last few titles watched, newest first, each with how far you got. Hidden when there are none.
/// [scope] is `anime`, `movies` or `shows`, as the core names them.
class LastWatched extends StatefulWidget {
  const LastWatched({super.key, required this.scope});

  final String scope;

  @override
  State<LastWatched> createState() => _LastWatchedState();
}

class _LastWatchedState extends State<LastWatched> {
  List<Json> items = const [];

  @override
  void initState() {
    super.initState();
    _load();
    // Comes back up to date when a video is closed.
    watchedChanged.addListener(_load);
  }

  @override
  void dispose() {
    watchedChanged.removeListener(_load);
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final list = ((await ask('continue_list', {'limit': 8, 'scope': widget.scope})) as List<dynamic>).cast<Json>();
      if (mounted) setState(() => items = list);
    } catch (_) {}
  }

  /// "12 min left", or "Up next" when nothing has played yet.
  String _left(Json c) {
    final d = (c['duration_s'] as num).toDouble(), p = (c['position_s'] as num).toDouble();
    if (d <= 0 || p <= 0) return 'Up next';
    return '${((d - p) / 60).round().clamp(1, 9999)} min left';
  }

  @override
  Widget build(BuildContext context) {
    if (items.isEmpty) return const SizedBox.shrink();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const SectionTitle('Last watched'),
        SizedBox(
          height: isTv ? 188 : 168,
          child: ListView.separated(
            scrollDirection: Axis.horizontal,
            clipBehavior: isTv ? Clip.none : Clip.hardEdge,
            padding: EdgeInsets.symmetric(horizontal: isTv ? pagePad - 6 : pagePad, vertical: isTv ? 6 : 0),
            itemCount: items.length,
            separatorBuilder: (_, _) => SizedBox(width: isTv ? 6 : 12),
            itemBuilder: (context, i) => _Card(item: items[i], left: _left(items[i])),
          ),
        ),
      ],
    );
  }
}

class _Card extends StatelessWidget {
  const _Card({required this.item, required this.left});

  final Json item;
  final String left;

  @override
  Widget build(BuildContext context) {
    final a = item['anime'] as Json;
    final art = (a['banner_url'] ?? a['cover_url']) as String?;
    final d = (item['duration_s'] as num).toDouble(), p = (item['position_s'] as num).toDouble();
    final episode = item['episode'] as int;
    return Tappable(
      focusRadius: 16,
      focusScale: 1.05,
      onTap: () => playFromList(context, a, episode),
      child: Container(
        width: isTv ? 252 : 240,
        padding: EdgeInsets.all(isTv ? 6 : 0),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(12),
              child: SizedBox(
                width: 240,
                height: 135,
                child: Stack(
                  fit: StackFit.expand,
                  children: [
                    Art(art, alignment: Alignment.topCenter, preview: a['cover_url'] as String?),
                    const DecoratedBox(decoration: BoxDecoration(gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, stops: [0.4, 1], colors: [Color(0x00000000), Color(0xCC000000)]))),
                    const Center(child: Icon(Icons.play_arrow_rounded, size: 34, color: Color(0xE6FFFFFF))),
                    if (!isMovie(a)) Positioned(left: 10, bottom: 10, child: Text(episodeLabel(episode, cinema: isCinema(a)), style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600))),
                    Positioned(right: 10, bottom: 10, child: Text(left, style: const TextStyle(fontSize: 12, color: Color(0xFFDDDDDD)))),
                    if (d > 0)
                      Positioned(
                        left: 0,
                        right: 0,
                        bottom: 0,
                        child: LinearProgressIndicator(value: (p / d).clamp(0.0, 1.0), minHeight: 3, backgroundColor: const Color(0x55FFFFFF), color: accent),
                      ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 8),
            Text(a['title'] as String, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 14)),
          ],
        ),
      ),
    );
  }
}
