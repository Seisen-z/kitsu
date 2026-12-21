import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:url_launcher/url_launcher.dart';

import '../alerts.dart';
import '../core.dart';
import '../theme.dart';
import '../update_dialog.dart';
import '../updates.dart';
import 'info.dart';
import '../widgets/settings_parts.dart';
import '../widgets/state.dart';
import '../widgets/ui.dart';

const _languages = {
  'en': 'English',
  'ja': 'Japanese',
  'es': 'Spanish',
  'pt': 'Portuguese',
  'fr': 'French',
  'de': 'German',
  'it': 'Italian',
  'ar': 'Arabic',
  'ru': 'Russian',
  'ko': 'Korean',
  'zh': 'Chinese',
};

class SettingsScreen extends StatefulWidget {
  const SettingsScreen({super.key});

  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  late Future<List<dynamic>> loaded = _load();
  final values = <String, String?>{};
  Map<String, dynamic> prefs = {};
  String version = '';
  String downloadFolder = '';
  UpdateInfo? update;
  String updateNote = 'Not checked yet';
  bool checking = false;

  @override
  void initState() {
    super.initState();
    installedVersion().then((v) { if (mounted) setState(() => version = v); }, onError: (_) {});
    _checkUpdate(silent: true);
  }

  Future<List<dynamic>> _load() async {
    final r = await Future.wait([
      for (final k in ['subtitle_language', 'notify_episodes', 'player_prefs', 'auto_download']) ask('get_setting', {'key': k}),
    ]);
    values
      ..['subtitle_language'] = r[0] as String?
      ..['notify_episodes'] = r[1] as String?
      ..['auto_download'] = r[3] as String?;
    try {
      final folder = await ask('download_folder');
      if (folder is String) downloadFolder = folder;
    } catch (_) {}
    try {
      prefs = r[2] == null ? {} : jsonDecode(r[2] as String) as Map<String, dynamic>;
    } catch (_) {
      prefs = {};
    }
    return r;
  }

  /// Saved in the same `player_prefs` setting the player and the PC app use.
  Future<void> _setPref(String key, Object value) async {
    final before = prefs[key];
    setState(() => prefs[key] = value);
    try {
      await ask('set_setting', {'key': 'player_prefs', 'value': jsonEncode(prefs)});
    } catch (e) {
      if (!mounted) return;
      setState(() => prefs[key] = before);
      _say(friendly(e));
    }
  }

  Future<void> _pickPref(String key, String title, Map<String, String> options, String fallback) async {
    final current = (prefs[key] as String?) ?? fallback;
    final chosen = await showModalBottomSheet<String>(
      context: context,
      backgroundColor: surface,
      shape: const RoundedRectangleBorder(borderRadius: BorderRadius.vertical(top: Radius.circular(18))),
      builder: (_) => SafeArea(
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          Padding(padding: const EdgeInsets.fromLTRB(20, 16, 20, 8), child: Align(alignment: Alignment.centerLeft, child: Text(title, style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w700)))),
          for (final e in options.entries)
            ListTile(
              title: Text(e.value, style: TextStyle(fontWeight: FontWeight.w600, color: e.key == current ? accent : Colors.white)),
              trailing: e.key == current ? const Icon(Icons.check_rounded, color: accent) : null,
              onTap: () => Navigator.pop(context, e.key),
            ),
        ]),
      ),
    );
    if (mounted && chosen != null) await _setPref(key, chosen);
  }

  Future<void> _checkUpdate({bool silent = false}) async {
    if (checking) return;
    setState(() { checking = true; if (!silent) updateNote = 'Checking'; });
    try {
      final found = await checkForUpdate();
      if (!mounted) return;
      setState(() { update = found; updateNote = found == null ? 'Kitsu is up to date' : 'Version ${found.version} is ready'; });
    } catch (_) {
      if (mounted) setState(() => updateNote = silent ? 'Not checked yet' : 'Could not check. Try again when you are online');
    } finally {
      if (mounted) setState(() => checking = false);
    }
  }

  Future<void> _install() async {
    final u = update;
    if (u == null) return;
    if (u.isApk) return runInAppUpdate(context, u);
    final ok = await launchUrl(Uri.parse(u.url), mode: LaunchMode.externalApplication);
    if (!ok && mounted) _say('Could not open the download link');
  }

  void _say(String text) => showToast(context, text, error: RegExp(r"could not|blocked|can't|went wrong|try again", caseSensitive: false).hasMatch(text));

  Future<void> _set(String key, String value) async {
    final before = values[key];
    setState(() => values[key] = value);
    try {
      await ask('set_setting', {'key': key, 'value': value});
    } catch (e) {
      if (!mounted) return;
      setState(() => values[key] = before);
      _say(friendly(e));
    }
  }

  Future<void> _pickLanguage() async {
    final current = values['subtitle_language'] ?? 'en';
    final code = await showModalBottomSheet<String>(
      context: context,
      backgroundColor: surface,
      shape: const RoundedRectangleBorder(borderRadius: BorderRadius.vertical(top: Radius.circular(18))),
      builder: (_) => SafeArea(
        child: ListView(
          shrinkWrap: true,
          padding: const EdgeInsets.symmetric(vertical: 8),
          children: [
            for (final e in _languages.entries)
              ListTile(
                title: Text(e.value, style: TextStyle(fontWeight: FontWeight.w600, color: e.key == current ? accent : Colors.white)),
                trailing: e.key == current ? const Icon(Icons.check_rounded, color: accent) : null,
                onTap: () => Navigator.pop(context, e.key),
              ),
          ],
        ),
      ),
    );
    if (mounted && code != null) await _set('subtitle_language', code);
  }

  @override
  Widget build(BuildContext context) => SafeArea(
        bottom: false,
        child: Loader(
          future: loaded,
          onRetry: () => setState(() { loaded = _load(); }),
          placeholder: ListView(
            physics: const NeverScrollableScrollPhysics(),
            padding: const EdgeInsets.all(pagePad),
            children: const [
              SizedBox(height: 16),
              Block(width: 140, height: 32),
              SizedBox(height: 28),
              Block(height: 150, radius: 14),
              SizedBox(height: 16),
              Block(height: 70, radius: 14),
              SizedBox(height: 16),
              Block(height: 70, radius: 14),
            ],
          ),
          builder: (_) => ListView(
            padding: EdgeInsets.fromLTRB(pagePad, 16, pagePad, navClearance(context)),
            children: [
              const Text('Settings', style: TextStyle(fontSize: 28, fontWeight: FontWeight.w700, letterSpacing: -0.4)),
              const SizedBox(height: 4),
              const Text('Changes save as you make them.', style: TextStyle(color: muted)),
              SettingsSection(title: 'Playback', rows: [
                SettingRow(
                  title: 'Play the next episode',
                  hint: 'Starts the next episode when one ends.',
                  trailing: KitsuSwitch(on: prefs['autoNext'] != false, onChanged: (v) => _setPref('autoNext', v)),
                ),
                SettingRow(title: 'Skip intros', hint: 'Jumps past the opening when the show has one.', trailing: KitsuSwitch(on: prefs['autoSkipIntro'] == true, onChanged: (v) => _setPref('autoSkipIntro', v))),
                SettingRow(title: 'Skip endings', hint: 'Jumps past the ending credits.', trailing: KitsuSwitch(on: prefs['autoSkipOutro'] == true, onChanged: (v) => _setPref('autoSkipOutro', v))),
                SettingRow(
                  title: 'Picture fit',
                  hint: 'How the video fills the screen.',
                  onTap: () => _pickPref('fit', 'Picture fit', const {'contain': 'Fit', 'cover': 'Fill and crop', 'fill': 'Stretch'}, 'contain'),
                  trailing: Row(mainAxisSize: MainAxisSize.min, children: [
                    Text({'contain': 'Fit', 'cover': 'Fill and crop', 'fill': 'Stretch'}[prefs['fit']] ?? 'Fit', style: const TextStyle(color: muted)),
                    const Icon(Icons.chevron_right_rounded, color: muted),
                  ]),
                ),
              ]),
              SettingsSection(title: 'Subtitles', rows: [
                SettingRow(
                  title: 'Language',
                  hint: 'Chosen when a video has subtitles in this language.',
                  onTap: _pickLanguage,
                  trailing: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(_languages[values['subtitle_language']] ?? 'English', style: const TextStyle(color: muted)),
                      const Icon(Icons.chevron_right_rounded, color: muted),
                    ],
                  ),
                ),
                SettingRow(
                  title: 'Size',
                  onTap: () => _pickPref('subSize', 'Subtitle size', const {'small': 'Small', 'medium': 'Medium', 'large': 'Large'}, 'medium'),
                  trailing: Row(mainAxisSize: MainAxisSize.min, children: [
                    Text({'small': 'Small', 'medium': 'Medium', 'large': 'Large'}[prefs['subSize']] ?? 'Medium', style: const TextStyle(color: muted)),
                    const Icon(Icons.chevron_right_rounded, color: muted),
                  ]),
                ),
                SettingRow(
                  title: 'Style',
                  onTap: () => _pickPref('subStyle', 'Subtitle style', const {'outline': 'Outline', 'box': 'Box'}, 'outline'),
                  trailing: Row(mainAxisSize: MainAxisSize.min, children: [
                    Text({'outline': 'Outline', 'box': 'Box'}[prefs['subStyle']] ?? 'Outline', style: const TextStyle(color: muted)),
                    const Icon(Icons.chevron_right_rounded, color: muted),
                  ]),
                ),
              ]),
              SettingsSection(title: 'Notifications', rows: [
                SettingRow(
                  title: 'New episode alerts',
                  hint: 'Tells you when an episode of a show on your Watching list comes out.',
                  trailing: KitsuSwitch(
                    on: values['notify_episodes'] == 'on',
                    onChanged: (v) async {
                      if (v && !await allowAlerts()) {
                        if (mounted) _say('Alerts are blocked. Allow notifications for Kitsu in the phone settings.');
                        return;
                      }
                      if (!mounted) return;
                      final prev = values['notify_episodes'];
                      setState(() => values['notify_episodes'] = v ? 'on' : 'off');
                      try {
                        await setAlerts(v);
                        if (v) await testAlert();
                      } catch (e) {
                        if (mounted) {
                          setState(() => values['notify_episodes'] = prev ?? 'off');
                          _say(friendly(e));
                        }
                      }
                    },
                  ),
                ),
                SettingRow(
                  title: 'Download new episodes',
                  hint: 'When a new episode comes out for a show you already downloaded, it is saved to your phone right away. Needs episode alerts on.',
                  trailing: KitsuSwitch(
                    on: values['auto_download'] == 'on',
                    onChanged: (v) async {
                      setState(() => values['auto_download'] = v ? 'on' : 'off');
                      await ask('set_setting', {'key': 'auto_download', 'value': v ? 'on' : 'off'}).catchError((_) => null);
                    },
                  ),
                ),
                SettingRow(
                  title: 'Download location',
                  hint: downloadFolder.isEmpty ? 'Saved inside the Kitsu app on your phone' : 'Saved to $downloadFolder. Phones keep downloads inside the app so they stay private.',
                ),
                SettingRow(
                  title: 'Try it',
                  hint: 'Sends a sample alert now.',
                  trailing: RowButton(label: 'Send', onTap: () async {
                    if (!await allowAlerts()) {
                      if (mounted) _say('Alerts are blocked. Allow notifications for Kitsu in the phone settings.');
                      return;
                    }
                    await testAlert();
                  }),
                ),
              ]),
              SettingsSection(title: 'About', rows: [
                SettingRow(title: 'Kitsu', hint: 'Anime, movies and TV in one place', trailing: Text(version.isEmpty ? '' : 'Version $version', style: const TextStyle(color: muted))),
                SettingRow(
                  title: 'Updates',
                  hint: updateNote,
                  trailing: update != null
                      ? RowButton(label: 'Download', onTap: _install)
                      : RowButton(label: checking ? 'Checking' : 'Check', onTap: checking ? () {} : () => _checkUpdate()),
                ),
              ]),
              SettingsSection(title: 'Help and legal', rows: [
                for (final e in const {'faq': 'FAQ', 'terms': 'Terms of Service', 'privacy': 'Privacy Policy'}.entries)
                  SettingRow(
                    title: e.value,
                    onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => InfoScreen(page: e.key))),
                    trailing: const Icon(Icons.chevron_right_rounded, color: muted),
                  ),
              ]),
            ],
          ),
        ),
      );
}
