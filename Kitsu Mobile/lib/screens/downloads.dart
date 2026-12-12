import 'package:flutter/material.dart';

import '../core.dart';
import '../downloads.dart';
import '../playback.dart';
import '../format.dart';
import '../theme.dart';
import '../widgets/settings_parts.dart';
import '../widgets/state.dart';
import '../widgets/ui.dart';

/// What the phone keeps. Videos you watch are saved while they play, so watching again starts at once.
class DownloadsScreen extends StatefulWidget {
  const DownloadsScreen({super.key});

  @override
  State<DownloadsScreen> createState() => _DownloadsScreenState();
}

class _DownloadsScreenState extends State<DownloadsScreen> {
  num? used;
  bool autoClear = false;
  Object? error;

  @override
  void initState() {
    super.initState();
    _load();
    downloads.refresh();
  }

  Future<void> _load() async {
    try {
      final r = await Future.wait([ask('storage_bytes'), ask('get_setting', {'key': 'auto_clear'})]);
      if (!mounted) return;
      setState(() { used = r[0] as num; autoClear = r[1] == 'on'; error = null; });
    } catch (e) {
      if (mounted) setState(() => error = e);
    }
  }

  Future<void> _clear() async {
    try {
      final left = await ask('clear_storage') as num;
      if (mounted) setState(() => used = left);
    } catch (e) {
      if (mounted) setState(() => error = e);
    }
  }

  Future<void> _auto(bool on) async {
    setState(() => autoClear = on);
    await ask('set_setting', {'key': 'auto_clear', 'value': on ? 'on' : 'off'});
  }

  @override
  Widget build(BuildContext context) => Scaffold(
        body: SafeArea(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(4, 8, pagePad, 0),
                child: Row(children: [
                  Tappable(onTap: () => Navigator.of(context).maybePop(), child: const Padding(padding: EdgeInsets.all(12), child: Icon(Icons.arrow_back_rounded))),
                  const Text('Downloads', style: TextStyle(fontSize: 24, fontWeight: FontWeight.w700, letterSpacing: -0.3)),
                ]),
              ),
              Expanded(
                child: error != null
                    ? ErrorView(error: error!, onRetry: _load)
                    : ListView(
                        padding: const EdgeInsets.symmetric(horizontal: pagePad),
                        children: [
                          const SizedBox(height: 12),
                          ListenableBuilder(
                            listenable: downloads,
                            builder: (context, _) => downloads.items.isEmpty
                                ? const Padding(
                                    padding: EdgeInsets.symmetric(vertical: 20),
                                    child: Text('Nothing downloaded yet. Tap the download icon on an episode or a movie.', style: TextStyle(color: muted, height: 1.4)),
                                  )
                                : Column(children: [for (final d in downloads.items) _Row(item: d, onChanged: _load)]),
                          ),
                          const SizedBox(height: 8),
                          SettingsSection(title: 'Saved on this phone', rows: [
                            SettingRow(
                              title: 'Saved videos',
                              hint: used == null ? 'Checking' : used! <= 0 ? 'Nothing is stored.' : '${sizeLabel(used!)} on this phone.',
                              trailing: RowButton(label: 'Clear', onTap: _clear),
                            ),
                            SettingRow(
                              title: 'Delete after watching',
                              hint: 'Frees space when you leave a video. Off by default, so a video you watched again starts at once.',
                              trailing: KitsuSwitch(on: autoClear, onChanged: _auto),
                            ),
                          ]),
                        ],
                      ),
              ),
            ],
          ),
        ),
      );
}

/// One download: poster, name, progress or size, and a delete button.
class _Row extends StatelessWidget {
  const _Row({required this.item, required this.onChanged});

  final Json item;
  final VoidCallback onChanged;

  @override
  Widget build(BuildContext context) {
    final a = item['anime'] as Json;
    final episode = item['episode'] as int;
    final state = item['state'] as String;
    final progress = (item['progress'] as num).toDouble();
    final done = state == 'done';
    final total = (item['total'] as num).toInt();
    final bytes = (item['bytes'] as num).toInt();
    final note = switch (state) {
      'done' => 'Saved  ·  ${sizeLabel(total)}',
      'failed' => (item['message'] as String?) ?? 'Could not download',
      'starting' => 'Starting',
      _ => '${(progress * 100).round()}%  ·  ${sizeLabel(bytes)} of ${sizeLabel(total)}',
    };
    final label = isMovie(a) ? null : episodeLabel(episode, cinema: isCinema(a));
    return Tappable(
      onTap: done ? () => playEpisode(context, a, episode) : null,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: Row(children: [
          ClipRRect(borderRadius: BorderRadius.circular(10), child: SizedBox(width: 60, height: 86, child: Art(a['cover_url'] as String?))),
          const SizedBox(width: 14),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(a['title'] as String, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600, height: 1.2)),
              if (label != null) Padding(padding: const EdgeInsets.only(top: 2), child: Text(label, style: const TextStyle(color: muted, fontSize: 13))),
              const SizedBox(height: 6),
              if (!done && state != 'failed')
                ClipRRect(borderRadius: BorderRadius.circular(2), child: LinearProgressIndicator(value: progress > 0 ? progress : null, minHeight: 3, backgroundColor: const Color(0x33FFFFFF), color: accent)),
              Padding(padding: const EdgeInsets.only(top: 4), child: Text(note, style: TextStyle(color: state == 'failed' ? accent : muted, fontSize: 13))),
            ]),
          ),
          if (done) const Padding(padding: EdgeInsets.only(left: 6), child: Icon(Icons.play_arrow_rounded, size: 26)),
          Tappable(
            onTap: () async {
              await downloads.remove(a, episode);
              onChanged();
            },
            child: const Padding(padding: EdgeInsets.all(10), child: Icon(Icons.delete_outline_rounded, size: 24, color: muted)),
          ),
        ]),
      ),
    );
  }
}
