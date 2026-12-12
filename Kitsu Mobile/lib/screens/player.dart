import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';
import 'package:screen_brightness/screen_brightness.dart';
import 'package:volume_controller/volume_controller.dart';
import 'package:wakelock_plus/wakelock_plus.dart';

import '../core.dart';
import '../format.dart';
import '../downloads.dart';
import '../playback.dart';
import '../theme.dart';
import '../widgets/ui.dart';

const _saveEvery = Duration(seconds: 5);
const _hideAfter = Duration(seconds: 3);
const _speeds = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
const _firstOutsideId = 1000000; // core: subtitle tracks from outside files start here

const _languageNames = {
  'en': ['eng', 'english'], 'ja': ['jpn', 'japanese'], 'es': ['spa', 'spanish'], 'pt': ['por', 'portuguese'],
  'fr': ['fre', 'fra', 'french'], 'de': ['ger', 'deu', 'german'], 'it': ['ita', 'italian'], 'ar': ['ara', 'arabic'],
  'ru': ['rus', 'russian'], 'ko': ['kor', 'korean'], 'zh': ['chi', 'zho', 'chinese'],
};

/// One subtitle choice: a track inside the video (played by the player itself)
/// or a file from outside (cues from the core, for movies and shows).
class _Sub {
  _Sub({required this.key, required this.label, required this.language, this.track, this.coreId});
  final String key;
  final String label;
  final String language;
  final SubtitleTrack? track;
  final int? coreId;
}

class PlayerScreen extends StatefulWidget {
  const PlayerScreen({super.key, required this.anime, required this.episode, this.input});

  final Json anime;
  final int episode;

  /// A magnet or link. When null, the saved mirror or the best release is used.
  final String? input;

  @override
  State<PlayerScreen> createState() => _PlayerScreenState();
}

class _PlayerScreenState extends State<PlayerScreen> with WidgetsBindingObserver {
  late final Player player = Player(configuration: const PlayerConfiguration(title: 'Kitsu', bufferSize: 64 * 1024 * 1024));
  late final VideoController video = VideoController(player);
  final subs = <StreamSubscription>[];

  // What is loading, or what went wrong.
  String? error;
  double? ready; // how much of the start is downloaded, 0 to 1
  String status = 'Finding the video';
  bool opened = false; // the player has the video
  bool picture = false; // the first picture has been drawn

  // The stream and what came with it.
  String? streamId;
  String? streamUrl;
  String? magnet;
  double resume = 0;
  Json? details;
  List<Json>? mirrors;

  // Playback state.
  bool playing = false;
  bool buffering = true;
  Duration duration = Duration.zero;
  final position = ValueNotifier(Duration.zero);
  double speed = 1;
  bool controls = true;
  bool seeking = false;
  String? toast;
  Timer? hideTimer, toastTimer, saveTimer, readyTimer, skipTimer;
  bool finished = false;
  bool _checkedResume = false;
  int playedMs = 0; // time spent actually playing in this session
  bool leaving = false;
  int attempt = 0;

  // Subtitles and sound.
  List<_Sub> outside = [];
  bool outsideDone = false;
  bool chose = false;
  String subKey = 'off';
  final loadedCues = <int, SubtitleTrack>{};
  int subDelayMs = 0;
  // Same names and defaults as the PC app's player settings.
  String subSize = 'medium'; // small, medium, large
  String subStyle = 'outline'; // outline, box
  bool autoNext = true;
  int soundDelayMs = 0;

  // Skip.
  Map<String, dynamic> aniSkip = {};
  Map<String, dynamic> fileSkip = {};
  final skipNow = ValueNotifier<String?>(null);

  bool get cinema => isCinema(widget.anime);
  int get animeId => widget.anime['id'] as int;
  String get subDelayKey => 'subdelay-$animeId-${widget.episode}';
  String get soundDelayKey => 'sync-$animeId';

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    SystemChrome.setPreferredOrientations([DeviceOrientation.landscapeLeft, DeviceOrientation.landscapeRight]);
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
    WakelockPlus.enable();
    VolumeController.instance.showSystemUI = false;
    _listen();
    _start();
  }

  void _listen() {
    subs.addAll([
      player.stream.playing.listen((v) {
        if (!mounted) return;
        setState(() => playing = v);
        v ? _armHide() : hideTimer?.cancel();
      }),
      player.stream.buffering.listen((v) => mounted ? setState(() => buffering = v) : null),
      player.stream.duration.listen((v) {
        if (!mounted) return;
        setState(() => duration = v);
        if (v > Duration.zero) {
          _loadSkip();
          // An episode saved right at its end would finish at once, so it starts over instead.
          if (!_checkedResume && resume > 0 && resume >= v.inSeconds - 30) player.seek(Duration.zero);
          _checkedResume = true;
        }
      }),
      player.stream.position.listen(_onPosition),
      player.stream.width.listen((w) => (w ?? 0) > 0 && mounted ? setState(() => picture = true) : null),
      player.stream.rate.listen((v) => mounted ? setState(() => speed = v) : null),
      player.stream.tracks.listen((t) {
        debugPrint('KITSU tracks: video=${t.video.length} audio=${t.audio.map((a) => '${a.id}:${a.language}:${a.title}').toList()} sub=${t.subtitle.map((a) => '${a.id}:${a.language}:${a.title}').toList()}');
        if (!mounted) return;
        setState(() {});
        _autoPick();
      }),
      player.stream.completed.listen((done) {
        if (!done || leaving) return;
        final d = duration.inMilliseconds / 1000, p = position.value.inMilliseconds / 1000;
        if (_reallyDone || (_recoveries >= 3 && d > 0 && p >= d - 3)) {
          _finish();
        } else {
          _recover();
        }
      }),
      player.stream.error.listen((e) {
        debugPrint('KITSU player error: $e');
        if (mounted && e.isNotEmpty && !leaving) setState(() => error = 'This video could not be played. Try another mirror.');
      }),
    ]);
  }

  // ---- Opening the stream ----

  Future<void> _start() async {
    final id = attempt;
    try {
      setState(() { status = 'Finding the video'; error = null; opened = false; picture = false; });
      // Details give the episode names, the next episode and the MyAnimeList id for skip times.
      unawaited(ask('anime_details', {'id': animeId}).then((d) => mounted ? setState(() => details = d as Json) : null, onError: (_) {}));
      var input = widget.input ?? magnet ?? downloads.savedMagnet(widget.anime, widget.episode) ?? await savedMirror(widget.anime, widget.episode);
      if (input == null) {
        mirrors = await findReleases(widget.anime, widget.episode);
        if (id != attempt || !mounted) return;
        if (mirrors!.isEmpty) return _fail('No releases found for this episode yet.');
        input = mirrors!.first['magnet'] as String;
      }
      magnet = input;
      setState(() => status = 'Starting the stream');
      final h = await ask('open_stream', {'anime_id': animeId, 'episode': widget.episode, 'input': input}) as Json;
      if (id != attempt || !mounted) {
        unawaited(ask('close_stream', {'stream_id': h['stream_id']}).catchError((_) => null));
        return;
      }
      streamId = h['stream_id'] as String;
      streamUrl = h['url'] as String;
      _recoveries = 0;
      resume = (h['resume_s'] as num).toDouble();
      _pollReady();
      final startAt = resume > 5 ? Duration(milliseconds: (resume * 1000).round()) : null;
      debugPrint('KITSU open ${h['url']} resume=$resume');
      await player.open(Media(h['url'] as String, start: startAt), play: true);
      if (id != attempt || !mounted) return;
      await saveMirror(widget.anime, widget.episode, input);
      await _loadDelays();
      unawaited(_loadPrefs());
      setState(() => opened = true);
      saveTimer?.cancel();
      saveTimer = Timer.periodic(_saveEvery, (_) => playing ? _save() : null);
      unawaited(_loadOutside());
      unawaited(ask('start_watching', {'anime': widget.anime}).catchError((_) {}));
    } catch (e) {
      if (id == attempt && mounted) _fail(friendly(e));
    }
  }

  void _fail(String message) => setState(() { error = message; opened = false; });

  /// While a torrent starts, show how much of the start of the video is ready.
  void _pollReady() {
    readyTimer?.cancel();
    readyTimer = Timer.periodic(const Duration(seconds: 2), (t) async {
      final sid = streamId;
      if (sid == null || !mounted || playing) return t.cancel();
      try {
        final r = await ask('stream_ready', {'stream_id': sid});
        if (mounted) setState(() => ready = (r as num?)?.toDouble());
      } catch (_) {}
    });
  }

  Future<Json> _prefsRaw() async {
    try {
      final raw = await ask('get_setting', {'key': 'player_prefs'}) as String?;
      return raw == null ? {} : (jsonDecode(raw) as Json);
    } catch (_) {
      return {};
    }
  }

  Future<void> _loadPrefs() async {
    final p = await _prefsRaw();
    if (!mounted) return;
    setState(() {
      subSize = const ['small', 'medium', 'large'].contains(p['subSize']) ? p['subSize'] as String : 'medium';
      subStyle = const ['outline', 'box'].contains(p['subStyle']) ? p['subStyle'] as String : 'outline';
      autoNext = p['autoNext'] != false;
    });
  }

  /// Saved in the same `player_prefs` setting the PC app uses, keeping any other keys as they are.
  Future<void> _setPref(String key, String value) async {
    setState(() => key == 'subSize' ? subSize = value : subStyle = value);
    final p = await _prefsRaw();
    p[key] = value;
    await ask('set_setting', {'key': 'player_prefs', 'value': jsonEncode(p)}).catchError((_) => null);
  }

  Future<void> _loadDelays() async {
    final s = int.tryParse(await ask('get_setting', {'key': subDelayKey}) as String? ?? '') ?? 0;
    final a = int.tryParse(await ask('get_setting', {'key': soundDelayKey}) as String? ?? '') ?? 0;
    subDelayMs = s;
    soundDelayMs = a;
    _applyDelays();
  }

  void _applyDelays() {
    final p = player.platform;
    if (p is NativePlayer) {
      p.setProperty('sub-delay', (subDelayMs / 1000).toString());
      p.setProperty('audio-delay', (soundDelayMs / 1000).toString());
    }
  }

  Future<void> _nudge({required bool sound, required int by}) async {
    if (sound) {
      soundDelayMs = (soundDelayMs + by).clamp(-1000, 1000);
      await ask('set_setting', {'key': soundDelayKey, 'value': '$soundDelayMs'});
    } else {
      subDelayMs = (subDelayMs + by).clamp(-60000, 60000);
      await ask('set_setting', {'key': subDelayKey, 'value': '$subDelayMs'});
    }
    _applyDelays();
    if (mounted) setState(() {});
  }

  // ---- Progress, finish, next ----

  void _onPosition(Duration p) {
    // Only steady forward movement counts as watching. A jump from a seek does not.
    final step = (p - position.value).inMilliseconds;
    if (playing && step > 0 && step < 2000) playedMs += step;
    position.value = p;
    // Time moving means a picture is showing, even if the size event was missed.
    if (!picture && p > Duration.zero && mounted) setState(() => picture = true);
    final secs = p.inMilliseconds / 1000;
    if (_reallyDone && secs > 0) _finish();
    String? now;
    for (final k in ['intro', 'outro']) {
      final span = (fileSkip[k] ?? aniSkip[k]) as Map<String, dynamic>?;
      if (span != null && secs >= (span['start'] as num) && secs < (span['end'] as num) - 1) now = k;
    }
    if (skipNow.value != now) skipNow.value = now;
  }

  void _save() {
    final d = duration.inMilliseconds / 1000;
    if (d <= 0 || leaving && finished) return;
    ask('save_progress', {'anime_id': animeId, 'episode': widget.episode, 'position_s': position.value.inMilliseconds / 1000, 'duration_s': d}).catchError((_) {});
  }

  int? get nextEpisode {
    final list = (details?['episode_list'] as List<dynamic>?)?.cast<Json>();
    if (list == null) return null;
    final i = list.indexWhere((e) => e['number'] == widget.episode);
    if (i < 0) return null;
    for (final e in list.skip(i + 1)) {
      if (e['aired'] == true) return e['number'] as int;
    }
    return null;
  }

  int? get previousEpisode {
    final list = (details?['episode_list'] as List<dynamic>?)?.cast<Json>();
    final i = list?.indexWhere((e) => e['number'] == widget.episode) ?? -1;
    return i > 0 ? list![i - 1]['number'] as int : null;
  }

  /// How long this episode really is, from the details. Null when they do not say.
  double? get _expectedSeconds {
    final list = (details?['episode_list'] as List<dynamic>?)?.cast<Json>();
    final minutes = list?.where((e) => e['number'] == widget.episode).firstOrNull?['duration_min'];
    return minutes is num && minutes > 0 ? minutes * 60.0 : null;
  }

  /// True only when the video has really been played to its end. A stream that is still downloading reports a
  /// length that grows as it is read, so "at the end of the reported length" can be true a minute in. The end only
  /// counts when the length is about the episode's real length, and you have actually watched some of it.
  bool get _reallyDone {
    final d = duration.inMilliseconds / 1000, p = position.value.inMilliseconds / 1000;
    final expected = _expectedSeconds;
    final shortest = expected != null ? expected * 0.8 : 600.0;
    return d >= shortest && p >= d - 3 && playedMs >= 10000;
  }

  /// The stream stopped before the real end (a torrent that has not delivered more yet). Open it again where it was.
  int _recoveries = 0;
  Future<void> _recover() async {
    final url = streamUrl;
    if (url == null || _recoveries >= 3 || leaving) return;
    _recoveries++;
    _say('The stream stopped. Reconnecting');
    final at = position.value;
    try {
      await player.open(Media(url, start: at > const Duration(seconds: 2) ? at : null), play: true);
    } catch (_) {}
  }

  /// Runs when the video ends, or a moment before in case the end event never comes.
  Future<void> _finish() async {
    if (finished || leaving) return;
    finished = true;
    _save();
    ask('finish_episode', {'anime_id': animeId, 'episode': widget.episode}).catchError((_) {});
    final next = nextEpisode;
    if (next != null && autoNext && mounted) {
      _say('Next: ${episodeLabel(next, cinema: cinema)}');
      _goTo(next);
    }
  }

  void _goTo(int episode) {
    _save();
    leaving = true;
    Navigator.of(context).pushReplacement(PageRouteBuilder(
      pageBuilder: (_, _, _) => PlayerScreen(anime: widget.anime, episode: episode),
      transitionDuration: Duration.zero,
    ));
  }

  // ---- Skip intro and outro ----

  Future<void> _loadSkip() async {
    final mal = details?['mal_id'] as int?;
    final length = duration.inSeconds;
    if (mal != null && !cinema && length > 0) {
      try {
        aniSkip = (await ask('skip_times', {'mal_id': mal, 'episode': widget.episode, 'length': length.toDouble()})) as Map<String, dynamic>;
      } catch (_) {}
    }
    // Chapters or styled lines inside the file are exact for this video. The scan keeps reading, so ask again.
    skipTimer?.cancel();
    var tries = 0;
    Future<void> look() async {
      final sid = streamId;
      if (sid == null || !mounted) return skipTimer?.cancel();
      try {
        fileSkip = (await ask('file_skip_times', {'stream_id': sid})) as Map<String, dynamic>;
      } catch (_) {}
      if ((fileSkip['intro'] != null && fileSkip['outro'] != null) || ++tries >= 15) skipTimer?.cancel();
    }

    skipTimer = Timer.periodic(const Duration(seconds: 10), (_) => look());
    unawaited(look());
  }

  void _skip() {
    final k = skipNow.value;
    if (k == null) return;
    final span = (fileSkip[k] ?? aniSkip[k]) as Map<String, dynamic>;
    var to = (span['end'] as num).toDouble();
    final total = duration.inMilliseconds / 1000;
    if (k == 'outro' && to >= total - 2) to = total - 1;
    player.seek(Duration(milliseconds: (to * 1000).round()));
    _say(k == 'intro' ? 'Skipped intro' : 'Skipped outro');
  }

  // ---- Subtitles ----

  List<_Sub> get embedded => [
        for (final t in player.state.tracks.subtitle)
          if (t.id != 'auto' && t.id != 'no')
            _Sub(key: 'e:${t.id}', label: _trackName(t.title, t.language, t.id), language: t.language ?? '', track: t),
      ];

  List<_Sub> get allSubs => [...embedded, ...outside];

  String _trackName(String? title, String? language, String id) {
    final t = title?.trim();
    if (t != null && t.isNotEmpty) return t;
    final l = language?.trim();
    if (l != null && l.isNotEmpty) {
      for (final e in _languageNames.entries) {
        if (l.toLowerCase().startsWith(e.key) || e.value.contains(l.toLowerCase())) return _title(e.value.last);
      }
      return l;
    }
    return 'Track $id';
  }

  String _title(String s) => s[0].toUpperCase() + s.substring(1);

  Future<void> _loadOutside() async {
    if (!cinema || streamId == null) {
      if (mounted) setState(() => outsideDone = true);
      return _autoPick();
    }
    try {
      final list = (await ask('subtitle_tracks', {'stream_id': streamId})) as List<dynamic>;
      outside = [
        for (final t in list.cast<Json>())
          if ((t['id'] as int) >= _firstOutsideId)
            _Sub(key: 'o:${t['id']}', label: t['name'] as String, language: t['language'] as String, coreId: t['id'] as int),
      ];
    } catch (e) {
      debugPrint('KITSU outside subtitles failed: $e');
    }
    debugPrint('KITSU outside subtitles: ${outside.length}');
    if (!mounted) return;
    setState(() => outsideDone = true);
    _autoPick();
  }

  /// Picks the subtitle in the viewer's language once the tracks are known.
  Future<void> _autoPick() async {
    if (chose || !outsideDone) return;
    final list = allSubs;
    if (list.isEmpty) return;
    chose = true;
    final wanted = ((await ask('get_setting', {'key': 'subtitle_language'}).catchError((_) => null)) as String?)?.toLowerCase() ?? 'en';
    final names = _languageNames[wanted.length >= 2 ? wanted.substring(0, 2) : wanted] ?? [wanted];
    bool match(_Sub s) {
      final l = s.language.toLowerCase();
      final n = s.label.toLowerCase();
      return l.startsWith(wanted) || names.contains(l) || names.any((x) => n.contains(x));
    }

    final pick = list.where(match).firstOrNull ?? list.first;
    if (mounted) await _chooseSub(pick);
  }

  Future<void> _chooseSub(_Sub? s) async {
    if (s == null) {
      await player.setSubtitleTrack(SubtitleTrack.no());
      if (mounted) setState(() => subKey = 'off');
      return;
    }
    if (s.track != null) {
      await player.setSubtitleTrack(s.track!);
    } else {
      final id = s.coreId!;
      var t = loadedCues[id];
      if (t == null) {
        _say('Loading subtitles');
        final page = (await ask('subtitle_cues', {'stream_id': streamId, 'track': id, 'from': 0})) as Json;
        t = SubtitleTrack.data(_srt((page['cues'] as List<dynamic>).cast<Json>()), title: s.label, language: s.language);
        loadedCues[id] = t;
      }
      await player.setSubtitleTrack(t);
    }
    if (mounted) setState(() => subKey = s.key);
  }

  String _srt(List<Json> cues) {
    String ts(double s) {
      final ms = (s * 1000).round();
      String p(int n, int w) => n.toString().padLeft(w, '0');
      return '${p(ms ~/ 3600000, 2)}:${p(ms ~/ 60000 % 60, 2)}:${p(ms ~/ 1000 % 60, 2)},${p(ms % 1000, 3)}';
    }

    final out = StringBuffer();
    var n = 0;
    for (final c in cues) {
      final start = (c['start'] as num).toDouble();
      var end = (c['end'] as num).toDouble();
      if (end <= start) end = start + 2;
      out.writeln('${++n}\n${ts(start)} --> ${ts(end)}\n${c['text']}\n');
    }
    return out.toString();
  }

  // ---- Controls ----

  void _say(String text, [Duration d = const Duration(seconds: 2)]) {
    if (!mounted) return;
    setState(() => toast = text);
    toastTimer?.cancel();
    toastTimer = Timer(d, () => mounted ? setState(() => toast = null) : null);
  }

  void _armHide() {
    hideTimer?.cancel();
    if (playing) hideTimer = Timer(_hideAfter, () => mounted && !seeking ? setState(() => controls = false) : null);
  }

  void _toggleControls() {
    setState(() => controls = !controls);
    if (controls) _armHide();
  }

  void _jump(int seconds) {
    final to = position.value + Duration(seconds: seconds);
    player.seek(to < Duration.zero ? Duration.zero : (to > duration ? duration : to));
    _say(seconds > 0 ? 'Forward $seconds seconds' : 'Back ${-seconds} seconds', const Duration(milliseconds: 800));
  }

  void _leave() {
    _save();
    Navigator.of(context).maybePop();
  }

  Future<void> _retry() async {
    attempt++;
    await player.stop();
    unawaited(_start());
  }

  Future<void> _useMirror(Json release) async {
    final sid = streamId;
    if (sid != null) unawaited(ask('close_stream', {'stream_id': sid}).catchError((_) => null));
    streamId = null;
    magnet = release['magnet'] as String;
    attempt++;
    outside = [];
    outsideDone = false;
    chose = false;
    loadedCues.clear();
    unawaited(_start());
  }

  // ---- Sheets ----

  void _sheet(String title, Widget Function(BuildContext, void Function(VoidCallback)) body) {
    hideTimer?.cancel();
    showModalBottomSheet<void>(
      context: context,
      backgroundColor: surface,
      constraints: const BoxConstraints(maxWidth: 460),
      isScrollControlled: true,
      shape: const RoundedRectangleBorder(borderRadius: BorderRadius.vertical(top: Radius.circular(16))),
      builder: (_) => StatefulBuilder(
        builder: (context, set) => SafeArea(
          child: ConstrainedBox(
            constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * 0.8),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Padding(padding: const EdgeInsets.fromLTRB(20, 18, 20, 8), child: Text(title, style: sectionStyle)),
                Flexible(child: SingleChildScrollView(child: body(context, set))),
                const SizedBox(height: 12),
              ],
            ),
          ),
        ),
      ),
    ).whenComplete(_armHide);
  }

  Widget _option(String label, bool selected, VoidCallback onTap, {String? note}) => Tappable(
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12),
          child: Row(children: [
            Expanded(child: Text(label, style: TextStyle(fontSize: 16, fontWeight: selected ? FontWeight.w600 : FontWeight.w400, color: selected ? accent : Colors.white))),
            if (note != null) Text(note, style: const TextStyle(color: muted, fontSize: 13)),
            if (selected) const Padding(padding: EdgeInsets.only(left: 8), child: Icon(Icons.check_rounded, size: 20, color: accent)),
          ]),
        ),
      );

  Widget _stepper(String label, String value, VoidCallback less, VoidCallback more) => Padding(
        padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 8),
        child: Row(children: [
          Expanded(child: Text(label, style: const TextStyle(fontSize: 15))),
          Tappable(onTap: less, child: const Padding(padding: EdgeInsets.all(8), child: Icon(Icons.remove_rounded))),
          SizedBox(width: 72, child: Text(value, textAlign: TextAlign.center, style: const TextStyle(fontWeight: FontWeight.w600))),
          Tappable(onTap: more, child: const Padding(padding: EdgeInsets.all(8), child: Icon(Icons.add_rounded))),
        ]),
      );

  /// A row of options, one selected. Used for subtitle size and style.
  Widget _choice(String label, List<(String, String)> options, String selected, void Function(String) onPick) => Padding(
        padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 8),
        child: Row(children: [
          Expanded(child: Text(label, style: const TextStyle(fontSize: 15))),
          for (final (id, name) in options)
            Padding(
              padding: const EdgeInsets.only(left: 8),
              child: Tappable(
                onTap: () => onPick(id),
                child: AnimatedContainer(
                  duration: snap,
                  padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                  decoration: BoxDecoration(color: selected == id ? accent : field, borderRadius: BorderRadius.circular(8)),
                  child: Text(name, style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
                ),
              ),
            ),
        ]),
      );

  String _ms(int v) => v == 0 ? '0 s' : '${v > 0 ? '+' : ''}${(v / 1000).toStringAsFixed(1)} s';

  void _subtitleSheet() => _sheet('Subtitles', (context, set) {
        final list = allSubs;
        return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          _option('Off', subKey == 'off', () async { await _chooseSub(null); set(() {}); }),
          for (final s in list) _option(s.label, subKey == s.key, () async { await _chooseSub(s); set(() {}); }),
          if (list.isEmpty) Padding(padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12), child: Text(outsideDone ? 'This video has no subtitles.' : 'Looking for subtitles', style: const TextStyle(color: muted))),
          const Divider(color: divider, height: 24),
          _choice('Size', const [('small', 'Small'), ('medium', 'Medium'), ('large', 'Large')], subSize, (v) async { await _setPref('subSize', v); set(() {}); }),
          _choice('Style', const [('outline', 'Outline'), ('box', 'Box')], subStyle, (v) async { await _setPref('subStyle', v); set(() {}); }),
          const Divider(color: divider, height: 24),
          _stepper('Subtitle timing', _ms(subDelayMs), () async { await _nudge(sound: false, by: -250); set(() {}); }, () async { await _nudge(sound: false, by: 250); set(() {}); }),
          const Padding(padding: EdgeInsets.symmetric(horizontal: 20), child: Text('Plus shows lines later, minus earlier.', style: TextStyle(color: muted, fontSize: 13))),
        ]);
      });

  void _audioSheet() => _sheet('Sound', (context, set) {
        final tracks = player.state.tracks.audio.where((t) => t.id != 'auto' && t.id != 'no').toList();
        final current = player.state.track.audio.id;
        return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          for (final t in tracks) _option(_trackName(t.title, t.language, t.id), t.id == current, () async { await player.setAudioTrack(t); set(() {}); }),
          if (tracks.isEmpty) const Padding(padding: EdgeInsets.symmetric(horizontal: 20, vertical: 12), child: Text('One sound track.', style: TextStyle(color: muted))),
          const Divider(color: divider, height: 24),
          _stepper('Sound timing', _ms(soundDelayMs), () async { await _nudge(sound: true, by: -100); set(() {}); }, () async { await _nudge(sound: true, by: 100); set(() {}); }),
          const Padding(padding: EdgeInsets.symmetric(horizontal: 20), child: Text('Plus plays the sound later, minus earlier. Kept for this title.', style: TextStyle(color: muted, fontSize: 13))),
        ]);
      });

  void _speedSheet() => _sheet('Speed', (context, set) => Column(children: [
        for (final s in _speeds) _option(s == 1 ? 'Normal' : '${s}x', speed == s, () async { await player.setRate(s); set(() {}); }),
      ]));

  Future<void> _mirrorSheet() async {
    mirrors ??= await findReleases(widget.anime, widget.episode).catchError((_) => <Json>[]);
    if (!mounted) return;
    _sheet('Mirror', (context, set) => Column(children: [
          if (mirrors!.isEmpty) const Padding(padding: EdgeInsets.all(20), child: Text('No other releases found.', style: TextStyle(color: muted))),
          for (final (i, r) in mirrors!.indexed)
            _option(
              '${r['quality']}  ·  Mirror ${mirrors!.take(i + 1).where((m) => m['quality'] == r['quality']).length}${mirrorTags(r)}',
              r['magnet'] == magnet,
              () { Navigator.pop(context); _useMirror(r); },
              note: sizeLabel(r['size_bytes'] as num),
            ),
        ]));
  }

  void _episodesSheet() {
    final list = (details?['episode_list'] as List<dynamic>?)?.cast<Json>() ?? const <Json>[];
    _sheet('Episodes', (context, set) => Column(children: [
          for (final e in list)
            _option(
              [episodeLabel(e['number'] as int, cinema: cinema), if (e['title'] != null) e['title']].join('  ·  '),
              e['number'] == widget.episode,
              e['aired'] == true ? () { Navigator.pop(context); if (e['number'] != widget.episode) _goTo(e['number'] as int); } : () {},
              note: e['aired'] == true ? null : 'Not aired',
            ),
        ]));
  }

  // ---- Lifecycle ----

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.paused) {
      _save();
      player.pause();
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _save();
    for (final t in [hideTimer, toastTimer, saveTimer, readyTimer, skipTimer]) { t?.cancel(); }
    for (final s in subs) { s.cancel(); }
    final sid = streamId;
    if (sid != null) ask('close_stream', {'stream_id': sid}).catchError((_) => null);
    player.dispose();
    WakelockPlus.disable();
    hudTimer?.cancel();
    VolumeController.instance.showSystemUI = true;
    ScreenBrightness.instance.resetApplicationScreenBrightness();
    SystemChrome.setPreferredOrientations([]);
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
    position.dispose();
    skipNow.dispose();
    // The save above is sent first; refresh lists shortly after it lands.
    Future.delayed(const Duration(milliseconds: 700), () => watchedChanged.value++);
    super.dispose();
  }

  // ---- Build ----

  String _clock(Duration d) {
    final s = d.inSeconds;
    String p(int n) => n.toString().padLeft(2, '0');
    return s >= 3600 ? '${s ~/ 3600}:${p(s ~/ 60 % 60)}:${p(s % 60)}' : '${s ~/ 60}:${p(s % 60)}';
  }

  String get heading {
    final title = widget.anime['title'] as String;
    if (isMovie(widget.anime)) return title;
    final name = (details?['episode_list'] as List<dynamic>?)?.cast<Json>().where((e) => e['number'] == widget.episode).firstOrNull?['title'] as String?;
    final label = episodeLabel(widget.episode, cinema: cinema);
    return name == null ? '$title  ·  $label' : '$title  ·  $label  ·  $name';
  }

  @override
  Widget build(BuildContext context) {
    // Like PC: the loader stays until the video is open and its length is known.
    final loading = (!opened || duration == Duration.zero || !picture) && error == null;
    return Scaffold(
      backgroundColor: Colors.black,
      body: Stack(
        fit: StackFit.expand,
        children: [
          if (opened)
            Video(
              controller: video,
              controls: NoVideoControls,
              fit: BoxFit.contain,
              subtitleViewConfiguration: _subtitleLook(),
            ),
          if (opened) _gestures(),
          // With the controls hidden, a stall shows a spinner. With them shown, the spinner takes the play button's place.
          if (opened && buffering && playing && !controls && error == null) const IgnorePointer(child: Center(child: SizedBox(width: 36, height: 36, child: CircularProgressIndicator(strokeWidth: 3, color: accent)))),
          if (opened) _controls(),
          if (opened) _skipButton(),
          if (hud != null && level != null) _hud(),
          if (toast != null) Positioned(left: 0, right: 0, bottom: 96, child: Center(child: _toast(toast!))),
          if (loading) _loading(),
          if (error != null) _errorView(),
        ],
      ),
    );
  }

  /// Subtitle text as the viewer chose: three sizes, and an outline or a dark box.
  SubtitleViewConfiguration _subtitleLook() {
    final size = switch (subSize) { 'small' => 19.0, 'large' => 31.0, _ => 25.0 };
    const black = Color(0xFF000000);
    final box = subStyle == 'box';
    return SubtitleViewConfiguration(
      style: TextStyle(
        fontSize: size,
        height: 1.3,
        fontWeight: FontWeight.w600,
        color: Colors.white,
        backgroundColor: box ? const Color(0xBF000000) : null,
        shadows: box
            ? null
            : const [
                Shadow(offset: Offset(1.5, 0), color: black), Shadow(offset: Offset(-1.5, 0), color: black),
                Shadow(offset: Offset(0, 1.5), color: black), Shadow(offset: Offset(0, -1.5), color: black),
                Shadow(offset: Offset(1.2, 1.2), color: black), Shadow(offset: Offset(-1.2, -1.2), color: black),
                Shadow(blurRadius: 4, color: black),
              ],
      ),
      padding: const EdgeInsets.fromLTRB(48, 0, 48, 36),
    );
  }

  Widget _toast(String text) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
        decoration: BoxDecoration(color: const Color(0xCC000000), borderRadius: BorderRadius.circular(8)),
        child: Text(text, style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w500)),
      );

  Widget _loading() => Stack(fit: StackFit.expand, children: [
        const ColoredBox(color: bg),
        Center(
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            const SizedBox(width: 32, height: 32, child: CircularProgressIndicator(strokeWidth: 3, color: accent)),
            const SizedBox(height: 16),
            Text(status, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600)),
            const SizedBox(height: 4),
            Text(ready != null ? '${(ready! * 100).round()}% of the start is ready' : heading, style: const TextStyle(color: muted)),
          ]),
        ),
        Positioned(top: 12, left: 12, child: SafeArea(child: _iconButton(Icons.arrow_back_rounded, _leave))),
      ]);

  Widget _errorView() => Stack(fit: StackFit.expand, children: [
        const ColoredBox(color: bg),
        Center(
          child: Padding(
            padding: const EdgeInsets.all(32),
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              Text(error!, textAlign: TextAlign.center, style: const TextStyle(fontSize: 16)),
              const SizedBox(height: 20),
              Row(mainAxisSize: MainAxisSize.min, children: [
                PrimaryButton(label: 'Try again', icon: Icons.refresh_rounded, onTap: _retry),
                if (cinema || !isMovie(widget.anime)) ...[
                  const SizedBox(width: 12),
                  Tappable(
                    onTap: _mirrorSheet,
                    child: Container(
                      height: 48,
                      padding: const EdgeInsets.symmetric(horizontal: 20),
                      alignment: Alignment.center,
                      decoration: BoxDecoration(color: field, borderRadius: BorderRadius.circular(12)),
                      child: const Text('Other mirror', style: TextStyle(fontSize: 16, fontWeight: FontWeight.w600)),
                    ),
                  ),
                ],
              ]),
            ]),
          ),
        ),
        Positioned(top: 12, left: 12, child: SafeArea(child: _iconButton(Icons.arrow_back_rounded, _leave))),
      ]);

  Widget _iconButton(IconData icon, VoidCallback? onTap, {double size = 26}) => Tappable(
        onTap: onTap,
        child: Opacity(opacity: onTap == null ? 0.4 : 1, child: Padding(padding: const EdgeInsets.all(10), child: Icon(icon, size: size, color: Colors.white))),
      );

  // Slide gestures: the left half changes brightness, the right half changes volume.
  double _doubleAt = 0;
  String? hud; // 'brightness' or 'volume' while it is being changed
  double? level; // 0 to 1
  Timer? hudTimer;

  Future<void> _dragStart(bool left) async {
    hudTimer?.cancel();
    level = null;
    final kind = left ? 'brightness' : 'volume';
    try {
      final now = left ? await ScreenBrightness.instance.application : await VolumeController.instance.getVolume();
      if (mounted) setState(() { hud = kind; level = now.clamp(0.0, 1.0); });
    } catch (_) {}
  }

  void _dragUpdate(double dy, double height) {
    if (level == null || hud == null) return;
    final next = (level! - dy / (height * 0.7)).clamp(0.0, 1.0);
    setState(() => level = next);
    if (hud == 'brightness') {
      ScreenBrightness.instance.setApplicationScreenBrightness(next);
    } else {
      VolumeController.instance.setVolume(next);
    }
  }

  void _dragEnd() {
    hudTimer?.cancel();
    hudTimer = Timer(const Duration(milliseconds: 900), () => mounted ? setState(() { hud = null; level = null; }) : null);
  }

  /// Tap shows or hides the controls. Double tap on the left or right side jumps 10 seconds.
  /// A slide up or down on the left changes brightness, on the right changes volume.
  Widget _gestures() => LayoutBuilder(
        builder: (context, box) => GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: _toggleControls,
          // The first tap of a double tap only notes where it landed. Seeking waits for the second tap.
          onDoubleTapDown: (d) => _doubleAt = d.localPosition.dx,
          onDoubleTap: () => _jump(_doubleAt < box.maxWidth / 2 ? -10 : 10),
          onVerticalDragStart: (d) => _dragStart(d.localPosition.dx < box.maxWidth / 2),
          onVerticalDragUpdate: (d) => _dragUpdate(d.delta.dy, box.maxHeight),
          onVerticalDragEnd: (_) => _dragEnd(),
          onVerticalDragCancel: _dragEnd,
        ),
      );

  Widget _hud() {
    final l = level ?? 0;
    final brightness = hud == 'brightness';
    final icon = brightness ? Icons.brightness_6_rounded : (l == 0 ? Icons.volume_off_rounded : l < 0.5 ? Icons.volume_down_rounded : Icons.volume_up_rounded);
    return Positioned(
      top: 0,
      bottom: 0,
      left: brightness ? 48 : null,
      right: brightness ? null : 48,
      child: IgnorePointer(
        child: Center(
          child: Container(
            width: 56,
            padding: const EdgeInsets.symmetric(vertical: 14),
            decoration: BoxDecoration(color: const Color(0xCC000000), borderRadius: BorderRadius.circular(14)),
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              Icon(icon, size: 24),
              const SizedBox(height: 10),
              SizedBox(
                width: 4,
                height: 110,
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(2),
                  child: Stack(alignment: Alignment.bottomCenter, children: [
                    const ColoredBox(color: Color(0x33FFFFFF), child: SizedBox.expand()),
                    FractionallySizedBox(heightFactor: l, child: const ColoredBox(color: accent, child: SizedBox.expand())),
                  ]),
                ),
              ),
              const SizedBox(height: 8),
              Text('${(l * 100).round()}', style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)),
            ]),
          ),
        ),
      ),
    );
  }

  Widget _controls() => IgnorePointer(
        ignoring: !controls,
        child: AnimatedOpacity(
          opacity: controls ? 1 : 0,
          duration: snap,
          curve: Curves.easeOut,
          child: Stack(fit: StackFit.expand, children: [
            const DecoratedBox(decoration: BoxDecoration(gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, stops: [0, 0.3, 0.65, 1], colors: [Color(0xCC000000), Color(0x00000000), Color(0x00000000), Color(0xCC000000)]))),
            SafeArea(
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
                child: Column(children: [
                  Row(children: [
                    _iconButton(Icons.arrow_back_rounded, _leave),
                    const SizedBox(width: 4),
                    Expanded(child: Text(heading, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600))),
                  ]),
                  const Spacer(),
                  Row(mainAxisAlignment: MainAxisAlignment.center, children: [
                    _iconButton(Icons.skip_previous_rounded, previousEpisode == null ? null : () => _goTo(previousEpisode!), size: 34),
                    const SizedBox(width: 20),
                    _iconButton(Icons.replay_10_rounded, () => _jump(-10), size: 36),
                    const SizedBox(width: 20),
                    Tappable(
                      onTap: player.playOrPause,
                      child: Container(
                        width: 64,
                        height: 64,
                        decoration: BoxDecoration(color: accent, borderRadius: BorderRadius.circular(16)),
                        child: buffering && playing
                            ? const Center(child: SizedBox(width: 30, height: 30, child: CircularProgressIndicator(strokeWidth: 3, color: Colors.white)))
                            : Icon(playing ? Icons.pause_rounded : Icons.play_arrow_rounded, size: 40, color: Colors.white),
                      ),
                    ),
                    const SizedBox(width: 20),
                    _iconButton(Icons.forward_10_rounded, () => _jump(10), size: 36),
                    const SizedBox(width: 20),
                    _iconButton(Icons.skip_next_rounded, nextEpisode == null ? null : () => _goTo(nextEpisode!), size: 34),
                  ]),
                  const Spacer(),
                  _seekBar(),
                  Row(children: [
                    _iconButton(Icons.subtitles_outlined, _subtitleSheet, size: 24),
                    _iconButton(Icons.graphic_eq_rounded, _audioSheet, size: 24),
                    _iconButton(Icons.speed_rounded, _speedSheet, size: 24),
                    _iconButton(Icons.swap_horiz_rounded, _mirrorSheet, size: 24),
                    if (!isMovie(widget.anime)) _iconButton(Icons.format_list_bulleted_rounded, _episodesSheet, size: 24),
                    const Spacer(),
                    if (speed != 1) Text('${speed}x', style: const TextStyle(fontWeight: FontWeight.w600)),
                  ]),
                ]),
              ),
            ),
          ]),
        ),
      );

  Widget _seekBar() => ValueListenableBuilder<Duration>(
        valueListenable: position,
        builder: (context, pos, _) {
          final total = duration.inMilliseconds.toDouble();
          final value = total <= 0 ? 0.0 : pos.inMilliseconds.clamp(0, total.toInt()).toDouble();
          return Row(children: [
            SizedBox(width: 52, child: Text(_clock(pos), style: const TextStyle(fontSize: 13, color: muted))),
            Expanded(
              child: SliderTheme(
                data: SliderTheme.of(context).copyWith(
                  trackHeight: 4,
                  activeTrackColor: accent,
                  inactiveTrackColor: const Color(0x44FFFFFF),
                  thumbColor: accent,
                  overlayShape: SliderComponentShape.noOverlay,
                  thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 7),
                ),
                child: Slider(
                  min: 0,
                  max: total <= 0 ? 1 : total,
                  value: value,
                  onChangeStart: (_) { seeking = true; hideTimer?.cancel(); },
                  onChanged: (v) => position.value = Duration(milliseconds: v.round()),
                  onChangeEnd: (v) { seeking = false; player.seek(Duration(milliseconds: v.round())); _armHide(); },
                ),
              ),
            ),
            SizedBox(width: 52, child: Text(_clock(duration), textAlign: TextAlign.right, style: const TextStyle(fontSize: 13, color: muted))),
          ]);
        },
      );

  Widget _skipButton() => ValueListenableBuilder<String?>(
        valueListenable: skipNow,
        builder: (context, k, _) => Positioned(
          right: 24,
          bottom: controls ? 110 : 40,
          child: SafeArea(
            child: AnimatedSwitcher(
              duration: snap,
              child: k == null
                  ? const SizedBox.shrink()
                  : Tappable(
                      key: ValueKey(k),
                      onTap: _skip,
                      child: Container(
                        height: 44,
                        padding: const EdgeInsets.symmetric(horizontal: 18),
                        decoration: BoxDecoration(color: const Color(0xCC000000), borderRadius: BorderRadius.circular(10), border: Border.all(color: Colors.white70)),
                        child: Row(mainAxisSize: MainAxisSize.min, children: [
                          Text(k == 'intro' ? 'Skip intro' : 'Skip outro', style: const TextStyle(fontWeight: FontWeight.w600)),
                          const SizedBox(width: 6),
                          const Icon(Icons.skip_next_rounded, size: 20),
                        ]),
                      ),
                    ),
            ),
          ),
        ),
      );
}
