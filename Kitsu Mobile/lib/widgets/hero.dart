import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../format.dart';
import '../theme.dart';
import '../tv.dart';
import 'shelf.dart';
import 'state.dart';
import 'ui.dart';

double get heroHeight => isTv ? 370.0 : 480.0;

/// Large paging carousel of trending titles with a page title on top and dots below.
class HeroCarousel extends StatefulWidget {
  const HeroCarousel({super.key, required this.pageTitle, required this.items});

  final String pageTitle;
  final List<dynamic> items;

  @override
  State<HeroCarousel> createState() => _HeroCarouselState();
}

class _HeroCarouselState extends State<HeroCarousel> {
  final controller = PageController();
  Timer? timer;
  int page = 0;

  /// On a TV the banner button turns the pages itself: right for the next title, left for the one before.
  KeyEventResult _tvKey(KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final by = event.logicalKey == LogicalKeyboardKey.arrowRight ? 1 : event.logicalKey == LogicalKeyboardKey.arrowLeft ? -1 : 0;
    final to = page + by;
    // Left on the first title is not used here, so it opens the side menu.
    if (by == 0 || to < 0) return KeyEventResult.ignored;
    if (to < widget.items.length.clamp(0, 6)) setState(() => page = to);
    return KeyEventResult.handled;
  }

  @override
  void initState() {
    super.initState();
    // On TV, never auto-slide the hero while navigating with a remote.
    if (!isTv) {
      timer = Timer.periodic(const Duration(seconds: 6), (_) {
        final count = widget.items.length.clamp(0, 6);
        if (!controller.hasClients || count < 2) return;
        controller.animateToPage((page + 1) % count, duration: const Duration(milliseconds: 350), curve: Curves.easeOut);
      });
    }
  }

  @override
  void dispose() {
    timer?.cancel();
    controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final items = widget.items.take(6).toList();
    final safePage = items.isEmpty ? 0 : page.clamp(0, items.length - 1);
    return SizedBox(
      height: heroHeight,
      child: Stack(
        children: [
          if (isTv)
            _Slide(item: items[safePage] as Json, onKey: _tvKey)
          else
            PageView.builder(
              controller: controller,
              itemCount: items.length,
              onPageChanged: (i) => setState(() => page = i),
              itemBuilder: (_, i) => _Slide(item: items[i] as Json),
            ),
          Positioned(
            top: MediaQuery.paddingOf(context).top + 14,
            left: pagePad,
            child: Text(widget.pageTitle, style: const TextStyle(fontSize: 26, fontWeight: FontWeight.w700, letterSpacing: -0.4, shadows: [Shadow(blurRadius: 8, color: Color(0x99000000))])),
          ),
          Positioned(
            right: pagePad,
            bottom: 18,
            child: Row(
              children: [
                for (var i = 0; i < items.length; i++)
                  AnimatedContainer(
                    duration: snap,
                    curve: Curves.easeOut,
                    margin: const EdgeInsets.only(left: 6),
                    width: i == safePage ? 20 : 6,
                    height: 6,
                    decoration: BoxDecoration(color: i == safePage ? accent : const Color(0x66FFFFFF), borderRadius: BorderRadius.circular(3)),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _Slide extends StatelessWidget {
  const _Slide({required this.item, this.onKey});

  final Json item;
  final KeyEventResult Function(KeyEvent event)? onKey;

  @override
  Widget build(BuildContext context) {
    final art = (isTv ? (item['banner_url'] ?? item['cover_url']) : (item['cover_url'] ?? item['banner_url'])) as String?;
    final meta = metaParts(item, episodes: false);
    return Stack(
      fit: StackFit.expand,
      children: [
        // Only the picture fades between titles on TV. The button stays, so the remote keeps its place.
        if (isTv)
          AnimatedSwitcher(
            duration: const Duration(milliseconds: 260),
            child: SizedBox.expand(key: ValueKey(item['id']), child: Art(art, alignment: Alignment.topCenter, preview: item['cover_url'] as String?, cacheWidth: 1280)),
          )
        else
          Art(art, alignment: Alignment.topCenter, preview: item['cover_url'] as String?, cacheWidth: 900),
        const DecoratedBox(
          decoration: BoxDecoration(
            gradient: LinearGradient(
              begin: Alignment.topCenter,
              end: Alignment.bottomCenter,
              stops: [0, 0.25, 0.62, 1],
              colors: [Color(0x99000000), Color(0x00000000), Color(0xB30E0E0E), bg],
            ),
          ),
        ),
        if (isTv)
          const DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.centerLeft,
                end: Alignment.centerRight,
                stops: [0, 0.45, 0.85],
                colors: [Color(0xD90E0E0E), Color(0x730E0E0E), Color(0x00000000)],
              ),
            ),
          ),
        Positioned(
          left: pagePad,
          right: pagePad,
          bottom: isTv ? 28 : 40,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              ConstrainedBox(
                constraints: BoxConstraints(maxWidth: isTv ? 560 : double.infinity),
                child: Text(item['title'] as String, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: isTv ? 34 : 32, fontWeight: FontWeight.w700, height: 1.05, letterSpacing: -0.8)),
              ),
              if (meta.isNotEmpty) ...[
                const SizedBox(height: 8),
                Text(meta.join('  ·  '), style: const TextStyle(fontSize: 14, color: Color(0xFFEDEDED))),
              ],
              const SizedBox(height: 16),
              PrimaryButton(label: 'Details', icon: Icons.play_arrow_rounded, autofocus: !tvMenuFocused, onKey: onKey, onTap: () => openDetails(context, item)),
            ],
          ),
        ),
      ],
    );
  }
}

class HeroSkeleton extends StatelessWidget {
  const HeroSkeleton({super.key});

  @override
  Widget build(BuildContext context) => Block(height: heroHeight, radius: 0);
}
