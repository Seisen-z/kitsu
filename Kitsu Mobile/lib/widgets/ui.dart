import 'package:flutter/material.dart';

import '../core.dart';
import '../theme.dart';

/// Wraps anything tappable with the press feedback from DESIGN.md (scale 0.97).
class Tappable extends StatefulWidget {
  const Tappable({super.key, required this.onTap, required this.child});

  final VoidCallback? onTap;
  final Widget child;

  @override
  State<Tappable> createState() => _TappableState();
}

class _TappableState extends State<Tappable> {
  bool down = false;

  @override
  Widget build(BuildContext context) => GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: widget.onTap,
        onTapDown: (_) => setState(() => down = true),
        onTapUp: (_) => setState(() => down = false),
        onTapCancel: () => setState(() => down = false),
        child: AnimatedScale(
          scale: down ? 0.97 : 1,
          duration: const Duration(milliseconds: 120),
          curve: Curves.easeOut,
          child: widget.child,
        ),
      );
}

/// Remote art that fades in, and falls back to a flat block when missing or broken.
class Art extends StatelessWidget {
  const Art(this.url, {super.key, this.alignment = Alignment.center, this.fallback});

  final String? url;
  /// Shown when `url` is missing or fails, such as the show's banner behind an episode thumbnail.
  final String? fallback;
  final Alignment alignment;

  @override
  Widget build(BuildContext context) {
    if (url == null) return fallback == null ? const ColoredBox(color: field) : Art(fallback, alignment: alignment);
    return Image.network(
      cachedImage(url!),
      fit: BoxFit.cover,
      alignment: alignment,
      filterQuality: FilterQuality.medium,
      frameBuilder: (_, child, frame, sync) => sync
          ? child
          : AnimatedOpacity(opacity: frame == null ? 0 : 1, duration: snap, curve: Curves.easeOut, child: child),
      errorBuilder: (_, _, _) => fallback == null ? const ColoredBox(color: field) : Art(fallback, alignment: alignment),
    );
  }
}

/// Primary red button, 48 high, radius 12.
class PrimaryButton extends StatelessWidget {
  const PrimaryButton({super.key, required this.label, required this.icon, required this.onTap, this.expand = false});

  final String label;
  final IconData icon;
  final VoidCallback? onTap;
  final bool expand;

  @override
  Widget build(BuildContext context) => Tappable(
        onTap: onTap,
        child: Opacity(
          opacity: onTap == null ? 0.4 : 1,
          child: Container(
            height: 48,
            padding: const EdgeInsets.symmetric(horizontal: 20),
            decoration: BoxDecoration(color: accent, borderRadius: BorderRadius.circular(12)),
            child: Row(
              mainAxisSize: expand ? MainAxisSize.max : MainAxisSize.min,
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Icon(icon, size: 20, color: Colors.white),
                const SizedBox(width: 8),
                Text(label, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600, color: Colors.white)),
              ],
            ),
          ),
        ),
      );
}

/// Small rounded tag for format, year, score.
class Chip2 extends StatelessWidget {
  const Chip2(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
        decoration: BoxDecoration(color: field, borderRadius: BorderRadius.circular(8)),
        child: Text(text, style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w500)),
      );
}

/// Kitsu's own toast: a dark rounded pill floating above the bottom bar, with a small icon. Replaces the stock snack bar.
void showToast(BuildContext context, String text, {bool error = false, IconData? icon, Duration duration = const Duration(seconds: 3)}) {
  final messenger = ScaffoldMessenger.of(context);
  messenger
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(
      behavior: SnackBarBehavior.floating,
      backgroundColor: Colors.transparent,
      elevation: 0,
      padding: EdgeInsets.zero,
      duration: duration,
      margin: EdgeInsets.fromLTRB(pagePad, 0, pagePad, navClearance(context) - 24),
      content: Center(
        child: Container(
          constraints: const BoxConstraints(maxWidth: 420),
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
          decoration: BoxDecoration(
            color: surface,
            borderRadius: BorderRadius.circular(14),
            border: Border.all(color: error ? accent.withValues(alpha: 0.6) : divider),
            boxShadow: const [BoxShadow(color: Color(0x66000000), blurRadius: 16, offset: Offset(0, 4))],
          ),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Icon(icon ?? (error ? Icons.error_outline_rounded : Icons.check_circle_outline_rounded), size: 20, color: error ? accent : Colors.white),
            const SizedBox(width: 10),
            Flexible(child: Text(text, style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w500, color: Colors.white))),
          ]),
        ),
      ),
    ));
}
