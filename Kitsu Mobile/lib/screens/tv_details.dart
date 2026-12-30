import 'package:flutter/material.dart';

import '../core.dart';
import '../format.dart';
import '../playback.dart';
import '../theme.dart';
import '../tv.dart';
import '../widgets/download_button.dart';
import '../widgets/shelf.dart';
import '../widgets/state.dart';
import '../widgets/ui.dart';
import 'category.dart';
import 'credit.dart';

/// How many episodes one group holds when a show is long.
const _groupSize = 50;

/// The details page on a TV: artwork behind the text, the buttons first, then episodes as a row.
class TvDetails extends StatefulWidget {
  const TvDetails({super.key, required this.item, required this.details, required this.error, required this.onRetry});

  final Json item;

  /// Null until the core answers.
  final Json? details;
  final Object? error;
  final VoidCallback onRetry;

  @override
  State<TvDetails> createState() => _TvDetailsState();
}

class _TvDetailsState extends State<TvDetails> {
  /// Saved progress by episode number, or null while it loads.
  Map<int, Json>? progress;

  /// The group of episodes on show. Null follows the episode to play next.
  int? group;

  Json get item => widget.item;
  bool get cinema => isCinema(item);
  List<Json> get episodes => (widget.details?['episode_list'] as List<dynamic>?)?.cast<Json>() ?? const [];

  @override
  void initState() {
    super.initState();
    _loadProgress();
    watchedChanged.addListener(_loadProgress);
  }

  @override
  void dispose() {
    watchedChanged.removeListener(_loadProgress);
    super.dispose();
  }

  Future<void> _loadProgress() async {
    var found = <int, Json>{};
    try {
      final list = ((await ask('episode_progress', {'id': item['id']})) as List<dynamic>).cast<Json>();
      found = {for (final p in list) p['episode'] as int: p};
    } catch (_) {}
    if (mounted) setState(() => progress = found);
  }

  /// The episode to go on with: the last one watched when it is not finished, the one after it when it is.
  ({int number, bool resume})? get _next {
    if (isMovie(item)) {
      final p = progress?[1];
      return (number: 1, resume: p != null && p['finished'] != true && (p['position_s'] as num) > 5);
    }
    final aired = episodes.where((e) => e['aired'] == true).toList();
    if (aired.isEmpty || progress == null) return null;
    Json? last;
    for (final p in progress!.values) {
      if (last == null || (p['watched_at'] as num) > (last['watched_at'] as num)) last = p;
    }
    final i = last == null ? -1 : aired.indexWhere((e) => e['number'] == last!['episode']);
    if (i < 0) return (number: aired.first['number'] as int, resume: false);
    if (last!['finished'] != true) return (number: aired[i]['number'] as int, resume: true);
    return (number: aired[(i + 1).clamp(0, aired.length - 1)]['number'] as int, resume: false);
  }

  /// Episodes in groups: seasons for a TV show, fifty at a time for a long anime.
  List<({String label, List<Json> list})> get _groups {
    if (cinema) {
      final seasons = <int, List<Json>>{};
      for (final e in episodes) {
        seasons.putIfAbsent((e['number'] as int) ~/ 1000, () => []).add(e);
      }
      return [for (final s in seasons.entries) (label: 'Season ${s.key}', list: s.value)];
    }
    if (episodes.length <= _groupSize) return [(label: 'Episodes', list: episodes)];
    return [
      for (var i = 0; i < episodes.length; i += _groupSize)
        () {
          final part = episodes.sublist(i, (i + _groupSize).clamp(0, episodes.length));
          return (label: '${part.first['number']} to ${part.last['number']}', list: part);
        }(),
    ];
  }

  void _readSynopsis(String text) => showDialog<void>(
        context: context,
        builder: (_) => _SynopsisDialog(title: item['title'] as String, text: text),
      );

  @override
  Widget build(BuildContext context) {
    final edge = MediaQuery.paddingOf(context);
    final d = widget.details;
    final related = [for (final r in d?['relations'] as List<dynamic>? ?? const []) (r as Json)['anime']];
    final recs = d?['recommendations'] as List<dynamic>? ?? const [];
    // The shelves have their own side padding, so the page only adds the rest of the safe edge.
    return Padding(
      padding: EdgeInsets.only(left: edge.left - pagePad),
      child: ListView(
        padding: EdgeInsets.only(bottom: edge.bottom + 24),
        clipBehavior: Clip.none,
        scrollCacheExtent: const ScrollCacheExtent.pixels(700),
        children: [
          _header(context),
          if (widget.error != null) ErrorView(error: widget.error!, onRetry: widget.onRetry),
          if (!isMovie(item) && widget.error == null) ..._episodeRows(),
          _genres(context),
          if (d != null) _people(d),
          Shelf(title: 'Related', items: related),
          Shelf(title: 'You may also like', items: recs),
        ],
      ),
    );
  }

  Widget _header(BuildContext context) {
    final art = (item['banner_url'] ?? item['cover_url']) as String?;
    final synopsis = (item['synopsis'] as String?)?.replaceAll(RegExp(r'<[^>]*>'), '').trim() ?? '';
    final next = _next;
    final ready = next != null;
    final label = isMovie(item)
        ? (next!.resume ? 'Resume' : 'Play')
        : !ready
            ? 'Play'
            : '${next.resume ? 'Resume' : 'Play'} ${episodeLabel(next.number, cinema: cinema)}';
    return SizedBox(
      height: 372,
      child: Stack(clipBehavior: Clip.none, children: [
        Positioned(
          top: 0,
          right: 0,
          bottom: 0,
          width: 640,
          child: Stack(fit: StackFit.expand, children: [
            Art(art, alignment: Alignment.topCenter, preview: item['cover_url'] as String?, cacheWidth: 960),
            const DecoratedBox(decoration: BoxDecoration(gradient: LinearGradient(stops: [0, 0.6], colors: [bg, Color(0x330E0E0E)]))),
            const DecoratedBox(decoration: BoxDecoration(gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, stops: [0.45, 1], colors: [Color(0x000E0E0E), bg]))),
          ]),
        ),
        Positioned(
          left: pagePad,
          top: 28,
          bottom: 0,
          width: 560,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisAlignment: MainAxisAlignment.end,
            children: [
              Text(item['title'] as String, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 36, fontWeight: FontWeight.w700, height: 1.05, letterSpacing: -0.8)),
              const SizedBox(height: 10),
              Text([...metaParts(item), ?statusText(item)].join('  ·  '), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 15, color: Color(0xFFEDEDED))),
              if (synopsis.isNotEmpty) ...[
                const SizedBox(height: 12),
                Text(synopsis, maxLines: 4, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 15, height: 1.45, color: Color(0xFFD9D9D9))),
              ],
              const SizedBox(height: 18),
              Row(children: [
                PrimaryButton(
                  label: label,
                  icon: Icons.play_arrow_rounded,
                  autofocus: true,
                  onTap: ready ? () => playEpisode(context, item, next.number) : null,
                ),
                if (isMovie(item)) ...[const SizedBox(width: 12), DownloadButton(anime: item, episode: 1, size: 48, boxed: true)],
                if (synopsis.length > 180) ...[
                  const SizedBox(width: 12),
                  PrimaryButton(label: 'Read more', icon: Icons.notes_rounded, quiet: true, onTap: () => _readSynopsis(synopsis)),
                ],
              ]),
            ],
          ),
        ),
      ]),
    );
  }

  List<Widget> _episodeRows() {
    if (widget.details == null) {
      return [
        const SectionTitle('Episodes'),
        SizedBox(
          height: 130,
          child: ListView(scrollDirection: Axis.horizontal, physics: const NeverScrollableScrollPhysics(), padding: const EdgeInsets.symmetric(horizontal: pagePad), children: [
            for (var i = 0; i < 5; i++) const Padding(padding: EdgeInsets.only(right: 18), child: Block(width: 220, height: 124, radius: 12)),
          ]),
        ),
      ];
    }
    if (episodes.isEmpty) {
      return const [SectionTitle('Episodes'), Padding(padding: EdgeInsets.symmetric(horizontal: pagePad), child: Text('No episodes listed yet.', style: TextStyle(color: muted)))];
    }
    final groups = _groups;
    final now = _next?.number;
    var shown = group ?? groups.indexWhere((g) => g.list.any((e) => e['number'] == now));
    if (shown < 0 || shown >= groups.length) shown = 0;
    final list = groups[shown].list;
    final at = list.indexWhere((e) => e['number'] == now);
    return [
      const Padding(
        padding: EdgeInsets.fromLTRB(pagePad, 24, 32, 10),
        child: Row(children: [
          Expanded(child: Text('Episodes', style: sectionStyle)),
          Text('Hold OK to download', style: TextStyle(color: muted, fontSize: 13)),
        ]),
      ),
      if (groups.length > 1)
        SizedBox(
          height: 48,
          child: ListView.builder(
            scrollDirection: Axis.horizontal,
            padding: const EdgeInsets.symmetric(horizontal: pagePad),
            itemCount: groups.length,
            itemBuilder: (_, i) => Padding(
              padding: const EdgeInsets.only(right: 8, bottom: 8),
              child: Tappable(
                focusRadius: 10,
                onTap: () => setState(() => group = i),
                child: Container(
                  alignment: Alignment.center,
                  padding: const EdgeInsets.symmetric(horizontal: 16),
                  decoration: BoxDecoration(color: i == shown ? accent : field, borderRadius: BorderRadius.circular(10)),
                  child: Text(groups[i].label, style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
                ),
              ),
            ),
          ),
        ),
      SizedBox(
        height: 192,
        child: _EpisodeStrip(
          // A new group, or progress arriving, starts the row at the right episode.
          key: ValueKey('$shown-${progress != null}'),
          item: item,
          episodes: list,
          start: at < 0 ? 0 : at,
          progress: progress ?? const {},
        ),
      ),
    ];
  }

  Widget _genres(BuildContext context) {
    final genres = (item['genres'] as List<dynamic>? ?? const []).cast<String>();
    if (genres.isEmpty) return const SizedBox.shrink();
    final scope = cinema ? (isMovie(item) ? 1 : 2) : 0;
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      const SectionTitle('Genres'),
      SizedBox(
        height: 44,
        child: ListView.builder(
          scrollDirection: Axis.horizontal,
          clipBehavior: Clip.none,
          padding: const EdgeInsets.symmetric(horizontal: pagePad, vertical: 2),
          itemCount: genres.length,
          itemBuilder: (context, i) => Padding(
            padding: const EdgeInsets.only(right: 8),
            child: Tappable(
              focusRadius: 10,
              onTap: () => openCategory(context, CategorySpec(title: genres[i], scope: scope, genre: genres[i])),
              child: Container(
                alignment: Alignment.center,
                padding: const EdgeInsets.symmetric(horizontal: 14),
                decoration: BoxDecoration(color: surface, borderRadius: BorderRadius.circular(10), border: Border.all(color: divider)),
                child: Text(genres[i], style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
              ),
            ),
          ),
        ),
      ),
    ]);
  }

  Widget _people(Json d) {
    List<String> names(String key) => (d[key] as List<dynamic>? ?? const []).cast<String>();
    final all = {
      for (final key in const ['studios', 'networks', 'directors', 'cast', 'writers', 'producers']) ...names(key),
    }.take(16).toList();
    if (all.isEmpty) return const SizedBox.shrink();
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      const SectionTitle('Cast and studio'),
      SizedBox(
        height: 42,
        child: ListView.builder(
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.symmetric(horizontal: pagePad),
          itemCount: all.length,
          itemBuilder: (context, i) => Padding(
            padding: const EdgeInsets.only(right: 8),
            child: Tappable(
              focusRadius: 10,
              onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => CreditScreen(id: item['id'] as int, name: all[i]))),
              child: Container(
                alignment: Alignment.center,
                padding: const EdgeInsets.symmetric(horizontal: 14),
                decoration: BoxDecoration(color: field, borderRadius: BorderRadius.circular(10)),
                child: Text(all[i], style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
              ),
            ),
          ),
        ),
      ),
    ]);
  }
}

class _EpisodeStrip extends StatefulWidget {
  const _EpisodeStrip({super.key, required this.item, required this.episodes, required this.start, required this.progress});

  final Json item;
  final List<Json> episodes;
  final int start;
  final Map<int, Json> progress;

  @override
  State<_EpisodeStrip> createState() => _EpisodeStripState();
}

class _EpisodeStripState extends State<_EpisodeStrip> {
  static const _width = 232.0;
  late final scroll = ScrollController(initialScrollOffset: widget.start * (_width + 6));

  @override
  void dispose() {
    scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ListView.separated(
        controller: scroll,
        scrollDirection: Axis.horizontal,
        clipBehavior: Clip.none,
        padding: const EdgeInsets.symmetric(horizontal: pagePad - 6),
        itemCount: widget.episodes.length,
        separatorBuilder: (_, _) => const SizedBox(width: 6),
        itemBuilder: (context, i) => _card(context, widget.episodes[i]),
      );

  Widget _card(BuildContext context, Json e) {
    final item = widget.item;
    final number = e['number'] as int;
    final aired = e['aired'] == true;
    final label = episodeLabel(number, cinema: isCinema(item));
    final p = widget.progress[number];
    final length = (p?['duration_s'] as num?)?.toDouble() ?? 0;
    final watched = p?['finished'] == true;
    final share = watched ? 1.0 : length > 0 ? ((p!['position_s'] as num) / length).clamp(0.0, 1.0) : 0.0;
    final minutes = e['duration_min'];
    final note = !aired ? 'Not aired yet' : [label, if (watched) 'Watched' else if (minutes != null) '$minutes min'].join('  ·  ');
    return Tappable(
      focusRadius: 16,
      focusScale: 1.05,
      onTap: () => aired ? playEpisode(context, item, number) : showToast(context, '$label has not aired yet'),
      onHold: aired ? () => DownloadButton(anime: item, episode: number).press(context) : null,
      child: Container(
        width: _width,
        padding: const EdgeInsets.all(6),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          ClipRRect(
            borderRadius: BorderRadius.circular(12),
            child: SizedBox(
              height: 124,
              width: 220,
              child: Stack(fit: StackFit.expand, children: [
                Opacity(
                  opacity: aired ? 1 : 0.4,
                  child: Art(e['thumb_url'] as String?, fallback: (item['banner_url'] ?? item['cover_url']) as String?, preview: item['cover_url'] as String?),
                ),
                if (share > 0)
                  Align(alignment: Alignment.bottomCenter, child: LinearProgressIndicator(value: share, minHeight: 4, backgroundColor: const Color(0x55FFFFFF), color: accent)),
                Positioned(top: 6, right: 6, child: DownloadMark(anime: item, episode: number)),
              ]),
            ),
          ),
          const SizedBox(height: 7),
          Text((e['title'] as String?) ?? label, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 15, fontWeight: FontWeight.w600, color: aired ? Colors.white : muted)),
          Text(note, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 13, color: muted)),
        ]),
      ),
    );
  }
}

class _SynopsisDialog extends StatefulWidget {
  const _SynopsisDialog({required this.title, required this.text});

  final String title;
  final String text;

  @override
  State<_SynopsisDialog> createState() => _SynopsisDialogState();
}

class _SynopsisDialogState extends State<_SynopsisDialog> {
  final scroll = ScrollController();

  @override
  void dispose() {
    scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Dialog(
        backgroundColor: surface,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(18)),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 640),
          child: TvTextScroll(
            controller: scroll,
            child: SingleChildScrollView(
              controller: scroll,
              padding: const EdgeInsets.all(28),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                Text(widget.title, style: const TextStyle(fontSize: 22, fontWeight: FontWeight.w700)),
                const SizedBox(height: 14),
                Text(widget.text, style: const TextStyle(fontSize: 17, height: 1.5, color: Color(0xFFD9D9D9))),
              ]),
            ),
          ),
        ),
      );
}
