import 'package:flutter/material.dart';

import '../theme.dart';
import 'compact_list.dart';
import 'hero.dart';
import 'last_watched.dart';
import 'shelf.dart';
import 'state.dart';

/// One titled list for a page: a name and its items.
typedef Section = ({String title, List<dynamic> items});

/// The layout shared by Anime, Movies and TV Shows: a hero, two lists side by
/// side, then horizontal shelves. [onRetry] reloads after a failure.
class BrowsePage extends StatelessWidget {
  const BrowsePage({super.key, required this.scope, required this.title, required this.future, required this.onRetry, required this.parse});

  /// What Last watched shows here: `anime`, `movies` or `shows`.
  final String scope;
  final String title;
  final Future<dynamic> future;
  final VoidCallback onRetry;

  /// Turns the loaded data into the hero, the two columns and the shelves.
  final ({List<dynamic> hero, Section left, Section right, List<Section> shelves}) Function(dynamic data) parse;

  @override
  Widget build(BuildContext context) => Loader(
        future: future,
        onRetry: onRetry,
        placeholder: ListView(
          physics: const NeverScrollableScrollPhysics(),
          padding: EdgeInsets.zero,
          children: const [HeroSkeleton(), TwoColumnSkeleton()],
        ),
        builder: (data) {
          final p = parse(data);
          if (p.hero.isEmpty && p.left.items.isEmpty && p.shelves.every((s) => s.items.isEmpty)) {
            return const Center(child: Text('Nothing to show yet.', style: TextStyle(color: muted)));
          }
          return ListView(
            padding: EdgeInsets.only(bottom: navClearance(context)),
            children: [
              if (p.hero.isNotEmpty) HeroCarousel(pageTitle: title, items: p.hero),
              LastWatched(scope: scope),
              TwoColumn(leftTitle: p.left.title, left: p.left.items, rightTitle: p.right.title, right: p.right.items),
              for (final s in p.shelves) Shelf(title: s.title, items: s.items),
            ],
          );
        },
      );
}
