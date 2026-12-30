import 'package:flutter/material.dart';

import '../format.dart';
import '../theme.dart';
import 'shelf.dart';
import 'state.dart';
import 'ui.dart';

/// Two lists side by side, each a stack of small cards.
class TwoColumn extends StatelessWidget {
  const TwoColumn({
    super.key,
    required this.leftTitle,
    required this.left,
    required this.rightTitle,
    required this.right,
    this.onLeftSeeAll,
    this.onRightSeeAll,
    this.rows = 5,
  });

  final String leftTitle;
  final List<dynamic> left;
  final String rightTitle;
  final List<dynamic> right;
  final VoidCallback? onLeftSeeAll;
  final VoidCallback? onRightSeeAll;
  final int rows;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(horizontal: pagePad),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Expanded(child: _Column(title: leftTitle, items: left, rows: rows, onSeeAll: onLeftSeeAll)),
            const SizedBox(width: 12),
            Expanded(child: _Column(title: rightTitle, items: right, rows: rows, onSeeAll: onRightSeeAll)),
          ],
        ),
      );
}

class _Column extends StatelessWidget {
  const _Column({required this.title, required this.items, required this.rows, this.onSeeAll});

  final String title;
  final List<dynamic> items;
  final int rows;
  final VoidCallback? onSeeAll;

  @override
  Widget build(BuildContext context) => Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(0, 24, 0, 8),
            child: Row(
              children: [
                Expanded(child: Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: sectionStyle)),
                if (onSeeAll != null)
                  Tappable(
                    onTap: onSeeAll,
                    child: const Padding(
                      padding: EdgeInsets.symmetric(horizontal: 4, vertical: 2),
                      child: Text('See all', style: TextStyle(color: accent, fontSize: 13, fontWeight: FontWeight.w600)),
                    ),
                  ),
              ],
            ),
          ),
          for (final it in items.take(rows)) CompactCard(item: it as Json),
        ],
      );
}

/// Small poster with title and year / score.
class CompactCard extends StatelessWidget {
  const CompactCard({super.key, required this.item});

  final Json item;

  @override
  Widget build(BuildContext context) {
    final sub = [if (item['year'] != null) '${item['year']}', ?scoreText(item)].join('  ');
    return Tappable(
      onTap: () => openDetails(context, item),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 6),
        child: Row(
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(8),
              child: SizedBox(width: 46, height: 66, child: Art(item['cover_url'] as String?, cacheWidth: 140)),
            ),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(item['title'] as String, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13, height: 1.25)),
                  if (sub.isNotEmpty) ...[
                    const SizedBox(height: 3),
                    Text(sub, style: const TextStyle(color: muted, fontSize: 12)),
                  ],
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Loading shape of the two-column section.
class TwoColumnSkeleton extends StatelessWidget {
  const TwoColumnSkeleton({super.key});

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(pagePad, 28, pagePad, 0),
        child: Row(
          children: [
            for (var c = 0; c < 2; c++) ...[
              if (c == 1) const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Block(width: 90, height: 18),
                    const SizedBox(height: 12),
                    for (var i = 0; i < 4; i++) const Padding(padding: EdgeInsets.only(bottom: 12), child: Block(height: 66)),
                  ],
                ),
              ),
            ],
          ],
        ),
      );
}
