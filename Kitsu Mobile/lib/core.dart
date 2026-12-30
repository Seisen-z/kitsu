import 'dart:convert';

import 'src/rust/api.dart' as core;

/// Sends one command to the shared core and decodes the JSON it returns.
/// Every screen goes through this; no logic lives in the Flutter code.
Future<dynamic> ask(String command, [Map<String, dynamic> args = const {}]) async =>
    jsonDecode(await core.call(command: command, args: jsonEncode(args)));

final _memo = <String, ({DateTime at, Future<dynamic> value})>{};

/// Like [ask], but remembers successful replies in memory for [ttl] and shares in-flight requests.
/// Makes switching tabs, opening categories, and navigating back instant on phones and TVs.
Future<dynamic> askCached(
  String command, [
  Map<String, dynamic> args = const {},
  Duration ttl = const Duration(minutes: 10),
]) {
  final key = '$command:${jsonEncode(args)}';
  final now = DateTime.now();
  final hit = _memo[key];
  if (hit != null && now.difference(hit.at) < ttl) return hit.value;
  final future = ask(command, args);
  _memo[key] = (at: now, value: future);
  future.catchError((_) {
    if (identical(_memo[key]?.value, future)) _memo.remove(key);
    return null;
  });
  if (_memo.length > 300) _memo.remove(_memo.keys.first);
  return future;
}

/// Drops a single cached command entry so retry fetches fresh data.
void forgetCached(String command, [Map<String, dynamic> args = const {}]) {
  _memo.remove('$command:${jsonEncode(args)}');
}

/// Turns any failure into one short sentence. The core reports errors as
/// `{"kind": "...", "message": "..."}`; only the message is shown.
String friendly(Object error) {
  final text = '$error';
  final m = RegExp(r'"message"\s*:\s*("(?:\\.|[^"\\])*")').firstMatch(text);
  final k = RegExp(r'"kind"\s*:\s*"(\w+)"').firstMatch(text)?.group(1);
  String message = '';
  if (m != null) {
    try {
      message = jsonDecode(m.group(1)!) as String;
    } catch (_) {}
  }
  if (RegExp(r'^Could not reach the (link|video)', caseSensitive: false).hasMatch(message)) return "This video isn't available right now. Try again, or pick another source.";
  if (k == 'RateLimited') return 'Too many requests right now. Wait a moment and try again.';
  // Words that only make sense to a developer: request failures, addresses, status codes, parser complaints.
  final technical = RegExp(r'error sending|https?:|url|os error|tcp|dns|tls|certificate|timed out|timeout|connect|status \d|reqwest|hyper|json|expected |unexpected|panick|exception|\{|\}|unreadable|sent something', caseSensitive: false);
  if (message.isEmpty || technical.hasMatch(message) || message.startsWith('Could not reach')) {
    return k == 'Storage' || k == 'Invalid' || k == 'NotFound' ? (message.isNotEmpty && !technical.hasMatch(message) ? message : 'Something went wrong. Please try again.') : "Can't connect right now. Check your internet and try again.";
  }
  return message;
}

/// Opens the core's storage. Called once at start.
Future<void> startCore(String dataDir) => core.start(dataDir: dataDir);

String? _imageBase;

/// Asks the core where pictures are cached. Called once after the core starts.
Future<void> loadImageBase() async {
  try {
    _imageBase = await ask('image_base') as String;
  } catch (_) {
    _imageBase = null;
  }
}

/// A picture address that goes through the core's disk cache: fetched once, then instant on every visit.
String cachedImage(String url) => _imageBase == null || !url.startsWith('http') ? url : '$_imageBase?u=${Uri.encodeQueryComponent(url)}';
