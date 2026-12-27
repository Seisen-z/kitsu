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
import '../tv.dart';
import '../widgets/ui.dart';

const _saveEvery = Duration(seconds: 5);
// A remote is slower than a finger: finding the right button takes a few presses.
Duration get _hideAfter => Duration(seconds: isTv ? 5 : 3);
const _speeds = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

const _languageNames = {
  'en': ['eng', 'english'], 'ja': ['jpn', 'japanese'], 'es': ['spa', 'spanish'], 'pt': ['por', 'portuguese'],
  'fr': ['fre', 'fra', 'french'], 'de': ['ger', 'deu', 'german'], 'it': ['ita', 'italian'], 'ar': ['ara', 'arabic'],
  'ru': ['rus', 'russian'], 'ko': ['kor', 'korean'], 'zh': ['chi', 'zho', 'zht', 'zhe', 'zhc', 'chinese'],
  'hi': ['hin', 'hindi'], 'tr': ['tur', 'turkish'], 'th': ['tha', 'thai'], 'vi': ['vie', 'vietnamese'],
  'id': ['ind', 'indonesian'], 'ta': ['tam', 'tamil'], 'te': ['tel', 'telugu'], 'pl': ['pol', 'polish'],
  'nl': ['dut', 'nld', 'dutch'], 'ms': ['may', 'msa', 'malay'], 'fil': ['tl', 'tgl', 'filipino'],
};

/// One short code for a language, however the video writes it: "jpn", "ja-JP" and "Japanese" are all "ja".
String langCode(String? raw) {
  final l = (raw ?? '').trim().toLowerCase().split(RegExp(r'[-_\s]')).first;
  if (l == 'pob') return 'pt';
  if (l == 'spl') return 'es';
  for (final e in _languageNames.entries) {
    if (e.key == l || e.value.contains(l)) return e.key;
  }
  return l == 'und' ? '' : l;
}

/// The languages to play a title's sound in, best first. Japanese and Korean titles keep their own sound (with
/// English subtitles), and so does all anime. Everything else plays in English when it can.
List<String> soundOrder(String? country, {required bool anime}) {
  if (anime) return const ['ja', 'ko', 'zh', 'en'];
  final origin = languageOfCountry(country);
  return origin == 'ja' || origin == 'ko' ? [origin!, 'en'] : ['en', ?origin];
}

/// True when a Japanese or Korean title came with dubbed sound only. Tracks that do not say their language may be
/// the original, so they count as it.
bool dubbedOnly<T>(Iterable<T> sounds, String? country, String? Function(T) languageOf, String? Function(T) titleOf) {
  final origin = languageOfCountry(country);
  if (origin != 'ja' && origin != 'ko' || sounds.isEmpty) return false;
  return sounds.every((t) => langCode(languageOf(t)).isNotEmpty) && bestInLanguage(sounds, origin!, languageOf, titleOf) == null;
}

/// Whether a release may have sound in [language], going by what its label says.
bool mayHaveSound(Json release, String language) {
  final label = (release['label'] as String? ?? '').toLowerCase();
  // KissKH sometimes lists a different show under the same name, so it never counts as the better source.
  if (label.contains('kisskh')) return false;
  final sound = RegExp(r'audio:([^·]+)').firstMatch(label)?.group(1);
  if (sound == null || RegExp('multi|dual|original').hasMatch(sound)) return true;
  return (_languageNames[language] ?? const []).any((n) => n.length > 3 && sound.contains(n));
}

/// Releases that may have sound in [language] first, KissKH last.
List<Json> soundFirst(List<Json> list, String language) {
  bool kiss(Json r) => (r['label'] as String? ?? '').toLowerCase().contains('kisskh');
  return [
    ...list.where((r) => mayHaveSound(r, language)),
    ...list.where((r) => !mayHaveSound(r, language) && !kiss(r)),
    ...list.where(kiss),
  ];
}

/// Only the tracks in [languages]. When there are none, the ones that do not say their language, which may well be it.
List<T> onlyIn<T>(Iterable<T> list, Set<String> languages, String? Function(T) languageOf, String? Function(T) titleOf) {
  final known = [for (final t in list) if (languages.any((l) => bestInLanguage([t], l, languageOf, titleOf) != null)) t];
  if (known.isNotEmpty) return known;
  bool names(T t) => _languageNames.keys.any((l) => bestInLanguage([t], l, languageOf, titleOf) != null);
  return [for (final t in list) if (langCode(languageOf(t)).isEmpty && !names(t)) t];
}

/// A track's name, or nothing when it is only the web address of whoever made the file.
String trackTitle(String? title) {
  final t = (title ?? '').trim();
  return RegExp(r'^\S+\.(tv|com|net|org|to|me|cc|in|co|xyz|info|lol|ws)$', caseSensitive: false).hasMatch(t) ? '' : t;
}

/// The language a title was most likely made in. Of several countries the first one is the main one.
String? languageOfCountry(String? country) {
  final c = (country ?? '').split(',').first.trim().toLowerCase();
  const spoken = {
    'korea': 'ko', 'japan': 'ja', 'china': 'zh', 'taiwan': 'zh', 'hong kong': 'zh', 'india': 'hi', 'spain': 'es', 'mexico': 'es',
    'argentina': 'es', 'france': 'fr', 'germany': 'de', 'italy': 'it', 'thailand': 'th', 'turkey': 'tr', 'russia': 'ru',
    'brazil': 'pt', 'portugal': 'pt', 'united states': 'en', 'usa': 'en', 'united kingdom': 'en', 'canada': 'en', 'australia': 'en',
  };
  if (c.isEmpty) return null;
  return spoken.entries.where((e) => c.contains(e.key)).firstOrNull?.value;
}

/// How far a track is from the plain one: full subtitles first, then those for the hard of hearing, and the ones
/// that only translate signs or songs last. The same goes for sound with commentary.
int trackRank(String? title) {
  final t = (title ?? '').toLowerCase();
  if (RegExp(r'forced|\bsigns?\b|\bsongs?\b|comment|descri').hasMatch(t)) return 2;
  return RegExp(r'\bsdh\b|\bcc\b|hearing').hasMatch(t) ? 1 : 0;
}

/// The best of [list] that is in [language], or null. Earlier ones win when they are equally good.
T? bestInLanguage<T>(Iterable<T> list, String language, String? Function(T) languageOf, String? Function(T) titleOf) {
  T? best;
  for (final t in list) {
    final own = langCode(languageOf(t));
    // Some tracks only say their language in their name.
    final same = own.isNotEmpty ? own == language : (_languageNames[language]?.any((n) => n.length > 3 && (titleOf(t) ?? '').toLowerCase().contains(n)) ?? false);
    if (same && (best == null || trackRank(titleOf(t)) < trackRank(titleOf(best)))) best = t;
  }
  return best;
}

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
  late final Player player = Player(configuration: PlayerConfiguration(title: 'Kitsu', bufferSize: isTv ? 32 * 1024 * 1024 : 256 * 1024 * 1024));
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

  // Auto on movies and TV: a release that fails, or is the wrong video, hands over to the next one.
  bool autoMode = true;
  String? _wantQuality; // the movie quality picked by hand, so another release of it can step in

  /// Sources that did not open or never started playing. Auto does not pick them again.
  final _failed = <String>{};
  int _handovers = 0;

  // Looking for a source with the original sound of a Japanese or Korean title.
  int _soundTries = 0;
  String? _dubbed; // the first source that at least has English, for when none has the original
  bool _soundSettled = false;
  bool _lengthChecked = false;

  // Playback state.
  bool playing = false;
  bool buffering = true;
  Duration duration = Duration.zero;
  final position = ValueNotifier(Duration.zero);
  final buffered = ValueNotifier(Duration.zero);
  double speed = 1;
  bool _controlsOn = true;
  bool get controls => _controlsOn;
  set controls(bool on) {
    _controlsOn = on;
    _videoKey.currentState?.setSubtitleViewPadding(_subtitlePadding);
  }
  final _videoKey = GlobalKey<VideoState>();
  bool locked = false; // controls and gestures are off until the lock is tapped
  bool lockShown = false;
  Timer? lockTimer;
  bool seeking = false;
  String? toast;
  Timer? hideTimer, toastTimer, saveTimer, readyTimer, skipTimer;
  bool finished = false;
  bool _checkedResume = false;
  bool _moved = false; // the viewer chose a place in the video
  int playedMs = 0; // time spent actually playing in this session
  bool leaving = false;
  int attempt = 0;

  // Subtitles and sound.
  List<_Sub> outside = [];
  bool outsideDone = false;
  bool _audioChose = false;
  bool chose = false;
  String subKey = 'off';
  final loadedCues = <int, SubtitleTrack>{};
  int subDelayMs = 0;
  // Same names and defaults as the PC app's player settings.
  String subSize = 'medium'; // small, medium, large
  bool autoSkipIntro = false, autoSkipOutro = false;
  final _autoSkipped = <String>{};
  String fitMode = 'contain'; // contain, cover, fill
  String subStyle = 'outline'; // outline, box
  bool autoNext = true;
  int soundDelayMs = 0;

  // Skip.
  Map<String, dynamic> aniSkip = {};
  Map<String, dynamic> fileSkip = {};
  final skipNow = ValueNotifier<String?>(null);
  bool _skipLoaded = false;
  bool _aniSkipLoaded = false;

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
    // Read once up front so a slide starts at once, from the real level, instead of waiting on the phone.
    VolumeController.instance.getVolume().then((v) => _volume = v, onError: (_) {});
    if (!isTv) ScreenBrightness.instance.application.then((v) => _brightness = v, onError: (_) {});
    _listen();
    _start();
  }

  void _listen() {
    subs.addAll([
      player.stream.playing.listen((v) {
        if (!mounted) return;
        setState(() { playing = v; if (v && error != null && opened) error = null; });
        v ? _armHide() : hideTimer?.cancel();
      }),
      player.stream.buffering.listen((v) => mounted ? setState(() => buffering = v) : null),
      player.stream.duration.listen((v) {
        if (!mounted) return;
        setState(() => duration = v);
        _verifyLength(v);
        if (v > Duration.zero) {
          if (!_skipLoaded) {
            _skipLoaded = true;
            _loadSkip();
          }
          // An episode saved right at its end would finish at once, so it starts over instead.
          // Wait until reported duration is plausible so growing torrent durations don't wipe resume.
          final expected = _expectedSeconds;
          final minValid = expected != null ? expected * 0.8 : 600.0;
          if (!_checkedResume && v.inSeconds >= minValid) {
            _checkedResume = true;
            if (resume > 0 && resume >= v.inSeconds - 30) {
              _startAt = null;
              player.seek(Duration.zero);
            }
          }
          // The video is loaded now. Its own tracks are listed at about the same moment, so give them a chance first.
          Future.delayed(const Duration(milliseconds: 400), _autoPick);
        }
      }),
      player.stream.position.listen(_onPosition),
      player.stream.buffer.listen((b) => buffered.value = b),
      player.stream.width.listen((w) => (w ?? 0) > 0 && mounted ? setState(() => picture = true) : null),
      player.stream.rate.listen((v) => mounted ? setState(() => speed = v) : null),
      player.stream.tracks.listen((t) {
        debugPrint('KITSU tracks: video=${t.video.length} audio=${t.audio.map((a) => '${a.id}:${a.language}:${a.title}').toList()} sub=${t.subtitle.map((a) => '${a.id}:${a.language}:${a.title}').toList()} codecs=${[...t.video, ...t.audio].map((a) => a is VideoTrack ? a.codec : (a as AudioTrack).codec).nonNulls.toList()}');
        if (!mounted) return;
        setState(() {});
        _autoPick();
        _autoAudio();
        _autoQuality();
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
        if (!mounted || e.isEmpty || leaving) return;
        // The player also reports small problems while the video plays fine (a stray track, a subtitle it cannot read).
        // Only a video that never started is a failure, so wait a moment and check that it really is not playing.
        final id = attempt;
        Future.delayed(const Duration(seconds: 4), () {
          if (!mounted || leaving || id != attempt || picture) return;
          if (!playing) return _sourceFailed();
          // It says it is playing but shows nothing. A torrent may just be slow. Anything else gets a little longer.
          if (magnet?.startsWith('magnet:') ?? false) return;
          Future.delayed(const Duration(seconds: 25), () {
            if (mounted && !leaving && id == attempt && !picture) _sourceFailed();
          });
        });
      }),
    ]);
  }

  // ---- Opening the stream ----

  Future<void> _start() async {
    final id = attempt;
    try {
      setState(() { status = 'Finding the video'; error = null; opened = false; picture = false; _audioChose = false; });
      // Details give the episode names, the next episode and the MyAnimeList id for skip times.
      unawaited(ask('anime_details', {'id': animeId}).then((d) {
        if (!mounted) return;
        setState(() => details = d as Json);
        _verifyLength(duration);
        if (duration > Duration.zero && !_aniSkipLoaded) unawaited(_loadAniSkip());
      }, onError: (_) {}));
      // Movies and TV never reuse a remembered release: Auto picks again, so a bad one is not stuck.
      String? usable(String? m) => m == null || _failed.contains(m) ? null : m;
      var input = usable(widget.input) ?? usable(magnet) ?? usable(downloads.savedMagnet(widget.anime, widget.episode)) ?? (cinema ? null : usable(await savedMirror(widget.anime, widget.episode)));
      if (id != attempt || !mounted) return;
      Json? h;
      Object? firstError;
      if (input != null) {
        try {
          h = await _open(input, id);
        } catch (e) {
          // A source the viewer picked by hand is not swapped for another one behind their back.
          if (!autoMode && _wantQuality == null) rethrow;
          firstError = e;
          _failed.add(input);
        }
        if (id != attempt || !mounted) return;
      }
      if (h == null) {
        setState(() => status = 'Finding the video');
        try {
          mirrors = await findReleases(widget.anime, widget.episode);
        } catch (e) {
          throw firstError ?? e;
        }
        if (id != attempt || !mounted) return;
        // The country says which sound to look for. It comes with the details, so give those a moment.
        for (var i = 0; cinema && details == null && i < 15 && mounted; i++) {
          await Future<void>.delayed(const Duration(milliseconds: 200));
        }
        if (id != attempt || !mounted) return;
        final left = (cinema ? soundFirst(mirrors!, soundOrder(details?['country'] as String?, anime: false).first) : mirrors!).where((m) => autoMode || _wantQuality == null || m['quality'] == _wantQuality).map((m) => m['magnet'] as String).where((m) => !_failed.contains(m)).take(6);
        for (final m in left.toList()) {
          try {
            h = await _open(m, id);
            input = m;
          } catch (e) {
            firstError ??= e;
            _failed.add(m);
          }
          if (id != attempt || !mounted) return;
          if (h != null) break;
        }
        if (h == null && _dubbed != null) {
          input = _dubbed;
          _dubbed = null;
          _soundSettled = true;
          h = await _open(input!, id);
          if (id != attempt || !mounted) return;
        }
        if (h == null) {
          if (firstError != null) throw firstError;
          return _fail(mirrors!.isEmpty ? 'No releases found for this episode yet.' : "This video isn't available right now. Try again.");
        }
      }
      magnet = input;
      streamId = h['stream_id'] as String;
      streamUrl = h['url'] as String;
      _recoveries = 0;
      resume = (h['resume_s'] as num).toDouble();
      // Nothing has played yet, so the place shown (and saved) is the one being resumed.
      if (resume > 5) position.value = Duration(milliseconds: (resume * 1000).round());
      _pollReady();
      _startFrom(resume > 5 ? Duration(milliseconds: (resume * 1000).round()) : null);
      final startAt = resume > 5 ? Duration(milliseconds: (resume * 1000).round()) : null;
      debugPrint('KITSU open ${h['url']} resume=$resume');
      try {
        final native = player.platform as NativePlayer;
        await native.setProperty('demuxer-readahead-secs', isTv ? '300' : '1800');
        // The library gives up after 5 seconds without data. A torrent piece or a slow server often takes longer.
        await native.setProperty('network-timeout', '60');
        // What was already watched needs far less room than what comes next.
        await native.setProperty('demuxer-max-back-bytes', '${(isTv ? 8 : 48) * 1024 * 1024}');
      } catch (_) {}
      await player.open(Media(h['url'] as String, start: startAt), play: true);
      if (id != attempt || !mounted) return;
      if (!cinema) await saveMirror(widget.anime, widget.episode, input!);
      if (id != attempt || !mounted) return;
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

  void _fail(String message) {
    setState(() { error = message; opened = false; });
    _focusError();
  }

  /// The remote goes to the Try again button. The player itself holds it until then.
  void _focusError() {
    if (!isTv) return;
    WidgetsBinding.instance.addPostFrameCallback((_) { if (mounted && error != null) _errorNode.requestFocus(); });
  }

  /// Opens one source. Throws when it does not work. Closes it again when the viewer has moved on meanwhile.
  Future<Json?> _open(String input, int id) async {
    if (mounted) setState(() => status = 'Starting the stream');
    final h = await ask('open_stream', {'anime_id': animeId, 'episode': widget.episode, 'input': input}) as Json;
    if (id == attempt && mounted) return h;
    unawaited(ask('close_stream', {'stream_id': h['stream_id']}).catchError((_) => null));
    return null;
  }

  /// The source opened but never played. On Auto the next one gets its turn, otherwise the viewer is told.
  void _sourceFailed([String why = 'That source did not play. Trying another']) {
    final m = magnet;
    final another = autoMode || (_wantQuality != null && (mirrors?.any((r) => r['quality'] == _wantQuality && r['magnet'] != m && !_failed.contains(r['magnet'])) ?? false));
    if (another && m != null && _handovers < 5) {
      _handovers++;
      _failed.add(m);
      _say(why);
      unawaited(_retry());
      return;
    }
    if (_dubbed != null) return _playDubbed();
    setState(() => error = "This video isn't available right now. Try again.");
    _focusError();
  }

  /// No source has the original sound: back to the first one that has English.
  void _playDubbed() {
    magnet = _dubbed;
    _failed.remove(_dubbed);
    _dubbed = null;
    _soundSettled = true;
    _say('The original sound is not available. Playing in English');
    unawaited(_retry());
  }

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
      autoSkipIntro = p['autoSkipIntro'] == true;
      autoSkipOutro = p['autoSkipOutro'] == true;
      fitMode = const ['contain', 'cover', 'fill'].contains(p['fit']) ? p['fit'] as String : 'contain';
    });
  }

  /// Saved in the same `player_prefs` setting the PC app uses, keeping any other keys as they are.
  Future<void> _setPref(String key, String value) async {
    setState(() => key == 'subSize' ? subSize = value : subStyle = value);
    final p = await _prefsRaw();
    p[key] = value;
    await ask('set_setting', {'key': 'player_prefs', 'value': jsonEncode(p)}).catchError((_) => null);
  }

  // ---- Progress, finish, next ----

  /// Where the video should start. Some files ignore the place given when they are opened and start at the beginning.
  Duration? _startAt;

  int _startTries = 0, _startSteady = 0;
  DateTime? _startTriedAt;

  void _startFrom(Duration? at) {
    _startAt = at;
    _startTries = _startSteady = 0;
    _startTriedAt = null;
  }

  /// True while the video is still being brought to the place it should start from.
  bool _stillStarting(Duration p) {
    final start = _startAt;
    if (start == null || p <= Duration.zero) return false;
    if (_moved || finished) {
      _startAt = null;
      return false;
    }
    if (p >= start - const Duration(seconds: 15)) {
      // The player first reports the place it was asked for, even when the file then starts at the beginning.
      // So the place only counts once the video has played on from it for a few seconds.
      final step = (p - position.value).inMilliseconds;
      if (step > 0 && step < 2000) _startSteady += step;
      if (_startSteady >= 3000) _startAt = null;
      return false;
    }
    final tried = _startTriedAt;
    if (tried != null && DateTime.now().difference(tried) < const Duration(seconds: 10)) return true;
    if (_startTries >= 2) {
      _startAt = null;
      return false;
    }
    _startTries++;
    _startSteady = 0;
    _startTriedAt = DateTime.now();
    debugPrint('KITSU started at $p instead of $start');
    unawaited(player.seek(start));
    return true;
  }

  void _onPosition(Duration p) {
    if (_stillStarting(p)) return;
    // Only steady forward movement counts as watching. A jump from a seek does not.
    final step = (p - position.value).inMilliseconds;
    if (playing && step > 0 && step < 2000) playedMs += step;
    if (!seeking) position.value = p;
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
    if (now != null && !seeking && (now == 'intro' ? autoSkipIntro : autoSkipOutro) && _autoSkipped.add(now)) _skip();
  }

  void _save() {
    final d = duration.inMilliseconds / 1000;
    if (d <= 0 || leaving && finished) return;
    // Closed before anything played: keep the place saved last time.
    if (playedMs == 0 && !_moved) return;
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
  int _recoveredAt = 0;
  Future<void> _recover() async {
    final url = streamUrl;
    if (url == null || leaving) return;
    // A minute of steady playback since the last stop means the stream was fine again.
    if (playedMs - _recoveredAt > 60000) _recoveries = 0;
    if (_recoveries >= 3) {
      if (!picture) return _sourceFailed();
      _save();
      setState(() => error = 'The stream keeps stopping. Try again to pick up where you were.');
      _focusError();
      return;
    }
    _recoveries++;
    _recoveredAt = playedMs;
    _say('The stream stopped. Reconnecting');
    final at = position.value;
    // Opening again starts with the video's own choices, so the viewer's are put back.
    chose = _audioChose = _qualityChose = false;
    subKey = 'off';
    _inside = null;
    _startFrom(at);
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

  Future<void> _loadAniSkip() async {
    final mal = details?['mal_id'] as int?;
    final length = duration.inSeconds;
    if (mal != null && !cinema && length > 0 && !_aniSkipLoaded) {
      _aniSkipLoaded = true;
      try {
        aniSkip = (await ask('skip_times', {'mal_id': mal, 'episode': widget.episode, 'length': length.toDouble()})) as Map<String, dynamic>;
      } catch (_) {}
    }
  }

  Future<void> _loadSkip() async {
    // Movies and TV only stream: the file is not read in the background for chapters.
    if (cinema) return;
    unawaited(_loadAniSkip());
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
    final span = (fileSkip[k] ?? aniSkip[k]) as Map<String, dynamic>?;
    if (span == null) return;
    var to = (span['end'] as num).toDouble();
    final total = duration.inMilliseconds / 1000;
    if (k == 'outro' && to >= total - 2) to = total - 1;
    player.seek(Duration(milliseconds: (to * 1000).round()));
    _say(k == 'intro' ? 'Skipped intro' : 'Skipped outro');
  }

  // ---- Subtitles ----

  /// The ids of the subtitles inside the video, noted before the first outside one is added to the player. The
  /// player lists that one too, and it would show twice.
  Set<String>? _inside;

  List<_Sub> get embedded => [
        for (final t in player.state.tracks.subtitle)
          if (t.id != 'auto' && t.id != 'no' && (_inside?.contains(t.id) ?? true))
            _Sub(key: 'e:${t.id}', label: _trackName(t.title, t.language, t.id), language: t.language ?? '', track: t),
      ];

  /// The app shows English subtitles only.
  List<_Sub> get allSubs => onlyIn([...embedded, ...outside], const {'en'}, (s) => s.language, (s) => s.label);

  String _trackName(String? title, String? language, String id) {
    final t = trackTitle(title);
    final code = langCode(language);
    final names = _languageNames[code];
    final l = names != null ? _title(names.last) : code.toUpperCase();
    if (t.isEmpty) return l.isEmpty ? 'Track $id' : l;
    // "SDH" alone does not say which language it is.
    return l.isEmpty || t.toLowerCase().contains(l.toLowerCase()) ? t : '$l  ·  $t';
  }

  String _title(String s) => s[0].toUpperCase() + s.substring(1);

  bool _isEnglishAudio(AudioTrack t) {
    return bestInLanguage([t], 'en', (t) => t.language, (t) => t.title) != null;
  }

  String get _audioPrefKey => 'audio_pref:${widget.anime['id']}';

  Future<void> _saveAudioPref(AudioTrack t) async {
    final lang = (t.language ?? '').trim().toLowerCase();
    final title = (t.title ?? '').trim().toLowerCase();
    final val = lang.isNotEmpty
        ? 'lang:$lang'
        : title.isNotEmpty
            ? 'label:$title'
            : 'id:${t.id}';
    try {
      await ask('set_setting', {'key': _audioPrefKey, 'value': val});
    } catch (_) {}
  }

  bool _qualityChose = false;

  Future<void> _autoQuality() async {
    if (_qualityChose) return;
    final tracks = player.state.tracks.video.where((t) => t.id != 'auto' && t.id != 'no').toList();
    if (tracks.isEmpty) return;
    _qualityChose = true;
    try {
      final pref = (await ask('get_setting', {'key': 'quality_pref'})) as String?;
      if (pref == null || pref.isEmpty || pref == 'auto') return;
      String label(VideoTrack t) => (t.h ?? 0) > 0 ? '${t.h}p' : (t.title ?? 'Track ${t.id}');
      final match = tracks.where((t) => label(t) == pref).firstOrNull;
      if (match != null && match.id != player.state.track.video.id) {
        await _setQuality(match);
        if (mounted) setState(() {});
      }
    } catch (_) {}
  }

  /// Remembered track for this title wins; then match the show's country language; otherwise keep default.
  Future<void> _autoAudio() async {
    if (_audioChose) return;
    final tracks = _sounds;
    if (tracks.isEmpty) return;
    _audioChose = true;
    if (tracks.length == 1 && !cinema) return;
    final id = attempt;
    AudioTrack? chosen;
    try {
      final pref = await ask('get_setting', {'key': _audioPrefKey}) as String?;
      if (pref != null && pref.isNotEmpty) {
        if (pref.startsWith('lang:')) {
          chosen = bestInLanguage(tracks, langCode(pref.substring(5)), (t) => t.language, (t) => t.title);
        } else if (pref.startsWith('label:')) {
          final want = pref.substring(6);
          chosen = tracks.where((t) => (t.title ?? '').trim().toLowerCase() == want).firstOrNull;
        } else if (pref.startsWith('id:')) {
          final want = pref.substring(3);
          chosen = tracks.where((t) => t.id == want).firstOrNull;
        }
      }
    } catch (_) {}
    if (chosen == null) {
      // The country comes with the details, which may arrive after the sound tracks.
      for (var i = 0; cinema && details == null && i < 20 && mounted; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 200));
      }
      if (!mounted || id != attempt) return;
      final wanted = soundOrder(details?['country'] as String?, anime: !cinema);
      for (final l in wanted) {
        chosen ??= bestInLanguage(tracks, l, (t) => t.language, (t) => t.title);
      }
      // Dubbed into other languages only: another source most likely has the right sound.
      final foreign = chosen == null && tracks.every((t) => langCode(t.language).isNotEmpty);
      final dubbed = dubbedOnly(tracks, details?['country'] as String?, (t) => t.language, (t) => t.title);
      if (cinema && autoMode && !_soundSettled && magnet != null && (foreign || dubbed)) {
        if (chosen != null) _dubbed ??= magnet;
        if (_soundTries < 4 && (mirrors?.any((r) => r['magnet'] != magnet && !_failed.contains(r['magnet']) && (foreign || mayHaveSound(r, wanted.first))) ?? false)) {
          _soundTries++;
          _failed.add(magnet!);
          _say('That source is dubbed. Looking for the original sound');
          return unawaited(_retry());
        }
        if (_dubbed != null && _dubbed != magnet) return _playDubbed();
      }
    }
    // Only switch away from the stream's default audio if we matched a saved choice or the show's country language.
    if (chosen != null && chosen.id != player.state.track.audio.id) {
      await player.setAudioTrack(chosen);
      if (mounted) setState(() {});
    }
  }

  /// Lists the subtitles that are not inside the video: the ones that came with an anime stream or a download,
  /// and for movies and shows the ones from the subtitle service.
  Future<void> _loadOutside() async {
    final sid = streamId;
    if (sid == null) return;
    for (var tries = 0; tries < 3; tries++) {
      var found = const <_Sub>[];
      try {
        final list = (await ask('outside_subtitles', {'stream_id': sid})) as List<dynamic>;
        found = [
          for (final t in list.cast<Json>())
            _Sub(key: 'o:${t['id']}', label: t['name'] as String, language: t['language'] as String, coreId: t['id'] as int),
        ];
      } catch (e) {
        debugPrint('KITSU outside subtitles failed: $e');
      }
      // Another source was opened meanwhile: it lists its own.
      if (!mounted || streamId != sid) return;
      debugPrint('KITSU outside subtitles: ${found.length}');
      setState(() { outside = found; outsideDone = true; });
      unawaited(_autoPick());
      if (found.isNotEmpty || !cinema) return;
      // The service did not answer, or has none. Ask again a little later.
      await Future<void>.delayed(const Duration(seconds: 6));
      if (!mounted || streamId != sid) return;
    }
  }

  String get _subPrefKey => 'sub_pref:${widget.anime['id']}';

  Future<void> _saveSubPref(_Sub? s) async {
    final val = s == null
        ? 'off'
        : s.label.trim().isNotEmpty
            ? 'label:${s.label.trim().toLowerCase()}'
            : s.language.trim().isNotEmpty
                ? 'lang:${s.language.trim().toLowerCase()}'
                : 'on';
    try {
      await ask('set_setting', {'key': _subPrefKey, 'value': val});
    } catch (_) {}
  }

  /// Picks the remembered subtitle for this title first; otherwise uses the viewer's language setting.
  Future<void> _autoPick() async {
    // A subtitle can only be shown once the video is loaded, and only then are the ones inside it known.
    if (chose || !outsideDone || !mounted || duration <= Duration.zero) return;
    if (allSubs.isEmpty) return;
    chose = true;
    final id = attempt;
    final saved = (await ask('get_setting', {'key': _subPrefKey}).catchError((_) => null)) as String?;
    if (!mounted || id != attempt) return;
    if (saved == 'off') return _chooseSub(null);
    final list = allSubs;
    _Sub? inLanguage(String l) => bestInLanguage(list, l, (s) => s.language, (s) => s.label);
    _Sub? pick;
    if (saved != null && saved.startsWith('label:')) {
      final want = saved.substring(6);
      pick = list.where((s) => s.label.trim().toLowerCase() == want).firstOrNull ?? inLanguage(langCode(want));
    } else if (saved != null && saved.startsWith('lang:')) {
      pick = inLanguage(langCode(saved.substring(5)));
    }
    pick ??= inLanguage('en') ?? list.where((s) => trackRank(s.label) < 2).firstOrNull ?? list.first;
    await _chooseSub(pick);
  }

  Future<void> _chooseSub(_Sub? s, {bool remember = false}) async {
    if (s == null) {
      await player.setSubtitleTrack(SubtitleTrack.no());
      if (mounted) setState(() => subKey = 'off');
      if (remember) await _saveSubPref(null);
      return;
    }
    if (s.track != null) {
      await player.setSubtitleTrack(s.track!);
    } else {
      final id = s.coreId!;
      final sid = streamId;
      if (sid == null) return;
      var t = loadedCues[id];
      if (t == null) {
        _say('Loading subtitles');
        try {
          final page = (await ask('subtitle_cues', {'stream_id': sid, 'track': id, 'from': 0})) as Json;
          if (!mounted || streamId != sid) return;
          final cues = (page['cues'] as List<dynamic>).cast<Json>();
          if (cues.isEmpty) return _say('Could not load subtitles');
          t = SubtitleTrack.data(_srt(cues), title: s.label, language: s.language);
          loadedCues[id] = t;
        } catch (_) {
          _say('Could not load subtitles');
          return;
        }
      }
      if (!mounted || streamId != sid) return;
      _inside ??= {for (final t in player.state.tracks.subtitle) t.id};
      await player.setSubtitleTrack(t);
    }
    if (mounted) setState(() => subKey = s.key);
    if (remember) await _saveSubPref(s);
  }

  String _srt(List<Json> cues) {
    String ts(double s) {
      final ms = (s < 0 ? 0.0 : s * 1000).round();
      String p(int n, int w) => n.toString().padLeft(w, '0');
      return '${p(ms ~/ 3600000, 2)}:${p(ms ~/ 60000 % 60, 2)}:${p(ms ~/ 1000 % 60, 2)},${p(ms % 1000, 3)}';
    }

    final out = StringBuffer();
    var n = 0;
    for (final c in cues) {
      final start = (c['start'] as num).toDouble().clamp(0.0, double.infinity);
      var end = (c['end'] as num).toDouble();
      if (end <= start) end = start + 2;
      final text = (c['text'] as String).replaceAll(RegExp(r'\n{2,}'), '\n');
      out.writeln('${++n}\n${ts(start)} --> ${ts(end)}\n$text\n');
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
    if (playing) hideTimer = Timer(_hideAfter, () => mounted && !seeking ? _hideControls() : null);
  }

  void _lock(bool on) {
    lockTimer?.cancel();
    setState(() { locked = on; lockShown = on; controls = !on; });
    if (on) {
      _say('Screen locked');
      lockTimer = Timer(const Duration(seconds: 2), () => mounted ? setState(() => lockShown = false) : null);
    } else {
      _armHide();
    }
  }

  void _toggleControls() {
    if (locked) {
      lockTimer?.cancel();
      setState(() => lockShown = !lockShown);
      if (lockShown) lockTimer = Timer(const Duration(seconds: 2), () => mounted ? setState(() => lockShown = false) : null);
      return;
    }
    setState(() => controls = !controls);
    if (controls) _armHide();
  }

  void _jump(int seconds) {
    _moved = true;
    final to = position.value + Duration(seconds: seconds);
    player.seek(to < Duration.zero ? Duration.zero : (to > duration ? duration : to));
    _say(seconds > 0 ? 'Forward $seconds seconds' : 'Back ${-seconds} seconds', const Duration(milliseconds: 800));
  }

  // ---- Remote control ----

  /// Holds the remote while the controls are hidden.
  final _screenNode = FocusNode(debugLabel: 'player');
  final _barNode = FocusNode(debugLabel: 'seek bar');
  final _errorNode = FocusNode(debugLabel: 'try again');
  Timer? _scrubTimer;
  int _scrubSteps = 0;

  void _showControls() {
    if (!controls) setState(() => controls = true);
    _armHide();
    if (!isTv) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && controls && _screenNode.hasPrimaryFocus) _barNode.requestFocus();
    });
  }

  void _hideControls() {
    setState(() => controls = false);
    hideTimer?.cancel();
    // A menu that is open over the player keeps the remote.
    if (isTv && (ModalRoute.of(context)?.isCurrent ?? false)) _screenNode.requestFocus();
  }

  /// Moves the place in the video with the remote. Holding the button goes faster, and the video jumps once
  /// when the button is let go, not on every step.
  void _scrub(int direction) {
    if (duration <= Duration.zero) return;
    seeking = true;
    _moved = true;
    _showControls();
    hideTimer?.cancel();
    _scrubSteps++;
    final step = _scrubSteps > 30 ? 60 : _scrubSteps > 12 ? 30 : 10;
    final to = position.value + Duration(seconds: step * direction);
    position.value = to < Duration.zero ? Duration.zero : (to > duration ? duration : to);
    _scrubTimer?.cancel();
    _scrubTimer = Timer(const Duration(milliseconds: 450), () {
      _scrubSteps = 0;
      if (!mounted) return;
      player.seek(position.value).whenComplete(() => seeking = false);
      _armHide();
    });
  }

  void _leave() {
    _save();
    Navigator.of(context).maybePop();
  }

  /// The Try again button: a fresh start, with every source allowed again.
  void _tryAgain() {
    if (isTv) _screenNode.requestFocus();
    _handovers = _soundTries = 0;
    _dubbed = null;
    _soundSettled = false;
    // The one that just failed goes last: it is only used again when there is nothing else.
    final others = mirrors?.any((m) => !_failed.contains(m['magnet'])) ?? true;
    if (!others) _failed.clear();
    unawaited(_retry());
  }

  /// Before another source opens: its tracks are different ones, so nothing chosen for the old one may stay.
  Future<void> _forgetTracks() async {
    outside = [];
    outsideDone = false;
    chose = false;
    subKey = 'off';
    loadedCues.clear();
    _inside = null;
    _qualityChose = false;
    await player.stop();
    try {
      final native = player.platform as NativePlayer;
      await native.setProperty('vid', 'auto');
      await native.setProperty('aid', 'auto');
    } catch (_) {}
  }

  Future<void> _retry() async {
    final sid = streamId;
    if (sid != null) unawaited(ask('close_stream', {'stream_id': sid}).catchError((_) => null));
    streamId = null;
    attempt++;
    readyTimer?.cancel();
    skipTimer?.cancel();
    saveTimer?.cancel();
    _skipLoaded = false;
    _aniSkipLoaded = false;
    _checkedResume = false;
    _lengthChecked = false;
    duration = Duration.zero;
    fileSkip = {};
    _autoSkipped.clear();
    skipNow.value = null;
    ready = null;
    await _forgetTracks();
    unawaited(_start());
  }

  /// A movie file must run about as long as the film. A file far off is another video under the same name.
  void _verifyLength(Duration v) {
    if (!cinema || _lengthChecked || v.inSeconds < 60) return;
    final exp = _expectedSeconds;
    if (exp == null) return;
    _lengthChecked = true;
    final actual = v.inSeconds.toDouble();
    if ((actual - exp).abs() / exp <= (isMovie(widget.anime) ? 0.15 : 0.4)) return;
    _say('This file runs ${(actual / 60).round()} min but the movie is ${(exp / 60).round()} min. It may be the wrong video');
  }

  Future<void> _useMirror(Json release, {bool manual = true}) async {
    if (manual) autoMode = false;
    final sid = streamId;
    if (sid != null) unawaited(ask('close_stream', {'stream_id': sid}).catchError((_) => null));
    streamId = null;
    magnet = release['magnet'] as String;
    _failed.remove(magnet);
    _handovers = 0;
    attempt++;
    readyTimer?.cancel();
    skipTimer?.cancel();
    saveTimer?.cancel();
    _skipLoaded = false;
    _aniSkipLoaded = false;
    _checkedResume = false;
    _lengthChecked = false;
    duration = Duration.zero;
    fileSkip = {};
    _autoSkipped.clear();
    skipNow.value = null;
    ready = null;
    await _forgetTracks();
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
        autofocus: selected,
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

  void _subtitleSheet() => _sheet('Subtitles', (context, set) {
        final list = allSubs;
        return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          _option('Off', subKey == 'off', () async { await _chooseSub(null, remember: true); if (context.mounted) set(() {}); }),
          for (final s in list) _option(s.label, subKey == s.key, () async { await _chooseSub(s, remember: true); if (context.mounted) set(() {}); }),
          if (list.isEmpty) Padding(padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12), child: Text(outsideDone ? 'This video has no English subtitles.' : 'Looking for subtitles', style: const TextStyle(color: muted))),
          const Divider(color: divider, height: 24),
          _choice('Size', const [('small', 'Small'), ('medium', 'Medium'), ('large', 'Large')], subSize, (v) async { await _setPref('subSize', v); if (context.mounted) set(() {}); }),
          _choice('Style', const [('outline', 'Outline'), ('box', 'Box')], subStyle, (v) async { await _setPref('subStyle', v); if (context.mounted) set(() {}); }),
        ]);
      });

  /// The sound tracks there are to choose from. A stream with several qualities carries the same sound once per
  /// quality, without names. Those are copies, not a choice, and picking one would load a second quality for nothing.
  List<AudioTrack> get _sounds {
    final all = player.state.tracks.audio.where((t) => t.id != 'auto' && t.id != 'no').toList();
    final qualities = player.state.tracks.video.where((t) => t.id != 'auto' && t.id != 'no').length;
    final unnamed = all.every((t) => (t.title ?? '').trim().isEmpty && (t.language ?? '').trim().isEmpty);
    if (all.length > 1 && all.length == qualities && unnamed) return const [];
    // English and the language the title was made in. A video with neither shows what it has.
    final english = onlyIn(all, {'en', ...soundOrder(details?['country'] as String?, anime: !cinema)}, (t) => t.language, (t) => t.title);
    return english.isEmpty ? all : english;
  }

  /// Changes the quality. When every quality carries its own copy of the sound, that copy comes along, because
  /// otherwise the old quality would keep downloading just for its sound.
  Future<void> _setQuality(VideoTrack t) async {
    final sounds = player.state.tracks.audio.where((a) => a.id != 'auto' && a.id != 'no').toList();
    final at = player.state.tracks.video.where((v) => v.id != 'auto' && v.id != 'no').toList().indexWhere((v) => v.id == t.id);
    final copies = sounds.length > 1 && _sounds.isEmpty;
    await player.setVideoTrack(t);
    if (copies) await player.setAudioTrack(at < 0 ? AudioTrack.auto() : sounds[at]);
  }

  Future<void> _audioSheet() async {
    // Until one is picked the player only says "auto", so ask it which track that turned out to be.
    String? playingId;
    try {
      playingId = await (player.platform as NativePlayer).getProperty('aid');
    } catch (_) {}
    if (!mounted) return;
    _sheet('Sound', (context, set) {
        final tracks = [..._sounds]
          ..sort((a, b) => (_isEnglishAudio(b) ? 1 : 0).compareTo(_isEnglishAudio(a) ? 1 : 0));
        final chosen = player.state.track.audio.id;
        final current = chosen == 'auto' ? playingId : chosen;
        final subRel = !cinema ? mirrors?.where((r) => ((r['subtitles'] as List<dynamic>?) ?? const []).contains('Sub')).firstOrNull : null;
        final dubRel = !cinema ? mirrors?.where((r) => ((r['subtitles'] as List<dynamic>?) ?? const []).contains('Dub')).firstOrNull : null;
        final curRel = !cinema ? mirrors?.where((r) => r['magnet'] == magnet).firstOrNull : null;
        final isDub = ((curRel?['subtitles'] as List<dynamic>?) ?? const []).contains('Dub');
        return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          if (subRel != null && dubRel != null) ...[
            _choice('Language', const [('sub', 'Sub'), ('dub', 'Dub')], isDub ? 'dub' : 'sub', (v) {
              final target = v == 'dub' ? dubRel : subRel;
              if (target['magnet'] != magnet) {
                Navigator.pop(context);
                _wantQuality = null;
                _useMirror(target);
              }
            }),
            const Divider(color: divider, height: 24),
          ],
          for (final t in tracks) _option(_trackName(t.title, t.language, t.id), t.id == current, () async { await player.setAudioTrack(t); await _saveAudioPref(t); if (context.mounted) set(() {}); }),
          if (tracks.isEmpty && (subRel == null || dubRel == null)) const Padding(padding: EdgeInsets.symmetric(horizontal: 20, vertical: 12), child: Text('One sound track.', style: TextStyle(color: muted))),
        ]);
    });
  }

  void _speedSheet() => _sheet('Speed', (context, set) => Column(children: [
        for (final s in _speeds) _option(s == 1 ? 'Normal' : '${s}x', speed == s, () async { await player.setRate(s); if (context.mounted) set(() {}); }),
      ]));

  void _qualitySheet() => _sheet('Quality', (context, set) {
        final tracks = player.state.tracks.video.where((t) => t.id != 'auto' && t.id != 'no').toList()
          ..sort((a, b) => (b.h ?? 0).compareTo(a.h ?? 0));
        final current = player.state.track.video.id;
        String label(VideoTrack t) => (t.h ?? 0) > 0 ? '${t.h}p' : (t.title ?? 'Track ${t.id}');
        return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          _option('Auto', current == 'auto', () async {
            await _setQuality(VideoTrack.auto());
            try { await ask('set_setting', {'key': 'quality_pref', 'value': 'auto'}); } catch (_) {}
            if (context.mounted) set(() {});
          }),
          for (final t in tracks)
            _option(label(t), t.id == current, () async {
              await _setQuality(t);
              try { await ask('set_setting', {'key': 'quality_pref', 'value': label(t)}); } catch (_) {}
              if (context.mounted) set(() {});
            }),
          if (tracks.isEmpty) const Padding(padding: EdgeInsets.symmetric(horizontal: 20, vertical: 12), child: Text('Only one quality is available.', style: TextStyle(color: muted))),
        ]);
      });

  Future<void> _cinemaQualitySheet() async {
    var list = mirrors;
    if (list == null) {
      try {
        list = await findReleases(widget.anime, widget.episode);
        mirrors = list;
      } catch (_) {
        list = const [];
      }
    }
    if (!mounted) return;
    final all = list;
    final current = all.where((r) => r['magnet'] == magnet).firstOrNull;
    final qualities = <String>[];
    for (final r in all) {
      final q = r['quality'] as String? ?? '';
      if (q.isNotEmpty && q != 'Auto' && !qualities.contains(q)) qualities.add(q);
    }
    int lines(String q) => int.tryParse(q.replaceAll(RegExp(r'\D'), '')) ?? 0;
    qualities.sort((a, b) => lines(b).compareTo(lines(a)));
    _sheet('Quality', (context, set) => Column(children: [
          _option('Auto', autoMode, () {
            Navigator.pop(context);
            autoMode = true;
            _wantQuality = null;
            final first = all.where((r) => !_failed.contains(r['magnet'])).firstOrNull;
            if (first != null && first['magnet'] != magnet) unawaited(_useMirror(first, manual: false));
          }),
          for (final q in qualities)
            _option(q, !autoMode && current?['quality'] == q, () {
              Navigator.pop(context);
              final same = all.where((r) => r['quality'] == q);
              _wantQuality = q;
              // Already playing this quality: keep it instead of loading again.
              if (current?['quality'] == q) {
                autoMode = false;
              } else {
                unawaited(_useMirror(same.where((r) => !_failed.contains(r['magnet'])).firstOrNull ?? same.first));
              }
            }),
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
    _scrubTimer?.cancel();
    _screenNode.dispose();
    _errorNode.dispose();
    _barNode.dispose();
    for (final t in [hideTimer, toastTimer, saveTimer, readyTimer, skipTimer]) { t?.cancel(); }
    for (final s in subs) { s.cancel(); }
    final sid = streamId;
    if (sid != null) ask('close_stream', {'stream_id': sid}).catchError((_) => null);
    player.dispose();
    hudTimer?.cancel();
    // When replacing this player with another episode (_goTo), the new route's initState() already configured
    // landscape, immersive mode, wakelock and system UI — don't undo them here.
    if (!leaving) {
      WakelockPlus.disable();
      VolumeController.instance.showSystemUI = true;
      if (!isTv) {
        ScreenBrightness.instance.resetApplicationScreenBrightness();
        SystemChrome.setPreferredOrientations([]);
      }
      SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
    }
    position.dispose();
    buffered.dispose();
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

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    if (event is KeyUpEvent || !opened || error != null && !playing) return KeyEventResult.ignored;
    final k = event.logicalKey;
    final first = event is KeyDownEvent;
    if (k == LogicalKeyboardKey.mediaPlayPause || k == LogicalKeyboardKey.mediaPlay || k == LogicalKeyboardKey.mediaPause) {
      if (!first) return KeyEventResult.handled;
      k == LogicalKeyboardKey.mediaPlay ? player.play() : k == LogicalKeyboardKey.mediaPause ? player.pause() : player.playOrPause();
      _showControls();
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.mediaRewind || k == LogicalKeyboardKey.mediaFastForward) {
      _scrub(k == LogicalKeyboardKey.mediaRewind ? -1 : 1);
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.mediaTrackNext && first && nextEpisode != null) {
      _goTo(nextEpisode!);
      return KeyEventResult.handled;
    }
    if (locked) return KeyEventResult.ignored;
    // With the controls hidden, or on the seek bar, the arrows and OK drive the video itself.
    if (!controls || _barNode.hasPrimaryFocus) {
      if (k == LogicalKeyboardKey.arrowLeft || k == LogicalKeyboardKey.arrowRight) {
        _scrub(k == LogicalKeyboardKey.arrowLeft ? -1 : 1);
        return KeyEventResult.handled;
      }
      if (isSelectKey(k)) {
        if (!first) return KeyEventResult.handled;
        if (!controls && skipNow.value != null) {
          _skip();
        } else {
          player.playOrPause();
          _showControls();
        }
        return KeyEventResult.handled;
      }
    }
    if (!controls && (k == LogicalKeyboardKey.arrowUp || k == LogicalKeyboardKey.arrowDown)) {
      _showControls();
      return KeyEventResult.handled;
    }
    if (controls) _armHide();
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    // Like PC: the loader stays until the video is open and its length is known.
    final loading = (!opened || duration == Duration.zero || !picture) && (error == null || playing);
    return PopScope(
      // On a TV, Back closes the controls first and leaves the video second.
      canPop: !isTv || !controls || loading || error != null || !playing,
      onPopInvokedWithResult: (didPop, _) { if (!didPop) _hideControls(); },
      child: Focus(
      focusNode: _screenNode,
      autofocus: isTv,
      onKeyEvent: _onKey,
      child: Scaffold(
      backgroundColor: Colors.black,
      body: Stack(
        fit: StackFit.expand,
        children: [
          if (opened)
            Video(
              key: _videoKey,
              controller: video,
              controls: NoVideoControls,
              fit: fitMode == 'cover' ? BoxFit.cover : fitMode == 'fill' ? BoxFit.fill : BoxFit.contain,
              subtitleViewConfiguration: _subtitleLook(),
            ),
          if (opened) _gestures(),
          // With the controls hidden, a stall shows a spinner. With them shown, the spinner takes the play button's place.
          if (opened && buffering && playing && !controls && error == null) const IgnorePointer(child: Center(child: SizedBox(width: 36, height: 36, child: CircularProgressIndicator(strokeWidth: 3, color: accent)))),
          if (opened) _controls(),
          if (opened && !locked) _skipButton(),
          if (opened && locked) _unlockButton(),
          if (hud != null && level != null) _hud(),
          if (toast != null) Positioned(left: 0, right: 0, bottom: 96, child: Center(child: _toast(toast!))),
          if (loading) _loading(),
          if (error != null && !playing) _errorView(),
        ],
      ),
    ),
    ),
    );
  }

  /// Subtitle text as the viewer chose: three sizes, and an outline or a dark box.
  SubtitleViewConfiguration _subtitleLook() {
    // The text shrinks with the screen, and a TV counts as a small one that is watched from far away.
    final size = switch (subSize) { 'small' => 19.0, 'large' => 31.0, _ => 25.0 } * (isTv ? 1.6 : 1);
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
      padding: _subtitlePadding,
    );
  }

  /// Above the seek bar while the controls are showing, near the bottom otherwise.
  EdgeInsets get _subtitlePadding => EdgeInsets.fromLTRB(48, 0, 48, controls ? (isTv ? 120 : 100) : 36);

  Widget _toast(String text) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
        decoration: BoxDecoration(color: const Color(0xE6171717), borderRadius: BorderRadius.circular(14), border: Border.all(color: divider)),
        child: Text(text, style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w500)),
      );

  Widget _loading() => Stack(fit: StackFit.expand, children: [
        const ColoredBox(color: bg),
        // The title's artwork, blurred until the full picture arrives, dimmed so the text stays readable.
        Art((widget.anime['banner_url'] ?? widget.anime['cover_url']) as String?, preview: widget.anime['cover_url'] as String?),
        const ColoredBox(color: Color(0x80000000)),
        Center(
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            const SizedBox(width: 32, height: 32, child: CircularProgressIndicator(strokeWidth: 3, color: accent)),
            const SizedBox(height: 16),
            Text(status, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600)),
            const SizedBox(height: 4),
            Text(ready != null ? '${(ready! * 100).round()}% of the start is ready' : heading, style: const TextStyle(color: muted)),
          ]),
        ),
        if (!isTv) Positioned(top: 12, left: 12, child: SafeArea(child: _iconButton(Icons.arrow_back_rounded, _leave))),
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
                PrimaryButton(label: 'Try again', icon: Icons.refresh_rounded, focusNode: _errorNode, autofocus: true, onTap: _tryAgain),
              ]),
            ]),
          ),
        ),
        if (!isTv) Positioned(top: 12, left: 12, child: SafeArea(child: _iconButton(Icons.arrow_back_rounded, _leave))),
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

  double _volume = 0.5, _brightness = 0.5;
  double _lastSet = -1;

  void _dragStart(bool left) {
    hudTimer?.cancel();
    _lastSet = -1;
    setState(() { hud = left ? 'brightness' : 'volume'; level = left ? _brightness : _volume; });
  }

  void _dragUpdate(double dy, double height) {
    if (level == null || hud == null) return;
    // A full slide over the middle of the screen covers the whole range.
    final next = (level! - dy / (height * 0.6)).clamp(0.0, 1.0);
    setState(() => level = next);
    // The phone only needs a new value when it changed by a visible step.
    if ((next - _lastSet).abs() < 0.01 && next != 0 && next != 1) return;
    _lastSet = next;
    if (hud == 'brightness') {
      _brightness = next;
      ScreenBrightness.instance.setApplicationScreenBrightness(next).catchError((_) {});
    } else {
      _volume = next;
      VolumeController.instance.setVolume(next).catchError((_) {});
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
          onDoubleTap: () => locked ? null : _jump(_doubleAt < box.maxWidth / 2 ? -10 : 10),
          onVerticalDragStart: (d) => locked ? null : _dragStart(d.localPosition.dx < box.maxWidth / 2),
          onVerticalDragUpdate: (d) => locked ? null : _dragUpdate(d.delta.dy, box.maxHeight),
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

  Widget _unlockButton() => Positioned(
        top: 0,
        right: 0,
        child: SafeArea(
          child: IgnorePointer(
            ignoring: !lockShown,
            child: AnimatedOpacity(
              opacity: lockShown ? 1 : 0,
              duration: snap,
              child: Padding(padding: const EdgeInsets.all(16), child: _iconButton(Icons.lock_rounded, () => _lock(false), size: 26)),
            ),
          ),
        ),
      );

  /// An icon with its name under it, as in the bottom row of the controls.
  Widget _labelButton(IconData icon, String label, VoidCallback? onTap) => Tappable(
        onTap: onTap,
        child: Opacity(
          opacity: onTap == null ? 0.4 : 1,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              Icon(icon, size: 22, color: Colors.white),
              const SizedBox(width: 8),
              Text(label, style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
            ]),
          ),
        ),
      );

  Widget _controls() => ExcludeFocus(
        excluding: !controls || locked,
        child: IgnorePointer(
        ignoring: !controls || locked,
        child: AnimatedOpacity(
          opacity: controls && !locked ? 1 : 0,
          duration: snap,
          curve: Curves.easeOut,
          child: Stack(fit: StackFit.expand, children: [
            const DecoratedBox(decoration: BoxDecoration(gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, stops: [0, 0.3, 0.65, 1], colors: [Color(0xCC000000), Color(0x00000000), Color(0x00000000), Color(0xCC000000)]))),
            SafeArea(
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
                child: isTv ? _tvControls() : Column(children: [
                  Row(children: [
                    _iconButton(Icons.arrow_back_rounded, _leave),
                    const SizedBox(width: 4),
                    Expanded(child: Text(heading, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w700))),
                    _iconButton(Icons.lock_open_rounded, () => _lock(true)),
                  ]),
                  const Spacer(),
                  Row(mainAxisAlignment: MainAxisAlignment.center, children: [
                    _iconButton(Icons.replay_10_rounded, () => _jump(-10), size: 48),
                    const SizedBox(width: 72),
                    Tappable(
                      onTap: player.playOrPause,
                      child: SizedBox(
                        width: 72,
                        height: 72,
                        child: buffering && playing
                            ? const Center(child: SizedBox(width: 40, height: 40, child: CircularProgressIndicator(strokeWidth: 3, color: Colors.white)))
                            : Icon(playing ? Icons.pause_rounded : Icons.play_arrow_rounded, size: 72, color: Colors.white),
                      ),
                    ),
                    const SizedBox(width: 72),
                    _iconButton(Icons.forward_10_rounded, () => _jump(10), size: 48),
                  ]),
                  const Spacer(),
                  _seekBar(),
                  SingleChildScrollView(
                    scrollDirection: Axis.horizontal,
                    child: Row(mainAxisAlignment: MainAxisAlignment.center, children: [
                      _labelButton(Icons.speed_rounded, 'Speed (${speed == speed.roundToDouble() ? speed.toInt() : speed}x)', _speedSheet),
                      _labelButton(Icons.high_quality_rounded, 'Quality', cinema ? _cinemaQualitySheet : _qualitySheet),
                      if (!isMovie(widget.anime)) _labelButton(Icons.video_library_outlined, 'Episodes', _episodesSheet),
                      _labelButton(Icons.graphic_eq_rounded, 'Audio', _audioSheet),
                      _labelButton(Icons.subtitles_outlined, 'Subtitles', _subtitleSheet),
                      if (nextEpisode != null) _labelButton(Icons.skip_next_rounded, 'Next Ep.', () => _goTo(nextEpisode!)),
                    ]),
                  ),
                ]),
              ),
            ),
          ]),
        ),
      ),
      );

  /// The controls for a remote: the title, then the seek bar with one row of buttons under it.
  Widget _tvControls() => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(heading, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 22, fontWeight: FontWeight.w700)),
        Expanded(
          child: Center(
            child: buffering && playing
                ? const SizedBox(width: 44, height: 44, child: CircularProgressIndicator(strokeWidth: 3, color: Colors.white))
                : playing
                    ? null
                    : const Icon(Icons.pause_rounded, size: 88, color: Colors.white),
          ),
        ),
        Focus(focusNode: _barNode, child: ListenableBuilder(listenable: _barNode, builder: (_, _) => _tvSeekBar(_barNode.hasPrimaryFocus))),
        const SizedBox(height: 6),
        SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: Row(children: [
            _labelButton(playing ? Icons.pause_rounded : Icons.play_arrow_rounded, playing ? 'Pause' : 'Play', player.playOrPause),
            if (nextEpisode != null) _labelButton(Icons.skip_next_rounded, 'Next episode', () => _goTo(nextEpisode!)),
            if (!isMovie(widget.anime)) _labelButton(Icons.video_library_outlined, 'Episodes', _episodesSheet),
            _labelButton(Icons.subtitles_outlined, 'Subtitles', _subtitleSheet),
            _labelButton(Icons.graphic_eq_rounded, 'Audio', _audioSheet),
            _labelButton(Icons.high_quality_rounded, 'Quality', cinema ? _cinemaQualitySheet : _qualitySheet),
            _labelButton(Icons.speed_rounded, 'Speed', _speedSheet),
          ]),
        ),
      ]);

  Widget _tvSeekBar(bool focused) => ListenableBuilder(
        listenable: Listenable.merge([position, buffered]),
        builder: (context, _) {
          final total = duration.inMilliseconds;
          double share(Duration d) => total <= 0 ? 0 : (d.inMilliseconds / total).clamp(0.0, 1.0);
          const time = TextStyle(fontSize: 15, fontWeight: FontWeight.w600, fontFeatures: [FontFeature.tabularFigures()]);
          return SizedBox(
            height: 36,
            child: Row(children: [
              SizedBox(width: 72, child: Text(_clock(position.value), style: time)),
              Expanded(
                child: LayoutBuilder(builder: (_, box) {
                  final thick = focused ? 8.0 : 4.0;
                  Widget bar(double width, Color color) => Container(width: width, height: thick, decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(3)));
                  final at = box.maxWidth * share(position.value);
                  return Stack(alignment: Alignment.centerLeft, clipBehavior: Clip.none, children: [
                    bar(box.maxWidth, const Color(0x40FFFFFF)),
                    bar(box.maxWidth * share(buffered.value), const Color(0x66FFFFFF)),
                    bar(at, accent),
                    if (focused) Positioned(left: at - 10, child: Container(width: 20, height: 20, decoration: const BoxDecoration(color: Colors.white, shape: BoxShape.circle))),
                  ]);
                }),
              ),
              SizedBox(width: 72, child: Text(_clock(duration), textAlign: TextAlign.right, style: time)),
            ]),
          );
        },
      );

  Widget _seekBar() => ValueListenableBuilder<Duration>(
        valueListenable: position,
        builder: (context, pos, _) => ValueListenableBuilder<Duration>(
          valueListenable: buffered,
          builder: (context, buf, _) {
            final total = duration.inMilliseconds.toDouble();
            final value = total <= 0 ? 0.0 : pos.inMilliseconds.clamp(0, total.toInt()).toDouble();
            final secValue = total <= 0 ? 0.0 : buf.inMilliseconds.clamp(0, total.toInt()).toDouble();
            return Row(children: [
              Expanded(
                child: SliderTheme(
                  data: SliderTheme.of(context).copyWith(
                    trackHeight: 3,
                    activeTrackColor: accent,
                    secondaryActiveTrackColor: const Color(0x99FFFFFF),
                    inactiveTrackColor: const Color(0x33FFFFFF),
                    thumbColor: accent,
                    overlayShape: SliderComponentShape.noOverlay,
                    thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 6),
                  ),
                  child: Slider(
                    min: 0,
                    max: total <= 0 ? 1 : total,
                    value: value,
                    secondaryTrackValue: secValue,
                    onChangeStart: (_) { seeking = true; _moved = true; hideTimer?.cancel(); },
                    onChanged: (v) => position.value = Duration(milliseconds: v.round()),
                    onChangeEnd: (v) { seeking = false; player.seek(Duration(milliseconds: v.round())); _armHide(); },
                  ),
                ),
              ),
              SizedBox(width: 64, child: Text(_clock(duration - pos < Duration.zero ? Duration.zero : duration - pos), textAlign: TextAlign.right, style: const TextStyle(fontSize: 13, color: Colors.white))),
            ]);
          },
        ),
      );

  Widget _skipButton() => ValueListenableBuilder<String?>(
        valueListenable: skipNow,
        builder: (context, k, _) => Positioned(
          right: 24,
          bottom: controls ? (isTv ? 130 : 110) : 40,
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
                          Text('${k == 'intro' ? 'Skip intro' : 'Skip outro'}${isTv && !controls ? ' (OK)' : ''}', style: const TextStyle(fontWeight: FontWeight.w600)),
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
