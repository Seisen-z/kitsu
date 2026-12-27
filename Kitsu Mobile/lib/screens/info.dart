import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../theme.dart';
import '../tv.dart';
import '../widgets/ui.dart';

/// The FAQ, terms and privacy policy. The words are in assets/legal.json, the same file the PC app reads.
class InfoScreen extends StatefulWidget {
  const InfoScreen({super.key, required this.page});

  /// `faq`, `terms` or `privacy`.
  final String page;

  @override
  State<InfoScreen> createState() => _InfoScreenState();
}

class _InfoScreenState extends State<InfoScreen> {
  late final Future<Map<String, dynamic>> data = rootBundle.loadString('assets/legal.json').then((s) => (jsonDecode(s) as Map<String, dynamic>)[widget.page] as Map<String, dynamic>);
  final keys = <GlobalKey>[];
  String? open;
  final scroll = ScrollController();

  @override
  void dispose() {
    scroll.dispose();
    super.dispose();
  }

  BoxDecoration get _box => BoxDecoration(color: surface, borderRadius: BorderRadius.circular(14), border: Border.all(color: divider));

  @override
  Widget build(BuildContext context) => Scaffold(
        body: SafeArea(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(4, 8, pagePad, 0),
              child: const BackArrow(),
            ),
            Expanded(
              child: FutureBuilder<Map<String, dynamic>>(
                future: data,
                builder: (context, snap) {
                  final d = snap.data;
                  if (d == null) return const SizedBox.shrink();
                  return widget.page == 'faq' ? _faq(d) : _legal(d);
                },
              ),
            ),
          ]),
        ),
      );

  Widget _title(String title, String subtitle) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(title, style: const TextStyle(fontSize: 30, fontWeight: FontWeight.w800, letterSpacing: -0.5)),
        const SizedBox(height: 8),
        Text(subtitle, style: const TextStyle(color: muted, fontSize: 16, height: 1.4)),
      ]);

  Widget _faq(Map<String, dynamic> d) {
    final guide = d['guidelines'] as Map<String, dynamic>;
    final items = (guide['items'] as List).cast<String>();
    return ListView(
      padding: const EdgeInsets.fromLTRB(pagePad, 4, pagePad, 40),
      children: [
        _title(d['title'] as String, d['subtitle'] as String),
        const SizedBox(height: 22),
        Container(
          padding: const EdgeInsets.all(18),
          decoration: _box,
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(guide['title'] as String, style: const TextStyle(fontWeight: FontWeight.w700)),
            const SizedBox(height: 10),
            for (var i = 0; i < items.length; i++)
              Padding(padding: const EdgeInsets.only(bottom: 6), child: Text('${i + 1}. ${items[i]}', style: const TextStyle(color: muted, fontSize: 14, height: 1.4))),
          ]),
        ),
        for (final g in (d['groups'] as List).cast<Map<String, dynamic>>()) ...[
          const SizedBox(height: 32),
          Text((g['name'] as String).toUpperCase(), style: const TextStyle(color: muted, fontSize: 12, fontWeight: FontWeight.w700, letterSpacing: 0.8)),
          const SizedBox(height: 8),
          for (final (i, it) in (g['items'] as List).cast<Map<String, dynamic>>().indexed) _question('${g['name']}:${it['q']}', it['q'] as String, it['a'] as String, first: i == 0),
        ],
      ],
    );
  }

  Widget _question(String key, String q, String a, {required bool first}) {
    final isOpen = open == key;
    return Container(
      decoration: BoxDecoration(border: first ? null : const Border(top: BorderSide(color: divider))),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Tappable(
          autofocus: first,
          onTap: () => setState(() => open = isOpen ? null : key),
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 16),
            child: Row(children: [
              Expanded(child: Text(q, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600, height: 1.3))),
              const SizedBox(width: 12),
              AnimatedRotation(turns: isOpen ? 0.5 : 0, duration: const Duration(milliseconds: 160), child: const Icon(Icons.keyboard_arrow_down_rounded, color: muted)),
            ]),
          ),
        ),
        if (isOpen) Padding(padding: const EdgeInsets.only(bottom: 16), child: Text(a, style: const TextStyle(color: muted, fontSize: 15, height: 1.5))),
      ]),
    );
  }

  Widget _legal(Map<String, dynamic> d) {
    final sections = (d['sections'] as List).cast<Map<String, dynamic>>();
    if (keys.length != sections.length) {
      keys
        ..clear()
        ..addAll([for (final _ in sections) GlobalKey()]);
    }
    final note = d['note'] as Map<String, dynamic>;
    return TvTextScroll(controller: scroll, child: ListView(
      controller: scroll,
      padding: const EdgeInsets.fromLTRB(pagePad, 4, pagePad, 48),
      children: [
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
          alignment: Alignment.centerLeft,
          child: Align(
            alignment: Alignment.centerLeft,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
              decoration: BoxDecoration(border: Border.all(color: divider), borderRadius: BorderRadius.circular(8)),
              child: Text(d['tag'] as String, style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w700, letterSpacing: 1)),
            ),
          ),
        ),
        const SizedBox(height: 6),
        _title(d['title'] as String, d['subtitle'] as String),
        const SizedBox(height: 12),
        Text(d['updated'] as String, style: const TextStyle(color: muted, fontSize: 13)),
        const SizedBox(height: 22),
        Container(
          padding: const EdgeInsets.all(16),
          decoration: _box,
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(note['title'] as String, style: const TextStyle(fontWeight: FontWeight.w700)),
            const SizedBox(height: 4),
            Text(note['body'] as String, style: const TextStyle(color: muted, fontSize: 13, height: 1.4)),
          ]),
        ),
        const SizedBox(height: 14),
        if (!isTv) Container(
          padding: const EdgeInsets.all(18),
          decoration: _box,
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            const Text('ON THIS PAGE', style: TextStyle(color: muted, fontSize: 12, fontWeight: FontWeight.w700, letterSpacing: 0.8)),
            const SizedBox(height: 10),
            for (final (i, s) in sections.indexed)
              Tappable(
                onTap: () => Scrollable.ensureVisible(keys[i].currentContext!, duration: const Duration(milliseconds: 300), curve: Curves.easeOut),
                child: Padding(padding: const EdgeInsets.symmetric(vertical: 6), child: Text(s['heading'] as String, style: const TextStyle(color: muted, fontSize: 15))),
              ),
          ]),
        ),
        for (final (i, s) in sections.indexed) _section(i, s),
      ],
    ));
  }

  Widget _section(int i, Map<String, dynamic> s) {
    final paragraphs = (s['paragraphs'] as List?)?.cast<String>() ?? const [];
    final highlights = (s['highlights'] as List?)?.cast<Map<String, dynamic>>() ?? const [];
    final cards = (s['cards'] as List?)?.cast<Map<String, dynamic>>() ?? const [];
    return Column(key: keys[i], crossAxisAlignment: CrossAxisAlignment.start, children: [
      const SizedBox(height: 36),
      Row(children: [
        Flexible(child: Text('${i + 1}. ${s['heading']}', style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w700))),
        if (s['badge'] != null)
          Container(
            margin: const EdgeInsets.only(left: 10),
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
            decoration: BoxDecoration(color: const Color(0x1AFFFFFF), borderRadius: BorderRadius.circular(6)),
            child: Text((s['badge'] as String).toUpperCase(), style: const TextStyle(fontSize: 11, fontWeight: FontWeight.w700, letterSpacing: 0.6)),
          ),
      ]),
      for (final p in paragraphs) Padding(padding: const EdgeInsets.only(top: 10), child: Text(p, style: const TextStyle(color: muted, fontSize: 15, height: 1.5))),
      for (final h in highlights)
        Container(
          width: double.infinity,
          margin: const EdgeInsets.only(top: 12),
          padding: const EdgeInsets.all(16),
          decoration: BoxDecoration(color: accent.withValues(alpha: 0.07), borderRadius: BorderRadius.circular(14), border: Border.all(color: accent.withValues(alpha: 0.3))),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(h['title'] as String, style: const TextStyle(fontWeight: FontWeight.w700)),
            const SizedBox(height: 4),
            Text(h['body'] as String, style: const TextStyle(color: muted, fontSize: 14, height: 1.4)),
          ]),
        ),
      for (final c in cards)
        Container(
          width: double.infinity,
          margin: const EdgeInsets.only(top: 12),
          padding: const EdgeInsets.all(16),
          decoration: _box,
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(c['title'] as String, style: const TextStyle(fontWeight: FontWeight.w700)),
            if (c['body'] != null) Padding(padding: const EdgeInsets.only(top: 6), child: Text(c['body'] as String, style: const TextStyle(color: muted, fontSize: 14, height: 1.45))),
            for (final b in (c['bullets'] as List?)?.cast<String>() ?? const <String>[])
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  const Padding(padding: EdgeInsets.only(top: 8, right: 10), child: SizedBox(width: 4, height: 4, child: DecoratedBox(decoration: BoxDecoration(color: muted, shape: BoxShape.circle)))),
                  Expanded(child: Text(b, style: const TextStyle(color: muted, fontSize: 14, height: 1.45))),
                ]),
              ),
          ]),
        ),
      if (s['footnote'] != null) Padding(padding: const EdgeInsets.only(top: 14), child: Text(s['footnote'] as String, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 14))),
    ]);
  }
}
