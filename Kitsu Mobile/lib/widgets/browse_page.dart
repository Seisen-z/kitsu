import 'package:flutter/material.dart';

import '../screens/category.dart';
import '../theme.dart';
import '../tv.dart';
import 'compact_list.dart';
import 'hero.dart';
import 'last_watched.dart';
import 'shelf.dart';
import 'state.dart';

/// One titled list for a page: a name, its items, and an optional category target for "See all".
typedef Section = ({String title, List<dynamic> items, CategorySpec? category});

/// The layout shared by Anime, Movies and TV Shows: a hero, quick category chips, two lists side by
/// side (or horizontal shelves on TV), then horizontal shelves and lazy genre rows.
class BrowsePage extends StatelessWidget {
  const BrowsePage({
    super.key,
    required this.scope,
    required this.title,
    required this.future,
    required this.onRetry,
    required this.parse,
    this.categories = const [],
    this.extraShelves = const [],
  });

  /// What Last watched shows here: `anime`, `movies` or `shows`.
  final String scope;
  final String title;
  final Future<dynamic> future;
  final VoidCallback onRetry;
  final List<CategorySpec> categories;
  final List<Widget> extraShelves;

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
          // Build lazily with ListView.builder so below-the-fold LazyShelf widgets only fetch when scrolled near.
          final rows = <Widget>[
            if (p.hero.isNotEmpty) HeroCarousel(pageTitle: title, items: p.hero),
            LastWatched(scope: scope),
            if (categories.isNotEmpty) CategoryBar(categories: categories),
            if (isTv) ...[
              Shelf(
                title: p.left.title,
                items: p.left.items,
                onSeeAll: p.left.category == null ? null : () => openCategory(context, p.left.category!),
              ),
              Shelf(
                title: p.right.title,
                items: p.right.items,
                onSeeAll: p.right.category == null ? null : () => openCategory(context, p.right.category!),
              ),
            ] else
              TwoColumn(
                leftTitle: p.left.title,
                left: p.left.items,
                rightTitle: p.right.title,
                right: p.right.items,
                onLeftSeeAll: p.left.category == null ? null : () => openCategory(context, p.left.category!),
                onRightSeeAll: p.right.category == null ? null : () => openCategory(context, p.right.category!),
              ),
            for (final s in p.shelves)
              if (s.items.isNotEmpty && !(identical(s.items, p.left.items) || identical(s.items, p.right.items)))
                Shelf(
                  title: s.title,
                  items: s.items,
                  onSeeAll: s.category == null ? null : () => openCategory(context, s.category!),
                ),
            ...extraShelves,
          ];
          return ListView.builder(
            padding: EdgeInsets.only(bottom: navClearance(context)),
            // Rows below the screen are built early on TV, so the remote always has a next row to move to.
            scrollCacheExtent: isTv ? const ScrollCacheExtent.pixels(700) : const ScrollCacheExtent.pixels(500),
            itemCount: rows.length,
            itemBuilder: (_, i) => rows[i],
          );
        },
      );
}
