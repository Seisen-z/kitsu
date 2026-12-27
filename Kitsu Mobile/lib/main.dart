import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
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
import 'tv.dart';
import 'update_dialog.dart';
import 'updates.dart';
import 'package:url_launcher/url_launcher.dart';
import 'widgets/nav_bar.dart';
import 'widgets/ui.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await detectTv();
  if (isTv) {
    await SystemChrome.setPreferredOrientations([DeviceOrientation.landscapeLeft, DeviceOrientation.landscapeRight]);
  }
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
  // Keep more pictures in memory on phones, but stay lean on low-RAM TV sticks.
  PaintingBinding.instance.imageCache.maximumSize = isTv ? 250 : 2000;
  PaintingBinding.instance.imageCache.maximumSizeBytes = isTv ? (48 << 20) : (400 << 20);
  // Picks up downloads that were running when the app closed.
  downloads.refresh();
  applyAlerts().catchError((_) {});
  startOpenChecks();
  runApp(const KitsuApp());
}

final _tvPolicy = tvTraversal();

class KitsuApp extends StatelessWidget {
  const KitsuApp({super.key});

  @override
  Widget build(BuildContext context) => MaterialApp(
        title: 'Kitsu',
        debugShowCheckedModeBanner: false,
        theme: kitsuTheme(),
        builder: !isTv
            ? null
            : (context, child) => MediaQuery(
                  // Every page already keeps clear of this padding, so on TVs it doubles as the safe area.
                  data: MediaQuery.of(context).copyWith(padding: tvEdge, viewPadding: tvEdge),
                  child: FocusTraversalGroup(policy: _tvPolicy, child: child!),
                ),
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
  int _unreadNotifications = 0;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _lookForUpdate();
    _checkNotifications();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    for (final n in [..._tabNodes, ..._pages, _menu]) { n.dispose(); }
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) {
      _lookForUpdate();
      _checkNotifications();
    }
  }

  Future<void> _checkNotifications() async {
    try {
      final seenRaw = await ask('get_setting', {'key': 'notifications_seen_at'});
      final seenAt = int.tryParse((seenRaw as String?) ?? '') ?? 0;
      final list = ((await ask('latest_episodes', {'page': 1})) as List<dynamic>).cast<Map<String, dynamic>>();
      final count = list.where((it) {
        final airsAt = (it['airing'] as Map<String, dynamic>?)?['airs_at'] as int? ?? 0;
        return airsAt > seenAt;
      }).length;
      if (mounted) setState(() => _unreadNotifications = count);
    } catch (_) {}
  }

  void _openNotifications() {
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    setState(() => _unreadNotifications = 0);
    ask('set_setting', {'key': 'notifications_seen_at', 'value': '$now'}).catchError((_) {});
    _open(const NotificationsScreen());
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
      final notified = await ask('get_setting', {'key': 'notified_update_version'}).catchError((_) => null);
      if (notified != found.version) {
        await showUpdateAvailable(found.version);
        ask('set_setting', {'key': 'notified_update_version', 'value': found.version}).catchError((_) {});
      }
      if (!mounted) return;
      final go = await showDialog<bool>(
        context: context,
        builder: (c) => AlertDialog(
          backgroundColor: surface,
          title: const Text('Update available'),
          content: Text('Kitsu ${found.version} is ready. Updating keeps your list and downloads.'),
          actions: [
            TextButton(onPressed: () => Navigator.pop(c, false), child: const Text('Later')),
            TextButton(autofocus: isTv, onPressed: () => Navigator.pop(c, true), child: const Text('Update')),
          ],
        ),
      );
      if (go != true || !mounted) return;
      if (!found.isApk) {
        await launchUrl(Uri.parse(found.url), mode: LaunchMode.externalApplication);
        return;
      }
      await runInAppUpdate(context, found);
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

  // ---- TV: the remote is either on the side menu or on the page ----

  final _menu = FocusScopeNode(debugLabel: 'menu');
  final _tabNodes = [for (final i in items) FocusNode(debugLabel: i.label)];

  /// Each page remembers where the remote was on it.
  final _pages = [for (final i in items) FocusScopeNode(debugLabel: '${i.label} page')];

  void _toMenu() => _tabNodes[tab].requestFocus();

  void _toPage() {
    final page = _pages[tab];
    final targets = page.traversalDescendants.where((n) => n is! FocusScopeNode);
    if (page.focusedChild != null) {
      page.requestFocus();
    } else if (targets.isNotEmpty) {
      targets.first.requestFocus();
    } else if (tab != 3) {
      // Still loading: wait here, and the page takes the remote when it is ready. An empty Downloads page has nothing to go to.
      page.requestFocus();
    }
  }

  void _tvSelect(int i) {
    setState(() { navTab = i; tab = i; });
    // The page can only be focused once it is the one on show.
    WidgetsBinding.instance.addPostFrameCallback((_) { if (mounted && tab == i) _toPage(); });
  }

  KeyEventResult _menuKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    if (event.logicalKey == LogicalKeyboardKey.arrowRight) {
      _toPage();
      return KeyEventResult.handled;
    }
    return event.logicalKey == LogicalKeyboardKey.arrowLeft ? KeyEventResult.handled : KeyEventResult.ignored;
  }

  KeyEventResult _pageKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent || event.logicalKey != LogicalKeyboardKey.arrowLeft) return KeyEventResult.ignored;
    final at = FocusManager.instance.primaryFocus;
    if (at == null || at is FocusScopeNode || !at.focusInDirection(TraversalDirection.left)) {
      // Holding left stops at the first item, so a fast scroll back does not open the menu.
      if (event is KeyDownEvent) _toMenu();
    }
    return KeyEventResult.handled;
  }

  /// Back goes from the page to the menu, then to the first page, then out of the app.
  void _tvBack() {
    if (!_menu.hasFocus) {
      _toMenu();
    } else if (tab != 0) {
      setState(() { navTab = 0; tab = 0; });
      _tabNodes[0].requestFocus();
    } else {
      SystemNavigator.pop();
    }
  }

  Widget _tvShell(int ongoing) => PopScope(
        canPop: false,
        onPopInvokedWithResult: (didPop, _) { if (!didPop) _tvBack(); },
        child: Scaffold(
          body: MediaQuery.removePadding(
            context: context,
            removeLeft: true,
            child: Stack(children: [
              Positioned.fill(
                left: tvMenuWidth,
                child: Focus(
                  canRequestFocus: false,
                  skipTraversal: true,
                  onKeyEvent: _pageKey,
                  child: IndexedStack(index: tab, children: [
                    for (var i = 0; i < _tabScreens.length; i++)
                      ExcludeFocus(excluding: tab != i, child: FocusScope(node: _pages[i], autofocus: i == 0, child: _tabScreens[i])),
                  ]),
                ),
              ),
              // The page dims while the menu is open, so it is clear where the remote is.
              Positioned.fill(
                left: tvMenuWidth,
                child: IgnorePointer(
                  child: AnimatedOpacity(opacity: tvMenuFocused ? 1 : 0, duration: snap, child: const ColoredBox(color: Color(0x8A000000))),
                ),
              ),
              Positioned(
                left: 0,
                top: 0,
                bottom: 0,
                child: Focus(
                  canRequestFocus: false,
                  skipTraversal: true,
                  onKeyEvent: _menuKey,
                  onFocusChange: (v) => setState(() => tvMenuFocused = v),
                  child: FocusScope(
                    node: _menu,
                    child: TvSideNav(
                      items: items,
                      index: navTab,
                      open: tvMenuFocused,
                      nodes: _tabNodes,
                      onSelect: _tvSelect,
                      onSearch: () => _open(SearchScreen(scope: tab < 3 ? tab : 0)),
                      onNotifications: _openNotifications,
                      badges: {if (ongoing > 0) 3: ongoing},
                      unreadNotifications: _unreadNotifications,
                    ),
                  ),
                ),
              ),
            ]),
          ),
        ),
      );

  static const _tabScreens = [
    AnimeScreen(),
    CinemaScreen(kind: 'Movie', title: 'Movies'),
    CinemaScreen(kind: 'Series', title: 'TV Shows'),
    DownloadsScreen(),
    SettingsScreen(),
  ];

  void _open(Widget screen) => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => screen));

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: downloads,
        builder: (context, _) {
          final ongoing = downloads.items.where((d) => d['state'] != 'done' && d['state'] != 'failed').length;
          if (isTv) return _tvShell(ongoing);
          return Scaffold(
            body: Stack(
              children: [
                IndexedStack(index: tab, children: _tabScreens),
                if (tab < 3)
                  Positioned(
                    top: MediaQuery.paddingOf(context).top + 8,
                    right: 8,
                    child: Row(children: [
                      _TopButton(Icons.notifications_none_rounded, 'Notifications', _openNotifications, badge: _unreadNotifications),
                      _TopButton(Icons.download_rounded, 'Downloads', () => _select(3), badge: ongoing),
                      _TopButton(Icons.search_rounded, 'Search', () => _open(SearchScreen(scope: tab))),
                    ]),
                  ),
                Positioned(
                  left: 0,
                  right: 0,
                  bottom: 0,
                  child: RepaintBoundary(
                    child: FloatingNav(
                      items: items,
                      index: navTab,
                      onSelect: _select,
                      badges: {if (ongoing > 0) 3: ongoing},
                    ),
                  ),
                ),
              ],
            ),
          );
        },
      );
}

/// A round-cornered icon over the page art, top right.
class _TopButton extends StatelessWidget {
  const _TopButton(this.icon, this.label, this.onTap, {this.badge = 0});

  final IconData icon;
  final String label;
  final VoidCallback onTap;
  final int badge;

  @override
  Widget build(BuildContext context) => Tappable(
        onTap: onTap,
        child: Semantics(
          button: true,
          label: label,
          child: Stack(
            clipBehavior: Clip.none,
            children: [
              Container(
                width: 44,
                height: 44,
                margin: const EdgeInsets.only(left: 4),
                decoration: BoxDecoration(color: const Color(0x660E0E0E), borderRadius: BorderRadius.circular(12)),
                child: Icon(icon, size: 24),
              ),
              if (badge > 0)
                Positioned(
                  right: 2,
                  top: 2,
                  child: Container(
                    constraints: const BoxConstraints(minWidth: 18, minHeight: 18),
                    padding: const EdgeInsets.symmetric(horizontal: 5),
                    alignment: Alignment.center,
                    decoration: BoxDecoration(color: accent, borderRadius: BorderRadius.circular(999)),
                    child: Text(
                      badge > 99 ? '99+' : '$badge',
                      style: const TextStyle(color: Colors.white, fontSize: 10, fontWeight: FontWeight.w700, height: 1),
                    ),
                  ),
                ),
            ],
          ),
        ),
      );
}
