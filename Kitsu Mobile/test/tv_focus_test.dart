import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kitsu/screens/tv_search.dart';
import 'package:kitsu/tv.dart';
import 'package:kitsu/widgets/settings_parts.dart';
import 'package:kitsu/widgets/ui.dart';

/// The page as the TV shows it, with the app's own focus rules.
Widget tv(Widget child) => MaterialApp(
      builder: (_, c) => FocusTraversalGroup(policy: tvTraversal(), child: c!),
      home: Scaffold(body: child),
    );

Future<void> press(WidgetTester t, LogicalKeyboardKey k) async {
  await t.sendKeyEvent(k);
  await t.pumpAndSettle();
}

void main() {
  setUp(() => isTv = true);
  tearDown(() => isTv = false);

  testWidgets('OK taps once, and holding it runs the other action instead', (t) async {
    var taps = 0, holds = 0;
    await t.pumpWidget(tv(Tappable(autofocus: true, onTap: () => taps++, onHold: () => holds++, child: const Text('x'))));
    await t.pump();
    await press(t, LogicalKeyboardKey.select);
    expect((taps, holds), (1, 0));
    await t.sendKeyDownEvent(LogicalKeyboardKey.select);
    await t.sendKeyRepeatEvent(LogicalKeyboardKey.select);
    await t.sendKeyRepeatEvent(LogicalKeyboardKey.select);
    await t.sendKeyUpEvent(LogicalKeyboardKey.select);
    expect((taps, holds), (1, 1));
  });

  testWidgets('a page that loads under a dialog leaves the remote on the dialog', (t) async {
    final loaded = ValueNotifier(false);
    var details = 0, updates = 0;
    await t.pumpWidget(tv(ValueListenableBuilder(
      valueListenable: loaded,
      builder: (_, ready, _) => ready ? Tappable(autofocus: true, onTap: () => details++, child: const Text('Details')) : const SizedBox(),
    )));
    final context = t.element(find.byType(Scaffold));
    showDialog<void>(context: context, builder: (c) => AlertDialog(actions: [TextButton(autofocus: true, onPressed: () { updates++; Navigator.pop(c); }, child: const Text('Update'))]));
    await t.pumpAndSettle();
    loaded.value = true;
    await t.pumpAndSettle();
    await press(t, LogicalKeyboardKey.select);
    expect((details, updates), (0, 1));
    // With the dialog gone the page gets the remote.
    await press(t, LogicalKeyboardKey.select);
    expect((details, updates), (1, 1));
  });

  testWidgets('moving through shelves scrolls the focused card into view', (t) async {
    await t.pumpWidget(tv(ListView(children: [
      const SizedBox(height: 300),
      for (var r = 0; r < 4; r++)
        SizedBox(
          height: 260,
          child: ListView(scrollDirection: Axis.horizontal, children: [
            for (var i = 0; i < 20; i++) Tappable(autofocus: r == 0 && i == 0, onTap: () {}, child: SizedBox(width: 150, child: Text('$r-$i'))),
          ]),
        ),
    ])));
    await t.pumpAndSettle();
    for (var i = 0; i < 10; i++) {
      await press(t, LogicalKeyboardKey.arrowRight);
    }
    await press(t, LogicalKeyboardKey.arrowDown);
    await press(t, LogicalKeyboardKey.arrowDown);
    final box = FocusManager.instance.primaryFocus!.rect;
    expect(const Rect.fromLTWH(0, 0, 800, 600).contains(box.center), isTrue, reason: '$box');
    expect(find.text('2-0').evaluate().isNotEmpty || find.textContaining('2-').evaluate().isNotEmpty, isTrue);
  });

  testWidgets('a settings switch is flipped from its row', (t) async {
    bool? now;
    await t.pumpWidget(tv(SettingRow(title: 'Skip intros', trailing: KitsuSwitch(on: false, onChanged: (v) => now = v))));
    await press(t, LogicalKeyboardKey.arrowDown);
    await press(t, LogicalKeyboardKey.select);
    expect(now, isTrue);
  });

  testWidgets('typing on the TV keyboard', (t) async {
    t.view.physicalSize = const Size(1920, 1080);
    t.view.devicePixelRatio = 2;
    addTearDown(t.view.reset);
    var text = '';
    await t.pumpWidget(StatefulBuilder(
      builder: (_, set) => tv(TvSearch(text: text, scopes: const ['Anime', 'Movies', 'TV Shows'], scope: 0, results: null, onText: (v) => set(() => text = v), onScope: (_) {}, onRetry: () {})),
    ));
    await t.pumpAndSettle();
    await press(t, LogicalKeyboardKey.select); // a
    await press(t, LogicalKeyboardKey.arrowRight);
    await press(t, LogicalKeyboardKey.select); // b
    await press(t, LogicalKeyboardKey.arrowDown);
    await press(t, LogicalKeyboardKey.select); // h
    expect(text, 'abh');
    expect(t.takeException(), isNull);
  });
}
