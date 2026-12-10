import 'package:flutter/material.dart';

import '../theme.dart';

/// Synopsis clamped to a few lines, with Read more / Show less.
class Synopsis extends StatefulWidget {
  const Synopsis({super.key, required this.text});

  final String text;

  @override
  State<Synopsis> createState() => _SynopsisState();
}

class _SynopsisState extends State<Synopsis> {
  bool open = false;

  @override
  Widget build(BuildContext context) {
    final text = widget.text.replaceAll(RegExp(r'<[^>]*>'), '').trim();
    const style = TextStyle(fontSize: 15, height: 1.45, color: Color(0xFFD9D9D9));
    return Padding(
      padding: const EdgeInsets.fromLTRB(pagePad, 8, pagePad, 0),
      child: LayoutBuilder(
        builder: (context, box) {
          final long = (TextPainter(text: TextSpan(text: text, style: style), maxLines: 4, textDirection: TextDirection.ltr)..layout(maxWidth: box.maxWidth)).didExceedMaxLines;
          return Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              AnimatedSize(
                duration: snap,
                curve: Curves.easeOut,
                alignment: Alignment.topCenter,
                child: Text(text, maxLines: open ? null : 4, overflow: TextOverflow.fade, style: style),
              ),
              if (long)
                GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: () => setState(() => open = !open),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(vertical: 10),
                    child: Text(open ? 'Show less' : 'Read more', style: const TextStyle(color: accent, fontWeight: FontWeight.w600)),
                  ),
                ),
            ],
          );
        },
      ),
    );
  }
}
