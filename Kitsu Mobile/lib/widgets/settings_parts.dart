import 'package:flutter/material.dart';

import '../theme.dart';
import '../tv.dart';
import 'ui.dart';

/// A titled group of rows on a rounded surface.
class SettingsSection extends StatelessWidget {
  const SettingsSection({super.key, required this.title, required this.rows});

  final String title;
  final List<Widget> rows;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(top: 28),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Padding(padding: const EdgeInsets.only(bottom: 10), child: Text(title, style: sectionStyle)),
            Container(
              decoration: BoxDecoration(color: surface, borderRadius: BorderRadius.circular(14), border: Border.all(color: divider)),
              clipBehavior: Clip.antiAlias,
              child: Column(
                children: [
                  for (var i = 0; i < rows.length; i++) ...[
                    if (i > 0) const Divider(height: 1, color: divider),
                    rows[i],
                  ],
                ],
              ),
            ),
          ],
        ),
      );
}

/// Title, hint, and one control on the right.
class SettingRow extends StatelessWidget {
  const SettingRow({super.key, required this.title, this.hint, this.trailing, this.onTap});

  final String title;
  final String? hint;
  final Widget? trailing;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    // With a remote the whole row is one target, so it is easy to see and to reach.
    final control = trailing;
    final act = onTap ??
        (!isTv
            ? null
            : control is KitsuSwitch
                ? () => control.onChanged(!control.on)
                : control is RowButton
                    ? control.onTap
                    : null);
    final row = Container(
      constraints: const BoxConstraints(minHeight: 68),
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(title, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600)),
                if (hint != null) Padding(padding: const EdgeInsets.only(top: 2), child: Text(hint!, style: const TextStyle(fontSize: 14, color: muted, height: 1.35))),
              ],
            ),
          ),
          if (control != null) ...[const SizedBox(width: 12), isTv ? ExcludeFocus(child: control) : control],
        ],
      ),
    );
    return act == null ? row : Tappable(onTap: act, child: row);
  }
}

/// On/off switch in the app's colors: red when on, flat grey when off.
class KitsuSwitch extends StatelessWidget {
  const KitsuSwitch({super.key, required this.on, required this.onChanged});

  final bool on;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) => Tappable(
        focusRadius: 8,
        onTap: () => onChanged(!on),
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 160),
          curve: Curves.easeOut,
          width: 48,
          height: 28,
          padding: const EdgeInsets.all(4),
          alignment: on ? Alignment.centerRight : Alignment.centerLeft,
          decoration: BoxDecoration(color: on ? accent : const Color(0xFF3A3A3A), borderRadius: BorderRadius.circular(8)),
          child: Container(width: 20, height: 20, decoration: BoxDecoration(color: Colors.white, borderRadius: BorderRadius.circular(5))),
        ),
      );
}

/// Small outlined action button for a row.
class RowButton extends StatelessWidget {
  const RowButton({super.key, required this.label, required this.onTap});

  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => OutlinedButton(
        onPressed: onTap,
        style: OutlinedButton.styleFrom(
          foregroundColor: Colors.white,
          side: const BorderSide(color: Color(0x4DFFFFFF)),
          minimumSize: const Size(0, 44),
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
        ),
        child: Text(label),
      );
}
