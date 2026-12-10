import 'package:flutter/material.dart';
import 'package:path_provider/path_provider.dart';

import 'core.dart';
import 'screens/anime.dart';
import 'screens/cinema.dart';
import 'screens/settings.dart';
import 'src/rust/frb_generated.dart';
import 'theme.dart';
import 'widgets/nav_bar.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  final dir = await getApplicationSupportDirectory();
  await startCore(dir.path);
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

class _ShellState extends State<Shell> {
  int tab = 0;

  static const items = [
    NavItem('Anime', Icons.play_circle_outline_rounded, Icons.play_circle_rounded),
    NavItem('Movies', Icons.movie_outlined, Icons.movie_rounded),
    NavItem('TV Shows', Icons.live_tv_outlined, Icons.live_tv_rounded),
    NavItem('Settings', Icons.tune_rounded, Icons.tune_rounded),
  ];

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
                SettingsScreen(),
              ],
            ),
            Positioned(
              left: 0,
              right: 0,
              bottom: 0,
              child: FloatingNav(items: items, index: tab, onSelect: (i) => setState(() => tab = i)),
            ),
          ],
        ),
      );
}
