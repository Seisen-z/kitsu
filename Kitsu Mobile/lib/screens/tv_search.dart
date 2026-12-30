import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../format.dart';
import '../theme.dart';
import '../widgets/shelf.dart';
import '../widgets/state.dart';
import '../widgets/ui.dart';
import 'category.dart';

const _keys = 'abcdefghijklmnopqrstuvwxyz0123456789';
const _columns = 6;

/// Search on a TV: letters on the left, results on the right as you type. The system keyboard would cover the results
/// and is hard to leave with a remote.
class TvSearch extends StatelessWidget {
  const TvSearch({
    super.key,
    required this.text,
    required this.scopes,
    required this.scope,
    required this.results,
    required this.onText,
    required this.onScope,
    required this.onRetry,
  });

  final String text;
  final List<String> scopes;
  final int scope;
  final Future<dynamic>? results;
  final ValueChanged<String> onText;
  final ValueChanged<int> onScope;
  final VoidCallback onRetry;

  /// Letters typed on a real keyboard work as well.
  KeyEventResult _typed(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    if (event.logicalKey == LogicalKeyboardKey.backspace) {
      _delete();
      return KeyEventResult.handled;
    }
    final c = event.character;
    if (c == null || !RegExp(r"^[\p{L}\p{N}:'\-!?.]$", unicode: true).hasMatch(c)) return KeyEventResult.ignored;
    onText(text + c);
    return KeyEventResult.handled;
  }

  void _delete() {
    if (text.isNotEmpty) onText(text.characters.skipLast(1).toString());
  }

  @override
  Widget build(BuildContext context) {
    final edge = MediaQuery.paddingOf(context);
    return Scaffold(
      body: Focus(
        canRequestFocus: false,
        skipTraversal: true,
        onKeyEvent: _typed,
        child: Padding(
          padding: EdgeInsets.only(left: edge.left, top: edge.top + 8),
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            SizedBox(
              width: 276,
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Container(
                  height: 50,
                  padding: const EdgeInsets.symmetric(horizontal: 14),
                  decoration: BoxDecoration(color: field, borderRadius: BorderRadius.circular(12)),
                  child: Row(children: [
                    const Icon(Icons.search_rounded, color: muted, size: 22),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Text(
                        text.isEmpty ? 'Search titles' : text,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 17, color: text.isEmpty ? muted : Colors.white, fontWeight: FontWeight.w500),
                      ),
                    ),
                  ]),
                ),
                const SizedBox(height: 12),
                for (var row = 0; row < _keys.length ~/ _columns; row++)
                  Row(children: [
                    for (final c in _keys.substring(row * _columns, (row + 1) * _columns).characters)
                      _key(Text(c, style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w600)), () => onText(text + c), label: c, autofocus: c == 'a'),
                  ]),
                Row(children: [
                  _key(const Icon(Icons.space_bar_rounded, size: 22), () { if (text.isNotEmpty && !text.endsWith(' ')) onText('$text '); }, label: 'Space', span: 2),
                  _key(const Icon(Icons.backspace_outlined, size: 20), _delete, label: 'Delete', span: 2),
                  _key(const Text('Clear', style: TextStyle(fontSize: 15, fontWeight: FontWeight.w600)), () => onText(''), label: 'Clear', span: 2),
                ]),
                const SizedBox(height: 14),
                Wrap(spacing: 8, runSpacing: 8, children: [
                  for (var i = 0; i < scopes.length; i++)
                    Tappable(
                      focusRadius: 10,
                      onTap: () => onScope(i),
                      child: Container(
                        padding: const EdgeInsets.symmetric(horizontal: 13, vertical: 9),
                        decoration: BoxDecoration(color: i == scope ? accent : field, borderRadius: BorderRadius.circular(10)),
                        child: Text(scopes[i], style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
                      ),
                    ),
                ]),
              ]),
            ),
            const SizedBox(width: 24),
            Expanded(child: _results(context, edge)),
          ]),
        ),
      ),
    );
  }

  Widget _key(Widget child, VoidCallback onTap, {required String label, int span = 1, bool autofocus = false}) => Expanded(
        flex: span,
        child: Padding(
          padding: const EdgeInsets.all(2),
          child: Semantics(
            button: true,
            label: label,
            child: Tappable(
              focusRadius: 9,
              autofocus: autofocus,
              onTap: onTap,
              child: Container(height: 40, alignment: Alignment.center, decoration: BoxDecoration(color: surface, borderRadius: BorderRadius.circular(9)), child: child),
            ),
          ),
        ),
      );

  Widget _results(BuildContext context, EdgeInsets edge) {
    if (results == null) {
      final cats = categoriesForScope(scope);
      return SingleChildScrollView(
        padding: EdgeInsets.only(left: 6, top: 8, right: edge.right, bottom: edge.bottom + 24),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Browse ${scopes[scope]} categories', style: sectionStyle),
            const SizedBox(height: 14),
            Wrap(
              spacing: 10,
              runSpacing: 10,
              children: [
                for (final c in cats)
                  Tappable(
                    focusRadius: 10,
                    onTap: () => openCategory(context, c),
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 11),
                      decoration: BoxDecoration(
                        color: surface,
                        borderRadius: BorderRadius.circular(10),
                        border: Border.all(color: divider),
                      ),
                      child: Text(c.title, style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600)),
                    ),
                  ),
              ],
            ),
          ],
        ),
      );
    }
    const grid = SliverGridDelegateWithMaxCrossAxisExtent(maxCrossAxisExtent: 152, mainAxisExtent: 256, crossAxisSpacing: 4, mainAxisSpacing: 6);
    return Loader(
      future: results!,
      onRetry: onRetry,
      placeholder: GridView.count(
        crossAxisCount: 4,
        crossAxisSpacing: 16,
        mainAxisSpacing: 60,
        childAspectRatio: 0.7,
        physics: const NeverScrollableScrollPhysics(),
        padding: const EdgeInsets.all(6),
        children: [for (var i = 0; i < 8; i++) const Block(height: 190, radius: 14)],
      ),
      builder: (data) {
        final list = (data as List<dynamic>).cast<Json>();
        if (list.isEmpty) return Center(child: Text('Nothing found for "${text.trim()}".', style: const TextStyle(color: muted, fontSize: 16)));
        return GridView.builder(
          // Room for the first row and column to grow when selected.
          padding: EdgeInsets.only(left: 6, top: 8, right: edge.right, bottom: edge.bottom + 24),
          scrollCacheExtent: const ScrollCacheExtent.pixels(500),
          gridDelegate: grid,
          itemCount: list.length,
          itemBuilder: (_, i) => Align(alignment: Alignment.topLeft, child: Poster(item: list[i])),
        );
      },
    );
  }
}
