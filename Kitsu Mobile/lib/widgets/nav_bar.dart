import 'package:flutter/material.dart';

import '../theme.dart';
import 'ui.dart';

class NavItem {
  const NavItem(this.label, this.icon, this.selectedIcon);

  final String label;
  final IconData icon;
  final IconData selectedIcon;
}

/// Floating capsule bar. The selected tab sits in a darker capsule with a red icon and label.
class FloatingNav extends StatelessWidget {
  const FloatingNav({super.key, required this.items, required this.index, required this.onSelect});

  final List<NavItem> items;
  final int index;
  final ValueChanged<int> onSelect;

  @override
  Widget build(BuildContext context) => Padding(
        padding: EdgeInsets.fromLTRB(16, 0, 16, 12 + MediaQuery.paddingOf(context).bottom),
        child: Container(
          height: 68,
          padding: const EdgeInsets.all(6),
          decoration: BoxDecoration(
            color: const Color(0xF21C1C1C),
            borderRadius: BorderRadius.circular(34),
            border: Border.all(color: const Color(0x14FFFFFF)),
          ),
          child: Row(
            children: [
              for (var i = 0; i < items.length; i++)
                Expanded(child: _Tab(item: items[i], selected: i == index, onTap: () => onSelect(i))),
            ],
          ),
        ),
      );
}

class _Tab extends StatelessWidget {
  const _Tab({required this.item, required this.selected, required this.onTap});

  final NavItem item;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final color = selected ? accent : muted;
    return Tappable(
      onTap: onTap,
      child: AnimatedContainer(
        duration: snap,
        curve: Curves.easeOut,
        decoration: BoxDecoration(color: selected ? const Color(0xFF0A0A0A) : Colors.transparent, borderRadius: BorderRadius.circular(28)),
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Icon(selected ? item.selectedIcon : item.icon, size: 24, color: color),
            const SizedBox(height: 2),
            AnimatedDefaultTextStyle(
              duration: snap,
              style: TextStyle(fontSize: 12, fontWeight: selected ? FontWeight.w600 : FontWeight.w500, color: color),
              child: Text(item.label),
            ),
          ],
        ),
      ),
    );
  }
}
