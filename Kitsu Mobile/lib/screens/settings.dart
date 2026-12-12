import 'package:flutter/material.dart';

import '../alerts.dart';
import '../core.dart';
import '../format.dart';
import '../theme.dart';
import '../widgets/settings_parts.dart';
import '../widgets/state.dart';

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
  num? used;

  Future<List<dynamic>> _load() async {
    final r = await Future.wait([
      for (final k in ['auto_clear', 'subtitle_language', 'notify_episodes']) ask('get_setting', {'key': k}),
      ask('storage_bytes'),
    ]);
    values
      ..['auto_clear'] = r[0] as String?
      ..['subtitle_language'] = r[1] as String?
      ..['notify_episodes'] = r[2] as String?;
    used = r[3] as num;
    return r;
  }

  void _say(String text) => ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(text)));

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

  Future<void> _clear() async {
    try {
      await ask('clear_storage');
      final bytes = await ask('storage_bytes') as num;
      if (!mounted) return;
      setState(() => used = bytes);
      _say('Saved videos removed');
    } catch (e) {
      if (mounted) _say(friendly(e));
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
    if (code != null) await _set('subtitle_language', code);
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
              SettingsSection(title: 'Storage', rows: [
                SettingRow(
                  title: 'Saved videos',
                  hint: (used ?? 0) <= 0 ? 'Nothing is stored.' : '${sizeLabel(used!)} on this phone.',
                  trailing: RowButton(label: 'Clear', onTap: _clear),
                ),
                SettingRow(
                  title: 'Delete after watching',
                  hint: 'Frees space when you leave a video. Off by default, so a video you watched again starts at once.',
                  trailing: KitsuSwitch(on: values['auto_clear'] == 'on', onChanged: (v) => _set('auto_clear', v ? 'on' : 'off')),
                ),
              ]),
              SettingsSection(title: 'Playback', rows: [
                SettingRow(
                  title: 'Subtitle language',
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
              ]),
              SettingsSection(title: 'Notifications', rows: [
                SettingRow(
                  title: 'New episode alerts',
                  hint: 'Tells you when an episode of a show on your Watching list comes out.',
                  trailing: KitsuSwitch(
                    on: values['notify_episodes'] == 'on',
                    onChanged: (v) async {
                      if (v && !await allowAlerts()) return _say('Alerts are blocked. Allow notifications for Kitsu in the phone settings.');
                      setState(() => values['notify_episodes'] = v ? 'on' : 'off');
                      await setAlerts(v);
                      if (v) await testAlert();
                    },
                  ),
                ),
              ]),
              const SettingsSection(title: 'About', rows: [
                SettingRow(title: 'Kitsu', hint: 'Anime, movies and TV in one place', trailing: Text('Version 0.1.0', style: TextStyle(color: muted))),
              ]),
            ],
          ),
        ),
      );
}
