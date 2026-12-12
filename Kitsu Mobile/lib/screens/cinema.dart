import 'package:flutter/material.dart';

import '../core.dart';
import '../widgets/browse_page.dart';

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

  Future<List<dynamic>> _load() => Future.wait([
        for (final order in ['Popular', 'TopRated', 'Newest'])
          ask('cinema_catalog', {'kind': widget.kind, 'order': order, 'genre': null, 'search': null, 'page': 1}),
      ]);

  @override
  Widget build(BuildContext context) => BrowsePage(
        scope: widget.kind == 'Movie' ? 'movies' : 'shows',
        title: widget.title,
        future: rows,
        onRetry: () => setState(() { rows = _load(); }),
        parse: (data) {
          final lists = (data as List<dynamic>).cast<List<dynamic>>();
          return (
            hero: lists[0],
            left: (title: 'Top rated', items: lists[1]),
            right: (title: 'New', items: lists[2]),
            shelves: [
              (title: 'Popular', items: lists[0].skip(6).toList()),
              (title: 'Top rated', items: lists[1].skip(5).toList()),
              (title: 'New', items: lists[2].skip(5).toList()),
            ],
          );
        },
      );
}
