import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_local_notifications/flutter_local_notifications.dart';
import 'package:path_provider/path_provider.dart';
import 'package:workmanager/workmanager.dart';

import 'core.dart';
import 'playback.dart';
import 'src/rust/frb_generated.dart';

/// Tells you when an episode of a show on your Watching list comes out, even with the app closed.
/// Android runs a short check about every 15 minutes (its smallest interval) and shows a notification.
/// The rule is the one the PC app uses: an episode that aired since the last check.
const _setting = 'notify_episodes';
const _task = 'kitsu-episode-alerts';

final _plugin = FlutterLocalNotificationsPlugin();
bool _ready = false;
bool _checking = false;

Future<void> _initNotifications() async {
  if (_ready) return;
  await _plugin.initialize(settings: const InitializationSettings(android: AndroidInitializationSettings('@mipmap/ic_launcher')));
  _ready = true;
}

const _details = NotificationDetails(
  android: AndroidNotificationDetails('episodes', 'New episodes', channelDescription: 'Tells you when an episode on your Watching list is out', importance: Importance.high, priority: Priority.high),
);

const _updateAvailableId = 900001;
const _updateProgressId = 900002;
const _updateAvailableDetails = NotificationDetails(
  android: AndroidNotificationDetails('updates', 'App updates', channelDescription: 'Tells you when a new version of Kitsu is ready', importance: Importance.high, priority: Priority.high),
);

/// Notifies the phone when a newer version of Kitsu is available.
Future<void> showUpdateAvailable(String version) async {
  try {
    await _initNotifications();
    await _plugin.show(
      id: _updateAvailableId,
      title: 'Kitsu update available',
      body: 'Version $version is ready to download inside the app.',
      notificationDetails: _updateAvailableDetails,
    );
  } catch (_) {}
}

/// Shows or updates an ongoing progress bar in the notification shade while downloading an update APK.
Future<void> showUpdateProgress(String version, int received, int total) async {
  try {
    await _initNotifications();
    final hasTotal = total > 0;
    final percent = hasTotal ? ((received * 100) ~/ total).clamp(0, 100) : 0;
    final gotMb = (received / (1024 * 1024)).toStringAsFixed(1);
    final body = hasTotal ? '$percent%  ·  $gotMb / ${(total / (1024 * 1024)).toStringAsFixed(1)} MB' : '$gotMb MB downloaded';
    await _plugin.show(
      id: _updateProgressId,
      title: 'Downloading Kitsu $version',
      body: body,
      notificationDetails: NotificationDetails(
        android: AndroidNotificationDetails(
          'update_progress',
          'Update downloads',
          channelDescription: 'Shows progress while downloading a Kitsu update',
          importance: Importance.low,
          priority: Priority.low,
          onlyAlertOnce: true,
          ongoing: true,
          autoCancel: false,
          showProgress: true,
          maxProgress: 100,
          progress: percent,
          indeterminate: !hasTotal,
        ),
      ),
    );
  } catch (_) {}
}

/// Replaces the download progress notification when the update finishes or fails.
Future<void> showUpdateDone(String version, {String? error}) async {
  try {
    await _initNotifications();
    await _plugin.show(
      id: _updateProgressId,
      title: error == null ? 'Kitsu $version ready to install' : 'Update download failed',
      body: error ?? 'Open the installer to finish updating.',
      notificationDetails: _updateAvailableDetails,
    );
  } catch (_) {}
}

/// Asks Android for the right to show alerts. True when alerts can be shown.
Future<bool> allowAlerts() async {
  await _initNotifications();
  final android = _plugin.resolvePlatformSpecificImplementation<AndroidFlutterLocalNotificationsPlugin>();
  return await android?.requestNotificationsPermission() ?? true;
}

Future<void> testAlert() async {
  await _initNotifications();
  await _plugin.show(id: 0, title: 'Kitsu', body: 'Alerts are on. You will be told when a new episode is out.', notificationDetails: _details);
}

/// Looks for episodes that aired since the last check and notifies for each one on the Watching list.
Future<void> checkEpisodes() async {
  if (_checking) return;
  _checking = true;
  try {
    if (await ask('get_setting', {'key': _setting}) != 'on') return;
    await _initNotifications();
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    final last = int.tryParse(await ask('get_setting', {'key': 'notify_last'}) as String? ?? '') ?? now;
    final watching = {for (final e in (await ask('watchlist', {'status': 'Watching'})) as List<dynamic>) ((e as Map)['anime'] as Map)['id']};
    // Shows with something already saved on the phone get their new episode saved too, when the person turned that on.
    final auto = await ask('get_setting', {'key': 'auto_download'}) == 'on';
    final saved = <dynamic>{};
    if (auto) {
      try {
        for (final d in (await ask('download_list')) as List<dynamic>) {
          saved.add(((d as Map)['anime'] as Map)['id']);
        }
      } catch (_) {}
    }
    if (watching.isNotEmpty) {
      final seen = <String>{};
      for (var page = 1; page <= 5; page++) {
        final items = ((await ask('latest_episodes', {'page': page})) as List<dynamic>).cast<Map<String, dynamic>>();
        if (items.isEmpty) break;
        var oldest = now;
        for (final s in items) {
          final anime = s['anime'] as Map<String, dynamic>;
          final airing = s['airing'] as Map<String, dynamic>;
          final at = airing['airs_at'] as int;
          if (at < oldest) oldest = at;
          final key = '${anime['id']}:${airing['episode']}';
          if (watching.contains(anime['id']) && at <= now && at > last && seen.add(key)) {
            var body = 'Episode ${airing['episode']} is out now';
            if (auto && saved.contains(anime['id']) && await _autoDownload(anime, airing['episode'] as int)) body += '. Saving it to your phone';
            await _plugin.show(id: (anime['id'] as int) * 1000 + (airing['episode'] as int) % 1000, title: anime['title'] as String, body: body, notificationDetails: _details);
          }
        }
        if (oldest <= last) break;
      }
    }
    await ask('set_setting', {'key': 'notify_last', 'value': '$now'});
  } finally {
    _checking = false;
  }
}

/// Starts saving a new episode. False when no source has it yet.
Future<bool> _autoDownload(Map<String, dynamic> anime, int episode) async {
  try {
    final list = await findReleases(anime, episode);
    if (list.isEmpty) return false;
    await ask('download_start', {'anime': anime, 'episode': episode, 'magnet': list.first['magnet']});
    return true;
  } catch (_) {
    return false;
  }
}

/// Runs in the background, with the app closed. It opens the core the same way the app does.
@pragma('vm:entry-point')
void alertsDispatcher() {
  Workmanager().executeTask((task, input) async {
    try {
      WidgetsFlutterBinding.ensureInitialized();
      await RustLib.init();
      final dir = await getApplicationSupportDirectory();
      await startCore(dir.path);
      await checkEpisodes();
      return true;
    } catch (_) {
      return false;
    }
  });
}

/// Turns the background check on or off to match the setting. Safe to call more than once.
Future<void> applyAlerts() async {
  final on = await ask('get_setting', {'key': _setting}) == 'on';
  await Workmanager().initialize(alertsDispatcher);
  if (on) {
    await Workmanager().registerPeriodicTask(_task, _task, frequency: const Duration(minutes: 15), constraints: Constraints(networkType: NetworkType.connected), existingWorkPolicy: ExistingPeriodicWorkPolicy.keep);
  } else {
    await Workmanager().cancelByUniqueName(_task);
  }
}

/// Called when the switch changes. Starts counting from now, so old episodes are not announced.
Future<void> setAlerts(bool on) async {
  await ask('set_setting', {'key': _setting, 'value': on ? 'on' : 'off'});
  if (on) await ask('set_setting', {'key': 'notify_last', 'value': '${DateTime.now().millisecondsSinceEpoch ~/ 1000}'});
  await applyAlerts();
}

Timer? _open;

/// While the app is open it also checks every few minutes, so an alert does not wait for Android's schedule.
void startOpenChecks() {
  _open?.cancel();
  _open = Timer.periodic(const Duration(minutes: 3), (_) => checkEpisodes().catchError((_) {}));
  checkEpisodes().catchError((_) {});
}
