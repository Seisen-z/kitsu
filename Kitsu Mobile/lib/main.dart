import 'package:flutter/material.dart';
import 'package:media_kit/media_kit.dart';
import 'package:path_provider/path_provider.dart';

import 'alerts.dart';
import 'core.dart';
import 'downloads.dart';
import 'screens/anime.dart';
import 'screens/cinema.dart';
import 'screens/downloads.dart';
import 'screens/notifications.dart';
import 'screens/search.dart';
import 'screens/settings.dart';
import 'src/rust/frb_generated.dart';
import 'theme.dart';
import 'updates.dart';
import 'package:url_launcher/url_launcher.dart';
import 'widgets/nav_bar.dart';
import 'widgets/ui.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  MediaKit.ensureInitialized();
  try {
    await RustLib.init();
    final dir = await getApplicationSupportDirectory();
    await startCore(dir.path);
  } catch (e) {
    runApp(MaterialApp(
      title: 'Kitsu',
      debugShowCheckedModeBanner: false,
      theme: kitsuTheme(),
      home: Scaffold(
        body: Center(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Text('Kitsu could not start.\n$e', textAlign: TextAlign.center, style: const TextStyle(color: muted)),
          ),
        ),
      ),
    ));
    return;
  }
  await loadImageBase();
  // Keep more pictures in memory, so scrolling back never reloads them.
  PaintingBinding.instance.imageCache.maximumSize = 2000;
  PaintingBinding.instance.imageCache.maximumSizeBytes = 400 << 20;
  // Picks up downloads that were running when the app closed.
  downloads.refresh();
  applyAlerts().catchError((_) {});
  startOpenChecks();
  runApp(const KitsuApp());
}

class KitsuApp extends StatelessWidget {
  const KitsuApp({super.key});

  @override
  Widget build(BuildContext context) => MaterialApp(
        title: 'Kitsu',
        debugShowCheckedModeBanner: false,
        theme: kitsuTheme(),
        home: const Shell(),
      );
}

/// The four screens behind the bottom bar. Each keeps its place when you switch.
class Shell extends StatefulWidget {
  const Shell({super.key});

  @override
  State<Shell> createState() => _ShellState();
}

class _ShellState extends State<Shell> with WidgetsBindingObserver {
  /// The page shown, and the tab the highlight is on. The highlight moves first, so its glide is not
  /// interrupted by the page being built in the same frame.
  int tab = 0;
  int navTab = 0;

  static const items = [
    NavItem('Anime', Icons.play_circle_outline_rounded, Icons.play_circle_rounded),
    NavItem('Movies', Icons.movie_outlined, Icons.movie_rounded),
    NavItem('TV Shows', Icons.live_tv_outlined, Icons.live_tv_rounded),
    NavItem('Downloads', Icons.download_outlined, Icons.download_rounded),
    NavItem('Settings', Icons.tune_rounded, Icons.tune_rounded),
  ];

  String? _offered;
  DateTime? _lastCheck;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _lookForUpdate();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) _lookForUpdate();
  }

  /// Checks GitHub for a newer phone release at launch and whenever the app comes back, at most every 30 minutes.
  Future<void> _lookForUpdate() async {
    final last = _lastCheck;
    if (last != null && DateTime.now().difference(last) < const Duration(minutes: 30)) return;
    _lastCheck = DateTime.now();
    try {
      final found = await checkForUpdate();
      if (!mounted || found == null || _offered == found.version) return;
      _offered = found.version;
      final go = await showDialog<bool>(
        context: context,
        builder: (c) => AlertDialog(
          backgroundColor: surface,
          title: const Text('Update available'),
          content: Text('Kitsu ${found.version} is ready. Installing it over this version keeps your list and downloads.'),
          actions: [
            TextButton(onPressed: () => Navigator.pop(c, false), child: const Text('Later')),
            TextButton(onPressed: () => Navigator.pop(c, true), child: const Text('Download')),
          ],
        ),
      );
      if (go == true) await launchUrl(Uri.parse(found.url), mode: LaunchMode.externalApplication);
    } catch (_) {
      _lastCheck = null; // offline: try again next time
    }
  }

  void _select(int i) {
    if (i == navTab) return;
    setState(() => navTab = i);
    Future.delayed(const Duration(milliseconds: 160), () {
      if (mounted && navTab == i) setState(() => tab = i);
    });
  }

  void _open(Widget screen) => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => screen));

  @override
  Widget build(BuildContext context) => Scaffold(
        body: Stack(
          children: [
            IndexedStack(
              index: tab,
              children: const [
                AnimeScreen(),
                CinemaScreen(kind: 'Movie', title: 'Movies'),
                CinemaScreen(kind: 'Series', title: 'TV Shows'),
                DownloadsScreen(),
                SettingsScreen(),
              ],
            ),
            if (tab < 3)
              Positioned(
                top: MediaQuery.paddingOf(context).top + 8,
                right: 8,
                child: Row(children: [
                  _TopButton(Icons.notifications_none_rounded, 'Notifications', () => _open(const NotificationsScreen())),
                  _TopButton(Icons.download_rounded, 'Downloads', () => _select(3)),
                  _TopButton(Icons.search_rounded, 'Search', () => _open(SearchScreen(scope: tab))),
                ]),
              ),
            Positioned(
              left: 0,
              right: 0,
              bottom: 0,
              child: RepaintBoundary(child: FloatingNav(items: items, index: navTab, onSelect: _select)),
            ),
          ],
        ),
      );
}

/// A round-cornered icon over the page art, top right.
class _TopButton extends StatelessWidget {
  const _TopButton(this.icon, this.label, this.onTap);

  final IconData icon;
  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Tappable(
        onTap: onTap,
        child: Semantics(
          button: true,
          label: label,
          child: Container(
            width: 44,
            height: 44,
            margin: const EdgeInsets.only(left: 4),
            decoration: BoxDecoration(color: const Color(0x660E0E0E), borderRadius: BorderRadius.circular(12)),
            child: Icon(icon, size: 24),
          ),
        ),
      );
}
