import 'package:flutter/material.dart';

import 'tv.dart';

// Palette from design/tokens.json: fox red, charcoal black, white.
const bg = Color(0xFF0E0E0E);
const surface = Color(0xFF171717);
const field = Color(0xFF222222);
const accent = Color(0xFFE8203C);
const muted = Color(0xFFB4B4B4);
const divider = Color(0xFF2A2A2A);

/// Page padding on every screen.
const pagePad = 16.0;

/// Time for every state change and tab switch.
const snap = Duration(milliseconds: 200);

/// Space a scroll area leaves at the bottom so the floating bar never covers content.
double navClearance(BuildContext context) => (isTv ? 36 : 96) + MediaQuery.paddingOf(context).bottom;

const sectionStyle = TextStyle(fontSize: 20, fontWeight: FontWeight.w600, letterSpacing: -0.2);

ThemeData kitsuTheme() => ThemeData(
      brightness: Brightness.dark,
      scaffoldBackgroundColor: bg,
      colorScheme: const ColorScheme.dark(primary: accent, surface: surface),
      splashFactory: NoSplash.splashFactory,
      // Lists, menus and dialog buttons need a clear highlight when they are used with a remote.
      focusColor: isTv ? const Color(0x40FFFFFF) : null,
      bottomSheetTheme: isTv ? const BottomSheetThemeData(constraints: BoxConstraints(maxWidth: 480)) : null,
      textButtonTheme: !isTv
          ? null
          : TextButtonThemeData(
              style: ButtonStyle(
                backgroundColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.focused) ? Colors.white : null),
                foregroundColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.focused) ? Colors.black : Colors.white),
              ),
            ),
      pageTransitionsTheme: const PageTransitionsTheme(builders: {
        TargetPlatform.android: FadeForwardsPageTransitionsBuilder(),
      }),
    );
