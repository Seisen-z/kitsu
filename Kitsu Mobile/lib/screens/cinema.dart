import 'package:flutter/material.dart';

import '../core.dart';
import '../widgets/browse_page.dart';
import '../widgets/shelf.dart';
import 'category.dart';

const _movieShelfGenres = [
  'Action', 'Sci-Fi', 'Comedy', 'Thriller', 'Horror', 'Drama',
  'Animation', 'Fantasy', 'Crime', 'Romance', 'Adventure', 'Documentary',
];

const _seriesShelfGenres = [
  'Drama', 'Crime', 'Comedy', 'Action', 'Sci-Fi', 'Thriller',
  'Animation', 'Fantasy', 'Mystery', 'Horror', 'Documentary', 'Reality-TV',
];

/// Movies or TV shows, from the same core catalog.
class CinemaScreen extends StatefulWidget {
  const CinemaScreen({super.key, required this.kind, required this.title});

  /// `Movie` or `Series`, as the core names them.
  final String kind;
  final String title;

  @override
  State<CinemaScreen> createState() => _CinemaScreenState();
}

class _CinemaScreenState extends State<CinemaScreen> {
  late Future<List<dynamic>> rows = _load();
  late final List<CategorySpec> _categories = cinemaCategories(widget.kind);

  int get _scope => widget.kind == 'Movie' ? 1 : 2;
  List<String> get _shelfGenres => widget.kind == 'Movie' ? _movieShelfGenres : _seriesShelfGenres;

  Future<List<dynamic>> _load() => Future.wait([
        for (final order in ['Popular', 'TopRated', 'Newest'])
          askCached('cinema_catalog', {'kind': widget.kind, 'order': order, 'genre': null, 'search': null, 'page': 1}),
      ]);

  @override
  Widget build(BuildContext context) => BrowsePage(
        scope: widget.kind == 'Movie' ? 'movies' : 'shows',
        title: widget.title,
        future: rows,
        categories: _categories,
        onRetry: () {
          for (final order in ['Popular', 'TopRated', 'Newest']) {
            forgetCached('cinema_catalog', {'kind': widget.kind, 'order': order, 'genre': null, 'search': null, 'page': 1});
          }
          setState(() { rows = _load(); });
        },
        parse: (data) {
          final lists = (data as List<dynamic>).cast<List<dynamic>>();
          return (
            hero: lists[0],
            left: (
              title: 'Top Rated',
              items: lists[1],
              category: CategorySpec(title: 'Top Rated ${widget.title}', scope: _scope, order: 'TopRated'),
            ),
            right: (
              title: 'New Releases',
              items: lists[2],
              category: CategorySpec(title: 'New ${widget.title}', scope: _scope, order: 'Newest'),
            ),
            shelves: [
              (
                title: 'Popular',
                items: lists[0].take(20).toList(),
                category: CategorySpec(title: 'Popular ${widget.title}', scope: _scope, order: 'Popular'),
              ),
            ],
          );
        },
        extraShelves: [
          for (final g in _shelfGenres)
            LazyShelf(
              title: g,
              load: () => askCached('cinema_catalog', {'kind': widget.kind, 'order': 'Popular', 'genre': g, 'search': null, 'page': 1}),
              onSeeAll: () => openCategory(context, CategorySpec(title: '$g ${widget.title}', scope: _scope, genre: g)),
            ),
        ],
      );
}
