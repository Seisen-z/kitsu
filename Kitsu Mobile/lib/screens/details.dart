import 'package:flutter/material.dart';

import '../core.dart';
import '../format.dart';
import '../playback.dart';
import '../theme.dart';
import '../widgets/episode_row.dart';
import '../widgets/shelf.dart';
import '../widgets/state.dart';
import '../widgets/synopsis.dart';
import '../widgets/ui.dart';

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

  Future<dynamic> _load() => ask('anime_details', {'id': widget.summary['id']});

  @override
  Widget build(BuildContext context) => Scaffold(
        body: FutureBuilder(
          future: details,
          builder: (context, s) {
            final d = s.data as Json?;
            final item = {...widget.summary, ...?(d?['summary'] as Json?)};
            final episodes = (d?['episode_list'] as List<dynamic>?)?.cast<Json>() ?? const <Json>[];
            return CustomScrollView(
              slivers: [
                SliverToBoxAdapter(child: _Header(item: item)),
                SliverToBoxAdapter(child: _Actions(item: item, episodes: episodes, ready: d != null)),
                if (item['synopsis'] != null) SliverToBoxAdapter(child: Synopsis(text: item['synopsis'] as String)),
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
          child: ErrorView(error: s.error!, onRetry: () => setState(() { details = _load(); })),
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
      SectionTitle('Episodes  ·  ${episodes.length}'),
      SliverList.builder(
        itemCount: episodes.length,
        itemBuilder: (context, i) => EpisodeRow(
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
                    Art(banner, alignment: Alignment.topCenter),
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
                      child: SizedBox(width: 112, height: 164, child: Art(item['cover_url'] as String?)),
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
          child: Wrap(spacing: 8, runSpacing: 8, children: [for (final c in chips) Chip2(c)]),
        ),
      ],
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
      child: PrimaryButton(
        label: label,
        icon: Icons.play_arrow_rounded,
        expand: true,
        onTap: enabled ? () => playEpisode(context, item, movie ? 1 : first!['number'] as int) : null,
      ),
    );
  }
}
