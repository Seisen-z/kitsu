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

/// Width of the TV side menu while the remote is on the page beside it.
const tvMenuWidth = 84.0;

/// The TV side menu: a strip of icons that opens to show names while the remote is on it.
class TvSideNav extends StatelessWidget {
  const TvSideNav({
    super.key,
    required this.items,
    required this.index,
    required this.open,
    required this.nodes,
    required this.onSelect,
    required this.onSearch,
    required this.onNotifications,
    this.badges = const {},
    this.unreadNotifications = 0,
  });

  final List<NavItem> items;
  final int index;
  final bool open;

  /// One per page, so the menu can put the remote on the page you are in.
  final List<FocusNode> nodes;
  final ValueChanged<int> onSelect;
  final VoidCallback onSearch;
  final VoidCallback onNotifications;
  final Map<int, int> badges;
  final int unreadNotifications;

  @override
  Widget build(BuildContext context) => AnimatedContainer(
        duration: const Duration(milliseconds: 160),
        curve: Curves.easeOut,
        width: open ? 232 : tvMenuWidth,
        decoration: const BoxDecoration(
          color: Color(0xFF0A0A0A),
          border: Border(right: BorderSide(color: Color(0x18FFFFFF))),
        ),
        clipBehavior: Clip.hardEdge,
        child: OverflowBox(
          alignment: Alignment.centerLeft,
          minWidth: 232,
          maxWidth: 232,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(16, 24, 16, 20),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Padding(
                  padding: const EdgeInsets.only(left: 17),
                  child: Text(open ? 'Kitsu' : 'K', style: const TextStyle(fontSize: 24, fontWeight: FontWeight.w800, color: accent, letterSpacing: -0.5)),
                ),
                const SizedBox(height: 22),
                _TvNavButton(icon: Icons.search_rounded, label: 'Search', width: _width, onTap: onSearch),
                for (var i = 0; i < items.length; i++)
                  _TvNavButton(
                    icon: i == index ? items[i].selectedIcon : items[i].icon,
                    label: items[i].label,
                    width: _width,
                    selected: i == index,
                    node: nodes[i],
                    badge: badges[i] ?? 0,
                    onTap: () => onSelect(i),
                  ),
                const Spacer(),
                _TvNavButton(icon: Icons.notifications_none_rounded, label: 'Notifications', width: _width, badge: unreadNotifications, onTap: onNotifications),
              ],
            ),
          ),
        ),
      );

  double get _width => open ? 200 : tvMenuWidth - 32;
}

class _TvNavButton extends StatelessWidget {
  const _TvNavButton({required this.icon, required this.label, required this.width, required this.onTap, this.selected = false, this.node, this.badge = 0});

  final IconData icon;
  final String label;
  final double width;
  final bool selected;
  final FocusNode? node;
  final VoidCallback onTap;
  final int badge;

  @override
  Widget build(BuildContext context) {
    final color = selected ? Colors.white : muted;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Tappable(
        focusNode: node,
        onTap: onTap,
        child: Semantics(
          button: true,
          selected: selected,
          label: label,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 160),
            curve: Curves.easeOut,
            width: width,
            height: 48,
            clipBehavior: Clip.hardEdge,
            decoration: BoxDecoration(color: selected ? const Color(0x33E8203C) : null, borderRadius: BorderRadius.circular(12)),
            child: OverflowBox(
              alignment: Alignment.centerLeft,
              minWidth: 200,
              maxWidth: 200,
              child: Row(children: [
                SizedBox(
                  width: tvMenuWidth - 32,
                  child: Stack(alignment: Alignment.center, children: [
                    Icon(icon, size: 24, color: selected ? accent : color),
                    if (badge > 0) Positioned(right: 6, top: 5, child: _count()),
                  ]),
                ),
                const SizedBox(width: 6),
                Text(label, style: TextStyle(fontSize: 16, fontWeight: selected ? FontWeight.w700 : FontWeight.w500, color: color)),
              ]),
            ),
          ),
        ),
      ),
    );
  }

  Widget _count() => Container(
        constraints: const BoxConstraints(minWidth: 16, minHeight: 16),
        padding: const EdgeInsets.symmetric(horizontal: 4),
        alignment: Alignment.center,
        decoration: BoxDecoration(color: accent, borderRadius: BorderRadius.circular(999)),
        child: Text(badge > 99 ? '99+' : '$badge', style: const TextStyle(color: Colors.white, fontSize: 10, fontWeight: FontWeight.w700, height: 1)),
      );
}
