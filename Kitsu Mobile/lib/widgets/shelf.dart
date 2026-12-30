import 'package:flutter/material.dart';

import '../format.dart';
import '../screens/category.dart';
import '../screens/details.dart';
import '../theme.dart';
import '../tv.dart';
import 'state.dart';
import 'ui.dart';

/// Opens the details page for any anime, movie or show.
void openDetails(BuildContext context, Json item) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => DetailsScreen(summary: item)));

class SectionTitle extends StatelessWidget {
  const SectionTitle(this.text, {super.key, this.onSeeAll});

  final String text;
  final VoidCallback? onSeeAll;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(pagePad, 22, pagePad, 10),
        child: Row(
          children: [
            Expanded(child: Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: sectionStyle)),
            if (onSeeAll != null)
              Tappable(
                focusRadius: 8,
                onTap: onSeeAll,
                child: const Padding(
                  padding: EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                  child: Text('See all', style: TextStyle(color: accent, fontSize: 14, fontWeight: FontWeight.w600)),
                ),
              ),
          ],
        ),
      );
}

/// Horizontal bar of category chips. Touch-scrollable on phone and D-pad navigable on TV.
class CategoryBar extends StatelessWidget {
  const CategoryBar({super.key, required this.categories});

  final List<CategorySpec> categories;

  @override
  Widget build(BuildContext context) {
    if (categories.isEmpty) return const SizedBox.shrink();
    return Padding(
      padding: const EdgeInsets.only(top: 16),
      child: SizedBox(
        height: isTv ? 48 : 40,
        child: ListView.separated(
          scrollDirection: Axis.horizontal,
          clipBehavior: isTv ? Clip.none : Clip.hardEdge,
          padding: EdgeInsets.symmetric(horizontal: pagePad, vertical: isTv ? 4 : 0),
          itemCount: categories.length,
          separatorBuilder: (_, _) => const SizedBox(width: 8),
          itemBuilder: (context, i) {
            final c = categories[i];
            return Tappable(
              focusRadius: 10,
              onTap: () => openCategory(context, c),
              child: Container(
                alignment: Alignment.center,
                padding: const EdgeInsets.symmetric(horizontal: 14),
                decoration: BoxDecoration(
                  color: surface,
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(color: divider),
                ),
                child: Text(c.title, style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
              ),
            );
          },
        ),
      ),
    );
  }
}

/// A titled row of posters that scrolls sideways.
class Shelf extends StatelessWidget {
  const Shelf({super.key, required this.title, required this.items, this.onSeeAll});

  final String title;
  final List<dynamic> items;
  final VoidCallback? onSeeAll;

  @override
  Widget build(BuildContext context) {
    if (items.isEmpty) return const SizedBox.shrink();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SectionTitle(title, onSeeAll: onSeeAll),
        SizedBox(
          height: isTv ? 268 : 244,
          child: ListView.separated(
            scrollDirection: Axis.horizontal,
            // A focused card grows a little past the row.
            clipBehavior: isTv ? Clip.none : Clip.hardEdge,
            padding: EdgeInsets.symmetric(horizontal: isTv ? pagePad - 6 : pagePad, vertical: isTv ? 6 : 0),
            itemCount: items.length,
            separatorBuilder: (_, _) => SizedBox(width: isTv ? 6 : 12),
            itemBuilder: (_, i) => Poster(item: items[i] as Json),
          ),
        ),
      ],
    );
  }
}

/// A shelf that only triggers [load] once scrolled into the ListView's cache extent.
/// Keeps initial screen paint instant and memory low on phones and TV sticks.
class LazyShelf extends StatefulWidget {
  const LazyShelf({super.key, required this.title, required this.load, this.onSeeAll, this.limit = 20});

  final String title;
  final Future<dynamic> Function() load;
  final VoidCallback? onSeeAll;
  final int limit;

  @override
  State<LazyShelf> createState() => _LazyShelfState();
}

class _LazyShelfState extends State<LazyShelf> {
  late final Future<dynamic> _future = widget.load();

  @override
  Widget build(BuildContext context) => FutureBuilder<dynamic>(
        future: _future,
        builder: (context, snap) {
          if (snap.hasError) return const SizedBox.shrink();
          if (snap.connectionState != ConnectionState.done) {
            return Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SectionTitle(widget.title, onSeeAll: widget.onSeeAll),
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
          final items = (snap.data as List<dynamic>? ?? const []).take(widget.limit).toList();
          return Shelf(title: widget.title, items: items, onSeeAll: widget.onSeeAll);
        },
      );
}

class Poster extends StatelessWidget {
  const Poster({super.key, required this.item});

  final Json item;

  @override
  Widget build(BuildContext context) {
    final sub = [if (item['year'] != null) '${item['year']}', ?scoreText(item)].join('  ');
    return Tappable(
      focusRadius: 18,
      focusScale: 1.05,
      onTap: () => openDetails(context, item),
      child: Container(
        width: isTv ? 142 : 130,
        padding: EdgeInsets.all(isTv ? 6 : 0),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(12),
              child: SizedBox(width: 130, height: 190, child: Art(item['cover_url'] as String?, cacheWidth: isTv ? 260 : 300)),
            ),
            const SizedBox(height: 8),
            Text(item['title'] as String, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 14)),
            if (sub.isNotEmpty) Text(sub, style: const TextStyle(color: muted, fontSize: 12)),
          ],
        ),
      ),
    );
  }
}
