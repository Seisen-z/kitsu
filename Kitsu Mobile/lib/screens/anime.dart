import 'package:flutter/material.dart';

import '../core.dart';
import '../widgets/browse_page.dart';

class AnimeScreen extends StatefulWidget {
  const AnimeScreen({super.key});

  @override
  State<AnimeScreen> createState() => _AnimeScreenState();
}

class _AnimeScreenState extends State<AnimeScreen> {
  late Future<dynamic> feed = ask('home_feed');

  @override
  Widget build(BuildContext context) => BrowsePage(
        scope: 'anime',
        title: 'Anime',
        future: feed,
        onRetry: () => setState(() { feed = ask('home_feed'); }),
        parse: (data) {
          final d = data as Map<String, dynamic>;
          final popular = d['popular'] as List<dynamic>;
          return (
            hero: d['spotlight'] as List<dynamic>,
            left: (title: 'Popular', items: popular),
            right: (title: d['season_label'] as String? ?? 'This season', items: d['this_season'] as List<dynamic>),
            shelves: [
              (title: 'Recently updated', items: d['recently_updated'] as List<dynamic>),
              (title: 'More to watch', items: popular.skip(5).toList()),
            ],
          );
        },
      );
}
