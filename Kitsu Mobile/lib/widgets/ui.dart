import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core.dart';
import '../theme.dart';
import '../tv.dart';

/// Wraps anything tappable with press feedback (scale 0.97). On a TV it takes the remote's focus and shows it.
class Tappable extends StatefulWidget {
  const Tappable({
    super.key,
    required this.onTap,
    required this.child,
    this.autofocus = false,
    this.focusNode,
    this.focusRadius = 12,
    this.focusScale = 1,
    this.onHold,
    this.onKey,
  });

  final VoidCallback? onTap;
  final Widget child;
  final bool autofocus;
  final FocusNode? focusNode;
  final double focusRadius;

  /// How much it grows while focused, for cards.
  final double focusScale;

  /// Runs when OK is held down on a remote, or the menu button is pressed.
  final VoidCallback? onHold;

  /// Sees the remote's buttons first, for items that use left and right themselves.
  final KeyEventResult Function(KeyEvent event)? onKey;

  @override
  State<Tappable> createState() => _TappableState();
}

class _TappableState extends State<Tappable> {
  bool down = false;
  bool focused = false;

  /// OK went down here and has not been used yet. Only matters when holding does something else.
  bool _pressed = false;

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    // An item inside this one has the focus.
    if (!node.hasPrimaryFocus) return KeyEventResult.ignored;
    final own = widget.onKey?.call(event) ?? KeyEventResult.ignored;
    if (own != KeyEventResult.ignored) return own;
    final hold = widget.onHold;
    if (hold != null && event is KeyDownEvent && event.logicalKey == LogicalKeyboardKey.contextMenu) {
      hold();
      return KeyEventResult.handled;
    }
    if (!isSelectKey(event.logicalKey)) return KeyEventResult.ignored;
    if (event is KeyDownEvent) {
      if (hold == null) {
        widget.onTap?.call();
      } else {
        _pressed = true;
      }
    } else if (hold != null && _pressed) {
      _pressed = false;
      event is KeyUpEvent ? widget.onTap?.call() : hold();
    }
    return KeyEventResult.handled;
  }

  void _onFocusChange(bool _) {
    final v = _node?.hasPrimaryFocus ?? false;
    if (focused == v || !mounted) return;
    if (!v) _pressed = false;
    setState(() => focused = v);
    if (v && isTv) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && focused) revealOnTv(context);
      });
    }
  }

  FocusNode? _own;
  FocusNode? get _node => widget.focusNode ?? _own;

  @override
  void initState() {
    super.initState();
    if (widget.focusNode == null) _own = FocusNode();
  }

  @override
  void dispose() {
    _own?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final enabled = widget.onTap != null;
    final show = focused && enabled;
    Widget content = AnimatedScale(
      scale: down ? 0.97 : (show ? widget.focusScale : 1),
      duration: const Duration(milliseconds: 120),
      curve: Curves.easeOut,
      child: DecoratedBox(
        position: DecorationPosition.foreground,
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(widget.focusRadius),
          border: show ? Border.all(color: Colors.white, width: 3) : null,
        ),
        child: DecoratedBox(
          decoration: BoxDecoration(color: show ? const Color(0x1FFFFFFF) : null, borderRadius: BorderRadius.circular(widget.focusRadius)),
          child: widget.child,
        ),
      ),
    );
    // Always in the tree, so an item keeps its place when it becomes usable.
    content = Focus(
      focusNode: _node,
      // Under a dialog or another page it waits its turn, so a page that finishes loading late does not take the
      // remote away from what is on top.
      autofocus: widget.autofocus && enabled && isTv && (ModalRoute.isCurrentOf(context) ?? true),
      canRequestFocus: enabled,
      onFocusChange: _onFocusChange,
      onKeyEvent: _onKey,
      child: content,
    );
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: widget.onTap,
      onTapDown: (_) => setState(() => down = true),
      onTapUp: (_) => setState(() => down = false),
      onTapCancel: () => setState(() => down = false),
      child: content,
    );
  }
}

/// The back arrow at the top of a page. A remote has its own Back button, so TVs leave it out.
class BackArrow extends StatelessWidget {
  const BackArrow({super.key});

  @override
  Widget build(BuildContext context) => isTv
      ? const SizedBox(width: 12, height: 48)
      : Tappable(onTap: () => Navigator.of(context).maybePop(), child: const Padding(padding: EdgeInsets.all(12), child: Icon(Icons.arrow_back_rounded)));
}

/// The small copy of a picture that its host offers, or null when there is none (AniList banners, episode stills).
String? previewOf(String? url) {
  if (url == null) return null;
  final small = url
      .replaceFirst(RegExp(r'/anime/cover/(large|medium)/'), '/anime/cover/small/')
      .replaceFirstMapped(RegExp(r'(images\.metahub\.space/(poster|background))/(large|medium)/'), (m) => '${m[1]}/small/');
  return small == url ? null : small;
}

/// Remote art that shows a blurred small copy until the full picture has arrived, then fades it in. Falls back to
/// a flat block when missing or broken.
class Art extends StatefulWidget {
  const Art(this.url, {super.key, this.alignment = Alignment.center, this.fallback, this.preview, this.cacheWidth});

  final String? url;
  /// Shown when `url` is missing or fails, such as the show's banner behind an episode thumbnail.
  final String? fallback;
  /// Another picture of the same title, for the blurred stand-in when `url` has no small copy.
  final String? preview;
  final Alignment alignment;
  /// Caps decoded bitmap width in GPU memory so long category pages stay fast on phones and low-RAM TVs.
  final int? cacheWidth;

  @override
  State<Art> createState() => _ArtState();
}

class _ArtState extends State<Art> {
  /// The address whose full picture has finished fading in, so the stand-in under it can go.
  String? done;

  Widget missing() => widget.fallback == null
      ? const ColoredBox(color: field)
      : Art(widget.fallback, alignment: widget.alignment, preview: widget.preview, cacheWidth: widget.cacheWidth);

  @override
  Widget build(BuildContext context) {
    final url = widget.url;
    if (url == null) return missing();
    final small = previewOf(url) ?? previewOf(widget.preview) ?? previewOf(widget.fallback);
    return Image.network(
      cachedImage(url),
      fit: BoxFit.cover,
      alignment: widget.alignment,
      cacheWidth: widget.cacheWidth,
      filterQuality: FilterQuality.medium,
      frameBuilder: (_, child, frame, sync) {
        if (sync) return child;
        return Stack(
          fit: StackFit.passthrough,
          children: [
            // Decoded very small and stretched, which is what blurs it.
            if (small != null && done != url)
              Positioned.fill(
                child: Image.network(
                  cachedImage(small),
                  fit: BoxFit.cover,
                  alignment: widget.alignment,
                  cacheWidth: 32,
                  filterQuality: FilterQuality.medium,
                  errorBuilder: (_, _, _) => const SizedBox.shrink(),
                ),
              ),
            AnimatedOpacity(
              opacity: frame == null ? 0 : 1,
              duration: snap,
              curve: Curves.easeOut,
              onEnd: () {
                if (mounted && frame != null) setState(() => done = url);
              },
              child: child,
            ),
          ],
        );
      },
      errorBuilder: (_, _, _) => missing(),
    );
  }
}

/// Primary red button, 48 high, radius 12.
class PrimaryButton extends StatelessWidget {
  const PrimaryButton({super.key, required this.label, required this.icon, required this.onTap, this.expand = false, this.autofocus = false, this.focusNode, this.onKey, this.quiet = false});

  final String label;
  final IconData icon;
  final VoidCallback? onTap;
  final FocusNode? focusNode;
  final bool expand;
  final bool autofocus;
  final KeyEventResult Function(KeyEvent event)? onKey;

  /// Grey instead of red, for the second choice beside a red button.
  final bool quiet;

  @override
  Widget build(BuildContext context) => Tappable(
        onTap: onTap,
        autofocus: autofocus,
        focusNode: focusNode,
        onKey: onKey,
        child: Opacity(
          opacity: onTap == null ? 0.4 : 1,
          child: Container(
            height: 48,
            padding: const EdgeInsets.symmetric(horizontal: 20),
            decoration: BoxDecoration(color: quiet ? const Color(0xFF333333) : accent, borderRadius: BorderRadius.circular(12)),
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
