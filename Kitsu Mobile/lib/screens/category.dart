import 'package:flutter/material.dart';

import '../core.dart';
import '../format.dart';
import '../theme.dart';
import '../tv.dart';
import '../widgets/shelf.dart';
import '../widgets/state.dart';
import '../widgets/ui.dart';

/// Describes any browsable category across Anime, Movies, and TV Shows.
class CategorySpec {
  const CategorySpec({
    required this.title,
    required this.scope,
    this.genre,
    this.tag,
    this.format,
    this.status,
    this.sort,
    this.order = 'Popular',
  });

  final String title;

  /// `0` = Anime, `1` = Movies, `2` = TV Shows.
  final int scope;
  final String? genre;
  final String? tag;
  final String? format;
  final String? status;
  final String? sort;
  final String order;

  String get cinemaKind => scope == 1 ? 'Movie' : 'Series';
}

/// Opens the full paginated browse screen for any category.
void openCategory(BuildContext context, CategorySpec spec) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => CategoryScreen(spec: spec)));

/// Quick anime categories for Home, Search, and TV.
const List<CategorySpec> animeCategories = [
  CategorySpec(title: 'Trending', scope: 0, sort: 'Trending'),
  CategorySpec(title: 'Top Rated', scope: 0, sort: 'Score'),
  CategorySpec(title: 'Anime Movies', scope: 0, format: 'MOVIE'),
  CategorySpec(title: 'Airing Now', scope: 0, status: 'RELEASING'),
  CategorySpec(title: 'Upcoming', scope: 0, status: 'NOT_YET_RELEASED'),
  CategorySpec(title: 'Action', scope: 0, genre: 'Action'),
  CategorySpec(title: 'Fantasy', scope: 0, genre: 'Fantasy'),
  CategorySpec(title: 'Isekai', scope: 0, tag: 'Isekai'),
  CategorySpec(title: 'Romance', scope: 0, genre: 'Romance'),
  CategorySpec(title: 'Comedy', scope: 0, genre: 'Comedy'),
  CategorySpec(title: 'Adventure', scope: 0, genre: 'Adventure'),
  CategorySpec(title: 'Sci-Fi', scope: 0, genre: 'Sci-Fi'),
  CategorySpec(title: 'Shounen', scope: 0, tag: 'Shounen'),
  CategorySpec(title: 'Seinen', scope: 0, tag: 'Seinen'),
  CategorySpec(title: 'Thriller', scope: 0, genre: 'Thriller'),
  CategorySpec(title: 'Slice of Life', scope: 0, genre: 'Slice of Life'),
  CategorySpec(title: 'Supernatural', scope: 0, genre: 'Supernatural'),
  CategorySpec(title: 'Mystery', scope: 0, genre: 'Mystery'),
  CategorySpec(title: 'Horror', scope: 0, genre: 'Horror'),
  CategorySpec(title: 'Psychological', scope: 0, genre: 'Psychological'),
  CategorySpec(title: 'Sports', scope: 0, genre: 'Sports'),
  CategorySpec(title: 'Mecha', scope: 0, genre: 'Mecha'),
  CategorySpec(title: 'Drama', scope: 0, genre: 'Drama'),
  CategorySpec(title: 'Music', scope: 0, genre: 'Music'),
  CategorySpec(title: 'Dark Fantasy', scope: 0, tag: 'Dark Fantasy'),
  CategorySpec(title: 'Martial Arts', scope: 0, tag: 'Martial Arts'),
  CategorySpec(title: 'School', scope: 0, tag: 'School'),
  CategorySpec(title: 'Cyberpunk', scope: 0, tag: 'Cyberpunk'),
  CategorySpec(title: 'Completed', scope: 0, status: 'FINISHED'),
];

const _movieGenres = [
  'Action', 'Adventure', 'Animation', 'Biography', 'Comedy', 'Crime', 'Documentary', 'Drama', 'Family', 'Fantasy',
  'History', 'Horror', 'Mystery', 'Romance', 'Sci-Fi', 'Sport', 'Thriller', 'War', 'Western',
];

const _seriesGenres = [
  ..._movieGenres,
  'Reality-TV', 'Talk-Show', 'Game-Show',
];

const _quickYears = ['2026', '2025', '2024', '2023', '2022'];

List<CategorySpec> cinemaCategories(String kind) {
  final scope = kind == 'Movie' ? 1 : 2;
  final genres = kind == 'Movie' ? _movieGenres : _seriesGenres;
  return [
    CategorySpec(title: 'Popular', scope: scope, order: 'Popular'),
    CategorySpec(title: 'Top Rated', scope: scope, order: 'TopRated'),
    CategorySpec(title: 'New Releases', scope: scope, order: 'Newest'),
    for (final g in genres) CategorySpec(title: g, scope: scope, genre: g),
    for (final y in _quickYears) CategorySpec(title: y, scope: scope, order: 'Newest', genre: y),
  ];
}

List<CategorySpec> categoriesForScope(int scope) => switch (scope) {
      0 => animeCategories,
      1 => cinemaCategories('Movie'),
      _ => cinemaCategories('Series'),
    };

const _animeSorts = [
  (id: 'Popularity', label: 'Popular'),
  (id: 'Trending', label: 'Trending'),
  (id: 'Score', label: 'Top rated'),
  (id: 'Newest', label: 'Newest'),
];

const _cinemaSorts = [
  (id: 'Popular', label: 'Popular'),
  (id: 'TopRated', label: 'Top rated'),
  (id: 'Newest', label: 'Newest'),
];

/// Full paginated grid for any category on both phone and TV.
class CategoryScreen extends StatefulWidget {
  const CategoryScreen({super.key, required this.spec});

  final CategorySpec spec;

  @override
  State<CategoryScreen> createState() => _CategoryScreenState();
}

class _CategoryScreenState extends State<CategoryScreen> {
  final ScrollController _scroll = ScrollController();
  late String _sort = widget.spec.scope == 0 ? (widget.spec.sort ?? 'Popularity') : widget.spec.order;
  final List<Json> _items = [];
  int _page = 0;
  bool _loading = false;
  bool _done = false;
  Object? _error;
  int _run = 0;

  bool get _isYearFilter =>
      widget.spec.genre != null && RegExp(r'^\d{4}$').hasMatch(widget.spec.genre!);

  int get _pageSize => widget.spec.scope == 0 ? 24 : 50;

  @override
  void initState() {
    super.initState();
    _scroll.addListener(_onScroll);
    _loadNext(reset: true);
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _onScroll() {
    if (!_scroll.hasClients || _loading || _done || _error != null) return;
    final pos = _scroll.position;
    if (pos.pixels >= pos.maxScrollExtent - 600) {
      _loadNext();
    }
  }

  Future<void> _loadNext({bool reset = false}) async {
    if (_loading && !reset) return;
    final run = reset ? ++_run : _run;
    final nextPage = reset ? 1 : _page + 1;
    setState(() {
      if (reset) {
        _items.clear();
        _page = 0;
        _done = false;
      }
      _loading = true;
      _error = null;
    });
    try {
      final dynamic raw;
      if (widget.spec.scope == 0) {
        raw = await askCached('search', {
          'query': '',
          'season': null,
          'year': null,
          'genre': widget.spec.genre,
          'tag': widget.spec.tag,
          'status': widget.spec.status,
          'format': widget.spec.format,
          'sort': _sort,
          'page': nextPage,
        });
      } else {
        raw = await askCached('cinema_catalog', {
          'kind': widget.spec.cinemaKind,
          'order': _sort,
          'genre': widget.spec.genre,
          'search': null,
          'page': nextPage,
        });
      }
      if (!mounted || run != _run) return;
      final rows = (raw as List<dynamic>).cast<Json>();
      final seen = <dynamic>{for (final it in _items) it['id']};
      setState(() {
        _page = nextPage;
        for (final r in rows) {
          if (seen.add(r['id'])) _items.add(r);
        }
        _done = rows.length < _pageSize;
        _loading = false;
      });
    } catch (e) {
      if (!mounted || run != _run) return;
      setState(() {
        _error = e;
        _loading = false;
      });
    }
  }

  void _pickSort(String id) {
    if (id == _sort) return;
    setState(() => _sort = id);
    if (_scroll.hasClients) _scroll.jumpTo(0);
    _loadNext(reset: true);
  }

  @override
  Widget build(BuildContext context) {
    final edge = MediaQuery.paddingOf(context);
    final sorts = widget.spec.scope == 0 ? _animeSorts : _cinemaSorts;
    final showSorts = !_isYearFilter;
    return Scaffold(
      body: SafeArea(
        bottom: false,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Padding(
              padding: EdgeInsets.fromLTRB(isTv ? pagePad : 4, 8, pagePad, 4),
              child: Row(
                children: [
                  if (!isTv) const BackArrow(),
                  Expanded(
                    child: Text(
                      widget.spec.title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(fontSize: 24, fontWeight: FontWeight.w700, letterSpacing: -0.4),
                    ),
                  ),
                ],
              ),
            ),
            if (showSorts)
              Padding(
                padding: EdgeInsets.fromLTRB(pagePad, 8, pagePad, 10),
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  clipBehavior: isTv ? Clip.none : Clip.hardEdge,
                  child: Row(
                    children: [
                      for (var i = 0; i < sorts.length; i++)
                        Padding(
                          padding: const EdgeInsets.only(right: 8),
                          child: Tappable(
                            focusRadius: 10,
                            onTap: () => _pickSort(sorts[i].id),
                            child: AnimatedContainer(
                              duration: snap,
                              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                              decoration: BoxDecoration(
                                color: _sort == sorts[i].id ? accent : field,
                                borderRadius: BorderRadius.circular(10),
                              ),
                              child: Text(
                                sorts[i].label,
                                style: TextStyle(
                                  fontSize: 14,
                                  fontWeight: _sort == sorts[i].id ? FontWeight.w700 : FontWeight.w600,
                                  color: Colors.white,
                                ),
                              ),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            Expanded(child: _body(edge)),
          ],
        ),
      ),
    );
  }

  Widget _body(EdgeInsets edge) {
    if (_items.isEmpty && _loading) {
      return GridView.builder(
        physics: const NeverScrollableScrollPhysics(),
        padding: EdgeInsets.fromLTRB(pagePad, 8, pagePad, 24),
        gridDelegate: _gridDelegate(context),
        itemCount: isTv ? 12 : 9,
        itemBuilder: (_, _) => const Block(height: 190, radius: 12),
      );
    }
    if (_items.isEmpty && _error != null) {
      return ErrorView(error: _error!, onRetry: () => _loadNext(reset: true));
    }
    if (_items.isEmpty) {
      return const Center(child: Text('Nothing found in this category.', style: TextStyle(color: muted)));
    }
    return GridView.builder(
      controller: _scroll,
      padding: EdgeInsets.fromLTRB(isTv ? pagePad - 6 : pagePad, 8, isTv ? pagePad - 6 : pagePad, edge.bottom + 32),
      scrollCacheExtent: isTv ? const ScrollCacheExtent.pixels(600) : null,
      gridDelegate: _gridDelegate(context),
      itemCount: _items.length + (_loading ? (isTv ? 6 : 3) : 0),
      itemBuilder: (_, i) {
        if (i >= _items.length) {
          return const Padding(padding: EdgeInsets.all(4), child: Block(height: 190, radius: 12));
        }
        // On TV, trigger the next page as focus moves into the last two rows.
        if (isTv && i >= _items.length - 8 && !_loading && !_done && _error == null) {
          WidgetsBinding.instance.addPostFrameCallback((_) {
            if (mounted) _loadNext();
          });
        }
        return _GridPoster(item: _items[i], autofocus: isTv && i == 0);
      },
    );
  }

  SliverGridDelegate _gridDelegate(BuildContext context) {
    if (isTv) {
      return const SliverGridDelegateWithMaxCrossAxisExtent(
        maxCrossAxisExtent: 152,
        mainAxisExtent: 256,
        crossAxisSpacing: 4,
        mainAxisSpacing: 6,
      );
    }
    final width = MediaQuery.sizeOf(context).width;
    final cols = width >= 600 ? 5 : 3;
    return SliverGridDelegateWithFixedCrossAxisCount(
      crossAxisCount: cols,
      crossAxisSpacing: 12,
      mainAxisSpacing: 16,
      childAspectRatio: 0.54,
    );
  }
}

class _GridPoster extends StatelessWidget {
  const _GridPoster({required this.item, this.autofocus = false});

  final Json item;
  final bool autofocus;

  @override
  Widget build(BuildContext context) {
    final sub = [if (item['year'] != null) '${item['year']}', ?scoreText(item)].join('  ');
    return Tappable(
      autofocus: autofocus,
      focusRadius: 16,
      focusScale: 1.05,
      onTap: () => openDetails(context, item),
      child: Padding(
        padding: EdgeInsets.all(isTv ? 6 : 0),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Expanded(
              child: ClipRRect(
                borderRadius: BorderRadius.circular(12),
                child: SizedBox.expand(
                  child: Art(item['cover_url'] as String?, cacheWidth: isTv ? 260 : 300),
                ),
              ),
            ),
            const SizedBox(height: 6),
            Text(
              item['title'] as String,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13),
            ),
            if (sub.isNotEmpty)
              Text(sub, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: muted, fontSize: 11)),
          ],
        ),
      ),
    );
  }
}
