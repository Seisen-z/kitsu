import 'dart:convert';

import 'src/rust/api.dart' as core;

/// Sends one command to the shared core and decodes the JSON it returns.
/// Every screen goes through this; no logic lives in the Flutter code.
Future<dynamic> ask(String command, [Map<String, dynamic> args = const {}]) async =>
    jsonDecode(await core.call(command: command, args: jsonEncode(args)));

/// Turns any failure into one short sentence. The core reports errors as
/// `{"kind": "...", "message": "..."}`; only the message is shown.
String friendly(Object error) {
  final m = RegExp(r'"message"\s*:\s*("(?:\\.|[^"\\])*")').firstMatch('$error');
  if (m != null) {
    try {
      return jsonDecode(m.group(1)!) as String;
    } catch (_) {}
  }
  return 'Something went wrong. Check your connection and try again.';
}

/// Opens the core's storage. Called once at start.
Future<void> startCore(String dataDir) => core.start(dataDir: dataDir);
