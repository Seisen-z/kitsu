import 'dart:async';

import 'package:flutter/material.dart';

import '../core.dart';
import '../format.dart';
import '../theme.dart';
import '../tv.dart';
import '../widgets/shelf.dart';
import '../widgets/state.dart';
import '../widgets/ui.dart';
import 'category.dart';
import 'tv_search.dart';

const _scopes = ['Anime', 'Movies', 'TV Shows'];

/// Search across anime, movies and TV shows. One scope at a time, like the tabs.
class SearchScreen extends StatefulWidget {
  const SearchScreen({super.key, this.scope = 0});

  final int scope;

  @override
  State<SearchScreen> createState() => _SearchScreenState();
}

class _SearchScreenState extends State<SearchScreen> {
  final text = TextEditingController();
  Timer? debounce;
  late int scope = widget.scope;
  Future<dynamic>? results;
  String query = '';

  @override
  void dispose() {
    debounce?.cancel();
    text.dispose();
    super.dispose();
  }

  Future<dynamic> _run(String q) {
    if (scope == 0) {
      return askCached('search', {'query': q, 'season': null, 'year': null, 'genre': null, 'tag': null, 'status': null, 'format': null, 'sort': null, 'page': 1});
    }
    return askCached('cinema_catalog', {'kind': scope == 1 ? 'Movie' : 'Series', 'order': 'Popular', 'genre': null, 'search': q, 'page': 1});
  }

  void _changed(String v) {
    debounce?.cancel();
    debounce = Timer(const Duration(milliseconds: 350), () => _submit(v));
  }

  void _submit(String v) {
    debounce?.cancel();
    final q = v.trim();
    setState(() {
      query = q;
      results = q.isEmpty ? null : _run(q);
    });
  }

  @override
  Widget build(BuildContext context) => isTv
      ? TvSearch(
          text: text.text,
          scopes: _scopes,
          scope: scope,
          results: results,
          onText: (v) { setState(() => text.text = v); _changed(v); },
          onScope: (i) { scope = i; _submit(text.text); },
          onRetry: () => _submit(query),
        )
      : Scaffold(
        body: SafeArea(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(4, 8, pagePad, 0),
                child: Row(children: [
                  const BackArrow(),
                  Expanded(
                    child: Container(
                      height: 48,
                      padding: const EdgeInsets.symmetric(horizontal: 14),
                      decoration: BoxDecoration(color: field, borderRadius: BorderRadius.circular(12)),
                      child: Row(children: [
                        const Icon(Icons.search_rounded, color: muted, size: 22),
                        const SizedBox(width: 10),
                        Expanded(
                          child: TextField(
                            controller: text,
                            autofocus: true,
                            textInputAction: TextInputAction.search,
                            onChanged: _changed,
                            onSubmitted: _submit,
                            cursorColor: accent,
                            style: const TextStyle(fontSize: 16),
                            decoration: const InputDecoration(border: InputBorder.none, hintText: 'Search titles', hintStyle: TextStyle(color: muted), isDense: true),
                          ),
                        ),
                        if (text.text.isNotEmpty)
                          Tappable(onTap: () { text.clear(); _submit(''); }, child: const Padding(padding: EdgeInsets.all(4), child: Icon(Icons.close_rounded, color: muted, size: 20))),
                      ]),
                    ),
                  ),
                ]),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(pagePad, 12, pagePad, 8),
                child: Row(children: [
                  for (var i = 0; i < _scopes.length; i++)
                    Padding(
                      padding: const EdgeInsets.only(right: 8),
                      child: Tappable(
                        onTap: () { scope = i; _submit(text.text); },
                        child: AnimatedContainer(
                          duration: snap,
                          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                          decoration: BoxDecoration(color: scope == i ? accent : field, borderRadius: BorderRadius.circular(10)),
                          child: Text(_scopes[i], style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
                        ),
                      ),
                    ),
                ]),
              ),
              Expanded(child: _body()),
            ],
          ),
        ),
      );

  Widget _body() {
    if (results == null) {
      final cats = categoriesForScope(scope);
      return SingleChildScrollView(
        padding: EdgeInsets.fromLTRB(pagePad, 12, pagePad, 32 + MediaQuery.paddingOf(context).bottom),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Browse ${_scopes[scope]} categories', style: sectionStyle),
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final c in cats)
                  Tappable(
                    focusRadius: 10,
                    onTap: () => openCategory(context, c),
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                      decoration: BoxDecoration(
                        color: surface,
                        borderRadius: BorderRadius.circular(10),
                        border: Border.all(color: divider),
                      ),
                      child: Text(c.title, style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
                    ),
                  ),
              ],
            ),
          ],
        ),
      );
    }
    return Loader(
      future: results!,
      onRetry: () => _submit(query),
      placeholder: ListView(padding: const EdgeInsets.all(pagePad), children: [for (var i = 0; i < 6; i++) const Padding(padding: EdgeInsets.only(bottom: 12), child: Block(height: 84))]),
      builder: (data) {
        final list = (data as List<dynamic>).cast<Json>();
        if (list.isEmpty) return Center(child: Text('Nothing found for "$query".', style: const TextStyle(color: muted)));
        return ListView.builder(
          padding: EdgeInsets.fromLTRB(pagePad, 4, pagePad, 32 + MediaQuery.paddingOf(context).bottom),
          itemCount: list.length,
          itemBuilder: (_, i) => TitleRow(item: list[i]),
        );
      },
    );
  }
}

/// A poster, title and meta line. Opens the details page.
class TitleRow extends StatelessWidget {
  const TitleRow({super.key, required this.item, this.note, this.thumb, this.autofocus = false});

  final Json item;

  /// Replaces the meta line, e.g. "Episode 5".
  final String? note;
  final String? thumb;

  /// Takes the remote when the page has nothing chosen yet.
  final bool autofocus;

  @override
  Widget build(BuildContext context) {
    final meta = note ?? metaParts(item).join('  ·  ');
    return Tappable(
      autofocus: autofocus,
      onTap: () => openDetails(context, item),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 6),
        child: Row(children: [
          ClipRRect(borderRadius: BorderRadius.circular(10), child: SizedBox(width: 60, height: 86, child: Art(thumb ?? item['cover_url'] as String?, cacheWidth: 160))),
          const SizedBox(width: 14),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(item['title'] as String, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600, height: 1.2)),
              if (meta.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 4), child: Text(meta, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(color: muted, fontSize: 13))),
            ]),
          ),
        ]),
      ),
    );
  }
}
