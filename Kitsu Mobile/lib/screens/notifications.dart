import 'package:flutter/material.dart';

import '../core.dart';
import '../format.dart';
import '../theme.dart';
import '../widgets/state.dart';
import '../widgets/ui.dart';
import 'search.dart';

/// The latest episodes and new releases: anime that just aired, TV shows with a new episode, new movies.
class NotificationsScreen extends StatefulWidget {
  const NotificationsScreen({super.key});

  @override
  State<NotificationsScreen> createState() => _NotificationsScreenState();
}

class _NotificationsScreenState extends State<NotificationsScreen> {
  late Future<dynamic> anime = _anime();
  late Future<dynamic> shows = _shows();
  late Future<dynamic> movies = _movies();

  Future<dynamic> _anime() => ask('latest_episodes', {'page': 1});

  /// Newest series, each with the last episode that has aired.
  Future<dynamic> _shows() async {
    final list = ((await ask('cinema_catalog', {'kind': 'Series', 'order': 'Newest', 'genre': null, 'search': null, 'page': 1})) as List<dynamic>).cast<Json>().take(8);
    final out = await Future.wait(list.map((s) async {
      try {
        final d = (await ask('anime_details', {'id': s['id']})) as Json;
        final aired = (d['episode_list'] as List<dynamic>).cast<Json>().where((e) => e['aired'] == true).toList();
        return (show: s, episode: aired.isEmpty ? null : aired.last);
      } catch (_) {
        return (show: s, episode: null);
      }
    }));
    return out;
  }

  Future<dynamic> _movies() => ask('cinema_catalog', {'kind': 'Movie', 'order': 'Newest', 'genre': null, 'search': null, 'page': 1});

  String _ago(int unix) {
    final d = DateTime.now().difference(DateTime.fromMillisecondsSinceEpoch(unix * 1000));
    if (d.isNegative) return 'Soon';
    if (d.inMinutes < 60) return '${d.inMinutes.clamp(1, 59)} min ago';
    if (d.inHours < 24) return '${d.inHours} h ago';
    return '${d.inDays} d ago';
  }

  Widget _section(String title, Future<dynamic> future, VoidCallback retry, List<Widget> Function(dynamic) rows) => Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(padding: const EdgeInsets.fromLTRB(pagePad, 24, pagePad, 8), child: Text(title, style: sectionStyle)),
          Loader(
            future: future,
            onRetry: retry,
            placeholder: Padding(padding: const EdgeInsets.symmetric(horizontal: pagePad), child: Column(children: [for (var i = 0; i < 3; i++) const Padding(padding: EdgeInsets.only(bottom: 12), child: Block(height: 86))])),
            builder: (data) {
              final r = rows(data);
              if (r.isEmpty) return const Padding(padding: EdgeInsets.symmetric(horizontal: pagePad), child: Text('Nothing new yet.', style: TextStyle(color: muted)));
              return Padding(padding: const EdgeInsets.symmetric(horizontal: pagePad), child: Column(children: r));
            },
          ),
        ],
      );

  @override
  Widget build(BuildContext context) => Scaffold(
        body: SafeArea(
          bottom: false,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(4, 8, pagePad, 0),
                child: Row(children: [
                  const BackArrow(),
                  const Text('Notifications', style: TextStyle(fontSize: 24, fontWeight: FontWeight.w700, letterSpacing: -0.3)),
                ]),
              ),
              Expanded(
                child: ListView(
                  padding: EdgeInsets.only(bottom: 32 + MediaQuery.paddingOf(context).bottom),
                  children: [
                    _section('New anime episodes', anime, () => setState(() { anime = _anime(); }), (data) => [
                          for (final (i, it) in (data as List<dynamic>).cast<Json>().indexed)
                            TitleRow(
                              item: it['anime'] as Json,
                              autofocus: i == 0,
                              note: 'Episode ${(it['airing'] as Json)['episode']}  ·  ${_ago((it['airing'] as Json)['airs_at'] as int)}',
                            ),
                        ]),
                    _section('New TV show episodes', shows, () => setState(() { shows = _shows(); }), (data) => [
                          for (final (i, r) in (data as List<dynamic>).indexed)
                            TitleRow(
                              item: (r as dynamic).show as Json,
                              autofocus: i == 0,
                              thumb: ((r).episode as Json?)?['thumb_url'] as String?,
                              note: (r.episode as Json?) == null
                                  ? 'Coming soon'
                                  : [episodeLabel((r.episode as Json)['number'] as int, cinema: true), if ((r.episode as Json)['title'] != null) (r.episode as Json)['title']].join('  ·  '),
                            ),
                        ]),
                    _section('New movies', movies, () => setState(() { movies = _movies(); }), (data) => [
                          for (final (i, m) in (data as List<dynamic>).cast<Json>().take(10).indexed) TitleRow(item: m, autofocus: i == 0),
                        ]),
                  ],
                ),
              ),
            ],
          ),
        ),
      );
}
