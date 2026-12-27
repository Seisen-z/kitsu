import 'package:flutter/material.dart';

import '../format.dart';
import '../screens/details.dart';
import '../theme.dart';
import '../tv.dart';
import 'ui.dart';

/// Opens the details page for any anime, movie or show.
void openDetails(BuildContext context, Json item) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => DetailsScreen(summary: item)));

class SectionTitle extends StatelessWidget {
  const SectionTitle(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(pagePad, 24, pagePad, 10),
        child: Text(text, style: sectionStyle),
      );
}

/// A titled row of posters that scrolls sideways.
class Shelf extends StatelessWidget {
  const Shelf({super.key, required this.title, required this.items});

  final String title;
  final List<dynamic> items;

  @override
  Widget build(BuildContext context) {
    if (items.isEmpty) return const SizedBox.shrink();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SectionTitle(title),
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
              child: SizedBox(width: 130, height: 190, child: Art(item['cover_url'] as String?)),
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
