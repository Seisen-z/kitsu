import 'package:flutter/material.dart';

import '../core.dart';
import '../format.dart';
import '../widgets/browse_page.dart';
import '../widgets/shelf.dart';
import '../widgets/state.dart';
import '../theme.dart';
import '../tv.dart';
import 'category.dart';

class AnimeScreen extends StatefulWidget {
  const AnimeScreen({super.key});

  @override
  State<AnimeScreen> createState() => _AnimeScreenState();
}

class _AnimeScreenState extends State<AnimeScreen> {
  late Future<dynamic> feed = askCached('home_feed');

  @override
  Widget build(BuildContext context) => BrowsePage(
        scope: 'anime',
        title: 'Anime',
        future: feed,
        categories: animeCategories,
        onRetry: () {
          forgetCached('home_feed');
          setState(() { feed = askCached('home_feed'); });
        },
        parse: (data) {
          final d = data as Map<String, dynamic>;
          final seasonLabel = d['season_label'] as String? ?? 'This season';
          return (
            hero: d['spotlight'] as List<dynamic>,
            left: (
              title: 'Popular',
              items: d['popular'] as List<dynamic>,
              category: const CategorySpec(title: 'Popular Anime', scope: 0, sort: 'Popularity'),
            ),
            right: (
              title: seasonLabel,
              items: d['this_season'] as List<dynamic>,
              category: CategorySpec(title: seasonLabel, scope: 0, status: 'RELEASING', sort: 'Popularity'),
            ),
            shelves: [
              (
                title: 'Trending Now',
                items: (d['trending'] as List<dynamic>?) ?? const [],
                category: const CategorySpec(title: 'Trending Anime', scope: 0, sort: 'Trending'),
              ),
              (
                title: 'Top Rated',
                items: (d['top_rated'] as List<dynamic>?) ?? const [],
                category: const CategorySpec(title: 'Top Rated Anime', scope: 0, sort: 'Score'),
              ),
              (
                title: 'Recently Updated',
                items: d['recently_updated'] as List<dynamic>,
                category: const CategorySpec(title: 'Recently Updated', scope: 0, status: 'RELEASING', sort: 'Newest'),
              ),
              (
                title: 'Anime Movies',
                items: (d['movies'] as List<dynamic>?) ?? const [],
                category: const CategorySpec(title: 'Anime Movies', scope: 0, format: 'MOVIE'),
              ),
              (
                title: 'Upcoming Anime',
                items: (d['upcoming'] as List<dynamic>?) ?? const [],
                category: const CategorySpec(title: 'Upcoming Anime', scope: 0, status: 'NOT_YET_RELEASED'),
              ),
            ],
          );
        },
        extraShelves: const [_AnimeGenreShelves()],
      );
}

/// Fetches ten curated genre and tag shelves in one cached GraphQL request only when scrolled near.
class _AnimeGenreShelves extends StatefulWidget {
  const _AnimeGenreShelves();

  @override
  State<_AnimeGenreShelves> createState() => _AnimeGenreShelvesState();
}

class _AnimeGenreShelvesState extends State<_AnimeGenreShelves> {
  late final Future<dynamic> _future = askCached('anime_categories');

  @override
  Widget build(BuildContext context) => FutureBuilder<dynamic>(
        future: _future,
        builder: (context, snap) {
          if (snap.hasError) return const SizedBox.shrink();
          if (snap.connectionState != ConnectionState.done) {
            return Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const SectionTitle('More Categories'),
                SizedBox(
                  height: isTv ? 268 : 244,
                  child: ListView.separated(
                    scrollDirection: Axis.horizontal,
                    physics: const NeverScrollableScrollPhysics(),
                    padding: const EdgeInsets.symmetric(horizontal: pagePad),
                    itemCount: isTv ? 7 : 4,
                    separatorBuilder: (_, _) => const SizedBox(width: 12),
                    itemBuilder: (_, _) => const SizedBox(width: 130, child: Block(height: 190, radius: 12)),
                  ),
                ),
              ],
            );
          }
          final shelves = (snap.data as List<dynamic>? ?? const []).cast<Json>();
          return Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (final s in shelves)
                Shelf(
                  title: s['title'] as String,
                  items: (s['items'] as List<dynamic>?) ?? const [],
                  onSeeAll: () => openCategory(
                    context,
                    CategorySpec(
                      title: '${s['title']} Anime',
                      scope: 0,
                      genre: s['kind'] == 'genre' ? s['value'] as String? : null,
                      tag: s['kind'] == 'tag' ? s['value'] as String? : null,
                    ),
                  ),
                ),
            ],
          );
        },
      );
}
