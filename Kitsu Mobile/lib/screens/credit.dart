import 'package:flutter/material.dart';

import '../core.dart';
import '../format.dart';
import '../theme.dart';
import '../widgets/state.dart';
import '../widgets/ui.dart';
import 'search.dart';

/// Everything a studio, company or person worked on. [id] is the title the name was picked from.
class CreditScreen extends StatefulWidget {
  const CreditScreen({super.key, required this.id, required this.name});

  final int id;
  final String name;

  @override
  State<CreditScreen> createState() => _CreditScreenState();
}

class _CreditScreenState extends State<CreditScreen> {
  final items = <Json>[];
  int page = 0;
  bool more = true;
  bool loading = false;
  Object? error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    if (loading) return;
    setState(() {
      loading = true;
      error = null;
    });
    try {
      final found = await ask('credit_titles', {'id': widget.id, 'name': widget.name, 'page': page + 1}) as Json;
      if (!mounted) return;
      final seen = {for (final a in items) a['id']};
      items.addAll((found['items'] as List<dynamic>).cast<Json>().where((a) => !seen.contains(a['id'])));
      more = found['more'] as bool;
      page++;
    } catch (e) {
      if (!mounted) return;
      error = e;
    }
    setState(() => loading = false);
  }

  Widget _footer() {
    if (error != null) return ErrorView(error: error!, onRetry: _load);
    if (loading) {
      return Column(children: [for (var i = 0; i < (items.isEmpty ? 6 : 1); i++) const Padding(padding: EdgeInsets.only(bottom: 12), child: Block(height: 84))]);
    }
    if (items.isEmpty) return Text('Nothing found for ${widget.name}.', style: const TextStyle(color: muted));
    if (!more) return const SizedBox.shrink();
    return PrimaryButton(label: 'Load more', icon: Icons.expand_more_rounded, expand: true, onTap: _load);
  }

  @override
  Widget build(BuildContext context) => Scaffold(
        body: SafeArea(
          bottom: false,
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(4, 8, pagePad, 8),
              child: Row(children: [
                Tappable(onTap: () => Navigator.of(context).maybePop(), child: const Padding(padding: EdgeInsets.all(12), child: Icon(Icons.arrow_back_rounded))),
                Expanded(child: Text(widget.name, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w700))),
              ]),
            ),
            Expanded(
              child: ListView.builder(
                padding: EdgeInsets.fromLTRB(pagePad, 4, pagePad, 32 + MediaQuery.paddingOf(context).bottom),
                itemCount: items.length + 1,
                itemBuilder: (_, i) => i == items.length ? _footer() : TitleRow(item: items[i]),
              ),
            ),
          ]),
        ),
      );
}
