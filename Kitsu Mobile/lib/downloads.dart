import 'dart:async';

import 'package:flutter/material.dart';

import 'core.dart';
import 'format.dart';

/// What is downloading or saved on the phone. One list for the whole app, refreshed while anything is running.
class DownloadsState extends ChangeNotifier {
  List<Json> items = const [];
  Timer? _timer;
  bool _refreshing = false;

  /// Episodes whose download was just tapped and is still being set up. They show a spinner at once.
  final pending = <String>{};
  bool isPending(Json anime, int episode) => pending.contains(key(anime, episode));

  static String key(Json anime, int episode) => '${anime['id']}:$episode';

  Json? find(Json anime, int episode) {
    final k = key(anime, episode);
    for (final d in items) {
      if (key(d['anime'] as Json, d['episode'] as int) == k) return d;
    }
    return null;
  }

  /// Reads the list from the core. This also resumes unfinished downloads after the app was closed.
  Future<void> refresh() async {
    if (_refreshing) return;
    _refreshing = true;
    try {
      items = ((await ask('download_list')) as List<dynamic>).cast<Json>();
      notifyListeners();
    } catch (_) {
    } finally {
      _refreshing = false;
    }
    final running = items.any((d) => d['state'] != 'done' && d['state'] != 'failed');
    if (running && _timer == null) {
      _timer = Timer.periodic(const Duration(seconds: 1), (_) => refresh());
    } else if (!running) {
      _timer?.cancel();
      _timer = null;
    }
  }

  /// Starts saving one episode or movie from the mirror the viewer picked. Returns a problem, or null when it started.
  Future<String?> start(Json anime, int episode, String magnet) async {
    try {
      await ask('download_start', {'anime': anime, 'episode': episode, 'magnet': magnet});
      await refresh();
      return null;
    } catch (e) {
      return friendly(e);
    }
  }

  /// Marks an episode as starting right away, so the button reacts on the tap instead of after the lookup.
  void begin(Json anime, int episode) {
    pending.add(key(anime, episode));
    notifyListeners();
  }

  void end(Json anime, int episode) {
    pending.remove(key(anime, episode));
    notifyListeners();
  }

  Future<void> remove(Json anime, int episode) async {
    try {
      await ask('download_remove', {'anime_id': anime['id'], 'episode': episode});
    } catch (_) {}
    await refresh();
  }

  /// The magnet of a finished download, so it plays from the phone with no internet.
  String? savedMagnet(Json anime, int episode) {
    final d = find(anime, episode);
    return d != null && d['state'] == 'done' ? d['magnet'] as String : null;
  }
}

final downloads = DownloadsState();
