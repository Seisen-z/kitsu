import 'package:flutter/material.dart';

import '../theme.dart';
import 'ui.dart';

class NavItem {
  const NavItem(this.label, this.icon, this.selectedIcon);

  final String label;
  final IconData icon;
  final IconData selectedIcon;
}

/// How long the highlight takes to glide to the next tab. Eases in and out, no bounce.
const _glide = Duration(milliseconds: 320);
const _glideCurve = Curves.easeInOutCubic;

/// Floating capsule bar. One darker capsule slides under the selected tab, whose icon and label turn red.
class FloatingNav extends StatelessWidget {
  const FloatingNav({super.key, required this.items, required this.index, required this.onSelect, this.badges = const {}});

  final List<NavItem> items;
  final int index;
  final ValueChanged<int> onSelect;
  final Map<int, int> badges;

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
          child: LayoutBuilder(
            builder: (context, box) {
              final width = box.maxWidth / items.length;
              return Stack(
                children: [
                  AnimatedPositioned(
                    duration: _glide,
                    curve: _glideCurve,
                    left: width * index,
                    top: 0,
                    bottom: 0,
                    width: width,
                    child: DecoratedBox(decoration: BoxDecoration(color: const Color(0xFF0A0A0A), borderRadius: BorderRadius.circular(28))),
                  ),
                  Row(
                    children: [
                      for (var i = 0; i < items.length; i++)
                        Expanded(child: _Tab(item: items[i], selected: i == index, badge: badges[i] ?? 0, onTap: () => onSelect(i))),
                    ],
                  ),
                ],
              );
            },
          ),
        ),
      );
}

class _Tab extends StatelessWidget {
  const _Tab({required this.item, required this.selected, required this.badge, required this.onTap});

  final NavItem item;
  final bool selected;
  final int badge;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final color = selected ? accent : muted;
    return Tappable(
      onTap: onTap,
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          Stack(
            clipBehavior: Clip.none,
            children: [
              TweenAnimationBuilder<Color?>(
                tween: ColorTween(end: color),
                duration: _glide,
                curve: _glideCurve,
                builder: (_, c, _) => Icon(selected ? item.selectedIcon : item.icon, size: 24, color: c),
              ),
              if (badge > 0)
                Positioned(
                  right: -8,
                  top: -4,
                  child: Container(
                    constraints: const BoxConstraints(minWidth: 16, minHeight: 16),
                    padding: const EdgeInsets.symmetric(horizontal: 4),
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
          const SizedBox(height: 2),
          AnimatedDefaultTextStyle(
            duration: _glide,
            curve: _glideCurve,
            style: TextStyle(fontSize: 12, fontWeight: selected ? FontWeight.w600 : FontWeight.w500, color: color),
            child: Text(item.label),
          ),
        ],
      ),
    );
  }
}
