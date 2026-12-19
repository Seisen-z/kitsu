import 'dart:async';

import 'package:flutter/material.dart';

import '../format.dart';
import '../theme.dart';
import 'shelf.dart';
import 'state.dart';
import 'ui.dart';

const heroHeight = 480.0;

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

  @override
  void initState() {
    super.initState();
    timer = Timer.periodic(const Duration(seconds: 6), (_) {
      final count = widget.items.length.clamp(0, 6);
      if (!controller.hasClients || count < 2) return;
      controller.animateToPage((page + 1) % count, duration: const Duration(milliseconds: 350), curve: Curves.easeOut);
    });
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
    return SizedBox(
      height: heroHeight,
      child: Stack(
        children: [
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
                    width: i == page ? 20 : 6,
                    height: 6,
                    decoration: BoxDecoration(color: i == page ? accent : const Color(0x66FFFFFF), borderRadius: BorderRadius.circular(3)),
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
  const _Slide({required this.item});

  final Json item;

  @override
  Widget build(BuildContext context) {
    final art = (item['cover_url'] ?? item['banner_url']) as String?;
    final meta = metaParts(item, episodes: false);
    return Stack(
      fit: StackFit.expand,
      children: [
        Art(art, alignment: Alignment.topCenter),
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
        Positioned(
          left: pagePad,
          right: pagePad,
          bottom: 40,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(item['title'] as String, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 32, fontWeight: FontWeight.w700, height: 1.05, letterSpacing: -0.8)),
              if (meta.isNotEmpty) ...[
                const SizedBox(height: 8),
                Text(meta.join('  ·  '), style: const TextStyle(fontSize: 14, color: Color(0xFFEDEDED))),
              ],
              const SizedBox(height: 16),
              PrimaryButton(label: 'Details', icon: Icons.play_arrow_rounded, onTap: () => openDetails(context, item)),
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
  Widget build(BuildContext context) => const Block(height: heroHeight, radius: 0);
}
