import 'package:flutter/material.dart';

import '../core.dart';
import '../format.dart';
import '../playback.dart';
import '../theme.dart';
import '../widgets/download_button.dart';
import '../widgets/episode_row.dart';
import '../widgets/shelf.dart';
import '../widgets/state.dart';
import '../widgets/synopsis.dart';
import '../widgets/ui.dart';
import '../tv.dart';
import 'category.dart';
import 'credit.dart';
import 'tv_details.dart';

/// Details for an anime, movie or TV show. Shows what the summary already has
/// at once, then fills in episodes and related titles when the core answers.
class DetailsScreen extends StatefulWidget {
  const DetailsScreen({super.key, required this.summary});

  final Json summary;

  @override
  State<DetailsScreen> createState() => _DetailsScreenState();
}

class _DetailsScreenState extends State<DetailsScreen> {
  late Future<dynamic> details = _load();

  Future<dynamic> _load() => askCached('anime_details', {'id': widget.summary['id']});

  void _retry() {
    forgetCached('anime_details', {'id': widget.summary['id']});
    setState(() { details = _load(); });
  }

  @override
  Widget build(BuildContext context) => Scaffold(
        body: FutureBuilder(
          future: details,
          builder: (context, s) {
            final d = s.data as Json?;
            final item = {...widget.summary, ...?(d?['summary'] as Json?)};
            if (isTv) return TvDetails(item: item, details: d, error: s.error, onRetry: _retry);
            final episodes = (d?['episode_list'] as List<dynamic>?)?.cast<Json>() ?? const <Json>[];
            return CustomScrollView(
              slivers: [
                SliverToBoxAdapter(child: _Header(item: item)),
                SliverToBoxAdapter(child: _Actions(item: item, episodes: episodes, ready: d != null)),
                if (item['synopsis'] != null) SliverToBoxAdapter(child: Synopsis(text: item['synopsis'] as String)),
                if (d != null) SliverToBoxAdapter(child: _Info(details: d, id: item['id'] as int)),
                ..._episodes(item, s, episodes),
                if (d != null) ..._shelves(d),
                SliverToBoxAdapter(child: SizedBox(height: MediaQuery.paddingOf(context).bottom + 32)),
              ],
            );
          },
        ),
      );

  List<Widget> _episodes(Json item, AsyncSnapshot<dynamic> s, List<Json> episodes) {
    if (isMovie(item)) return const [];
    if (s.hasError) {
      return [
        SliverToBoxAdapter(
          child: ErrorView(error: s.error!, onRetry: _retry),
        ),
      ];
    }
    if (s.connectionState != ConnectionState.done) {
      return [
        const SliverToBoxAdapter(child: SectionTitle('Episodes')),
        SliverList.builder(
          itemCount: 4,
          itemBuilder: (_, _) => const Padding(
            padding: EdgeInsets.fromLTRB(pagePad, 0, pagePad, 12),
            child: Block(height: 68),
          ),
        ),
      ];
    }
    if (episodes.isEmpty) {
      return const [
        SliverToBoxAdapter(child: SectionTitle('Episodes')),
        SliverToBoxAdapter(
          child: Padding(padding: EdgeInsets.symmetric(horizontal: pagePad), child: Text('No episodes listed yet.', style: TextStyle(color: muted))),
        ),
      ];
    }
    final cinema = isCinema(item);
    return [
      SliverToBoxAdapter(child: SectionTitle('Episodes  ·  ${episodes.length}')),
      SliverList.builder(
        itemCount: episodes.length,
        itemBuilder: (context, i) => EpisodeRow(
          anime: item,
          episode: episodes[i],
          cinema: cinema,
          onTap: () => playEpisode(context, item, episodes[i]['number'] as int),
        ),
      ),
    ];
  }

  List<Widget> _shelves(Json d) {
    final related = [for (final r in d['relations'] as List<dynamic>) (r as Json)['anime']];
    final recs = d['recommendations'] as List<dynamic>;
    return [
      if (related.isNotEmpty) SliverToBoxAdapter(child: Shelf(title: 'Related', items: related)),
      if (recs.isNotEmpty) SliverToBoxAdapter(child: Shelf(title: 'You may also like', items: recs)),
    ];
  }
}

class _Header extends StatelessWidget {
  const _Header({required this.item});

  final Json item;

  @override
  Widget build(BuildContext context) {
    final banner = (item['banner_url'] ?? item['cover_url']) as String?;
    final chips = [
      ?formatText(item),
      if (item['year'] != null) '${item['year']}',
      if (scoreText(item) case final sc?) 'Score $sc',
      ?statusText(item),
      if (!isMovie(item) && item['episodes'] != null) '${item['episodes']} episodes',
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SizedBox(
          height: 340,
          child: Stack(
            children: [
              Positioned(
                top: 0,
                left: 0,
                right: 0,
                height: 280,
                child: Stack(
                  fit: StackFit.expand,
                  children: [
                    Art(banner, alignment: Alignment.topCenter, preview: item['cover_url'] as String?, cacheWidth: 900),
                    const DecoratedBox(
                      decoration: BoxDecoration(
                        gradient: LinearGradient(
                          begin: Alignment.topCenter,
                          end: Alignment.bottomCenter,
                          stops: [0, 0.35, 1],
                          colors: [Color(0x99000000), Color(0x330E0E0E), bg],
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              Positioned(top: MediaQuery.paddingOf(context).top + 8, left: 12, child: const _BackButton()),
              Positioned(
                left: pagePad,
                right: pagePad,
                bottom: 0,
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.end,
                  children: [
                    ClipRRect(
                      borderRadius: BorderRadius.circular(14),
                      child: SizedBox(width: 112, height: 164, child: Art(item['cover_url'] as String?, cacheWidth: 240)),
                    ),
                    const SizedBox(width: 14),
                    Expanded(
                      child: Text(item['title'] as String, maxLines: 4, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 24, fontWeight: FontWeight.w700, height: 1.1, letterSpacing: -0.4)),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(pagePad, 16, pagePad, 16),
          child: Wrap(spacing: 8, runSpacing: 8, children: [
            for (final c in chips) Chip2(c),
            for (final g in (item['genres'] as List<dynamic>? ?? const []).cast<String>())
              Tappable(
                focusRadius: 8,
                onTap: () => openCategory(
                  context,
                  CategorySpec(
                    title: g,
                    scope: isCinema(item) ? (isMovie(item) ? 1 : 2) : 0,
                    genre: g,
                  ),
                ),
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
                  decoration: BoxDecoration(
                    color: surface,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: divider),
                  ),
                  child: Text(g, style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)),
                ),
              ),
          ]),
        ),
      ],
    );
  }
}

/// Who made it. Every name opens the other titles they worked on.
class _Info extends StatelessWidget {
  const _Info({required this.details, required this.id});

  final Json details;
  final int id;

  List<String> _names(String key) => (details[key] as List<dynamic>? ?? const []).cast<String>().toList();

  Widget _row(String label, Widget value) => Padding(
        padding: const EdgeInsets.only(bottom: 10),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          SizedBox(width: 88, child: Padding(padding: const EdgeInsets.only(top: 6), child: Text(label, style: const TextStyle(color: muted, fontSize: 13)))),
          Expanded(child: value),
        ]),
      );

  @override
  Widget build(BuildContext context) {
    final rows = <Widget>[
      for (final (label, key) in const [
        ('Studio', 'studios'),
        ('Producers', 'producers'),
        ('Network', 'networks'),
        ('Cast', 'cast'),
        ('Director', 'directors'),
        ('Writers', 'writers'),
      ])
        if (_names(key).isNotEmpty)
          _row(
            label,
            Wrap(spacing: 6, runSpacing: 6, children: [
              for (final name in _names(key))
                Tappable(
                  onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => CreditScreen(id: id, name: name))),
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                    decoration: BoxDecoration(color: field, borderRadius: BorderRadius.circular(8)),
                    child: Text(name, style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)),
                  ),
                ),
            ]),
          ),
      for (final (label, key) in const [('Country', 'country'), ('Awards', 'awards')])
        if (details[key] != null) _row(label, Padding(padding: const EdgeInsets.only(top: 6), child: Text(details[key] as String, style: const TextStyle(fontSize: 13)))),
    ];
    if (rows.isEmpty) return const SizedBox.shrink();
    return Padding(
      padding: const EdgeInsets.fromLTRB(pagePad, 8, pagePad, 4),
      child: Column(children: rows),
    );
  }
}

class _BackButton extends StatelessWidget {
  const _BackButton();

  @override
  Widget build(BuildContext context) => Tappable(
        onTap: () => Navigator.of(context).maybePop(),
        child: Container(
          width: 44,
          height: 44,
          decoration: BoxDecoration(color: const Color(0x990E0E0E), borderRadius: BorderRadius.circular(12)),
          child: const Icon(Icons.arrow_back_rounded, size: 24),
        ),
      );
}

/// The primary button: Play for a movie, Play the first aired episode otherwise.
class _Actions extends StatelessWidget {
  const _Actions({required this.item, required this.episodes, required this.ready});

  final Json item;
  final List<Json> episodes;
  final bool ready;

  @override
  Widget build(BuildContext context) {
    final movie = isMovie(item);
    final first = episodes.where((e) => e['aired'] == true).firstOrNull;
    final label = movie || first == null ? 'Play' : 'Play ${episodeLabel(first['number'] as int, cinema: isCinema(item))}';
    final enabled = movie || (ready && first != null);
    return Padding(
      padding: const EdgeInsets.fromLTRB(pagePad, 0, pagePad, 4),
      child: Row(children: [
        Expanded(
          child: PrimaryButton(
            label: label,
            icon: Icons.play_arrow_rounded,
            expand: true,
            onTap: enabled ? () => playEpisode(context, item, movie ? 1 : first!['number'] as int) : null,
          ),
        ),
        // A movie downloads from here. Episodes have their own button on each row.
        if (movie) ...[const SizedBox(width: 10), DownloadButton(anime: item, episode: 1, size: 48, boxed: true)],
      ]),
    );
  }
}
