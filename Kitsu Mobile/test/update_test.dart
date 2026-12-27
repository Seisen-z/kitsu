import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kitsu/update_dialog.dart';
import 'package:kitsu/updates.dart';

void main() {
  test('a download that drops carries on from where it was', () async {
    // Flutter's tests block real connections. This one talks to a server of its own.
    HttpOverrides.global = null;
    final data = [for (var i = 0; i < 300000; i++) i % 251];
    final ranges = <String?>[];
    final server = await ServerSocket.bind('127.0.0.1', 0);
    server.listen((s) async {
      final head = String.fromCharCodes(await s.first);
      final range = RegExp(r'range: bytes=(\d+)-', caseSensitive: false).firstMatch(head)?.group(1);
      ranges.add(range);
      final from = int.parse(range ?? '0');
      s.write('HTTP/1.1 ${range == null ? '200 OK' : '206 Partial Content'}\r\ncontent-length: ${data.length - from}\r\nconnection: close\r\n\r\n');
      // The first two answers break off early.
      s.add(data.sublist(from, ranges.length < 3 ? from + 100000 : null));
      await s.flush();
      s.destroy();
    });
    final dir = await Directory.systemTemp.createTemp('kitsu_update');
    final file = File('${dir.path}/a.apk');
    var seen = (0, 0);
    await fetchWithResume(Uri.parse('http://127.0.0.1:${server.port}/a.apk'), file, pause: Duration.zero, onProgress: (r, t) => seen = (r, t));
    expect(await file.readAsBytes(), data);
    expect(ranges.first, null);
    expect(ranges.length, greaterThan(1));
    expect(seen, (data.length, data.length));
    await server.close();
    await dir.delete(recursive: true);
  });

  testWidgets('the update window fits a TV and a phone', (tester) async {
    for (final size in const [Size(960, 540), Size(360, 700), Size(700, 330)]) {
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      await tester.pumpWidget(const MaterialApp(home: Scaffold(body: UpdateWindow(info: UpdateInfo(version: '1.3.0', url: ''), autoStart: false))));
      expect(find.text('Updating Kitsu to 1.3.0'), findsOneWidget);
      expect(tester.takeException(), null);
    }
    tester.view.reset();
  });
}
