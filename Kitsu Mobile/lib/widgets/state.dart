import 'package:flutter/material.dart';

import '../core.dart';
import '../theme.dart';
import '../tv.dart';
import 'ui.dart';

/// Flat placeholder block used while loading. No spinners outside buttons.
class Block extends StatelessWidget {
  const Block({super.key, this.width, required this.height, this.radius = 10});

  final double? width;
  final double height;
  final double radius;

  @override
  Widget build(BuildContext context) => Container(
        width: width,
        height: height,
        decoration: BoxDecoration(color: field, borderRadius: BorderRadius.circular(radius)),
      );
}

/// One friendly line and a Try again button.
class ErrorView extends StatelessWidget {
  const ErrorView({super.key, required this.error, this.onRetry});

  final Object error;
  final VoidCallback? onRetry;

  @override
  Widget build(BuildContext context) => Center(
        child: Padding(
          padding: const EdgeInsets.all(32),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Image.asset('assets/mascot/sad.png', height: 120),
              const SizedBox(height: 14),
              Text(friendly(error), textAlign: TextAlign.center, style: const TextStyle(color: muted, fontSize: 15, height: 1.4)),
              if (onRetry != null) ...[
                const SizedBox(height: 16),
                if (isTv) PrimaryButton(label: 'Try again', icon: Icons.refresh_rounded, autofocus: !tvMenuFocused, onTap: onRetry) else OutlinedButton(
                  onPressed: onRetry,
                  style: OutlinedButton.styleFrom(
                    foregroundColor: Colors.white,
                    side: const BorderSide(color: Color(0x4DFFFFFF)),
                    minimumSize: const Size(0, 44),
                    shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
                  ),
                  child: const Text('Try again'),
                ),
              ],
            ],
          ),
        ),
      );
}

/// Loads data once, then shows the placeholder, the error, or the content.
class Loader extends StatelessWidget {
  const Loader({super.key, required this.future, required this.builder, required this.placeholder, this.onRetry});

  final Future<dynamic> future;
  final Widget Function(dynamic data) builder;
  final Widget placeholder;
  final VoidCallback? onRetry;

  @override
  Widget build(BuildContext context) => FutureBuilder(
        future: future,
        builder: (context, s) {
          final Widget child;
          if (s.hasError) {
            child = ErrorView(key: const ValueKey('error'), error: s.error!, onRetry: onRetry);
          } else if (s.connectionState != ConnectionState.done) {
            child = KeyedSubtree(key: const ValueKey('loading'), child: placeholder);
          } else {
            child = KeyedSubtree(key: const ValueKey('data'), child: builder(s.data));
          }
          return AnimatedSwitcher(duration: snap, child: child);
        },
      );
}
