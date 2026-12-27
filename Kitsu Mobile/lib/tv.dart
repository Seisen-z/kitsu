import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';

const _deviceChannel = MethodChannel('kitsu/device');

/// True when running on Android TV, Google TV, or Amazon Fire TV.
bool isTv = false;

/// True while the side menu holds the remote's focus, so a page that finishes loading does not pull it away.
bool tvMenuFocused = false;

/// Space kept free at the screen edges on TVs, which may cut a little off the picture.
const tvEdge = EdgeInsets.fromLTRB(32, 20, 32, 20);

/// "TV" or "phone", for wording that names the device.
String get deviceName => isTv ? 'TV' : 'phone';

Future<void> detectTv() async {
  try {
    isTv = (await _deviceChannel.invokeMethod<bool>('isTv')) == true;
  } catch (_) {
    isTv = false;
  }
}

/// The remote's OK button, and the same thing on keyboards and gamepads.
bool isSelectKey(LogicalKeyboardKey k) =>
    k == LogicalKeyboardKey.select ||
    k == LogicalKeyboardKey.enter ||
    k == LogicalKeyboardKey.numpadEnter ||
    k == LogicalKeyboardKey.gameButtonA ||
    k == LogicalKeyboardKey.space;

/// Moves focus without Flutter's own jump scroll. [revealOnTv] glides there instead.
FocusTraversalPolicy tvTraversal() => ReadingOrderTraversalPolicy(
      requestFocusCallback: (node, {alignmentPolicy, alignment, duration, curve}) => node.requestFocus(),
    );

/// Scrolls every list around [context] so the focused item sits near the middle. Near the top of a page the page
/// goes all the way up, so its heading and artwork stay in view.
void revealOnTv(BuildContext context) {
  var at = context;
  while (true) {
    final scrollable = Scrollable.maybeOf(at);
    final object = at.findRenderObject();
    final viewport = RenderAbstractViewport.maybeOf(object);
    if (scrollable == null || object == null || viewport == null) return;
    final position = scrollable.position;
    if (position.hasContentDimensions) {
      var to = viewport.getOffsetToReveal(object, 0.5).offset;
      if (position.axis == Axis.vertical && viewport.getOffsetToReveal(object, 1).offset <= -24) to = 0;
      to = to.clamp(position.minScrollExtent, position.maxScrollExtent);
      if ((to - position.pixels).abs() > 1) {
        position.animateTo(to, duration: const Duration(milliseconds: 180), curve: Curves.easeOut);
      }
    }
    // Then the list this list sits in, such as the page around a shelf.
    at = scrollable.context;
  }
}

/// Lets the remote's up and down buttons scroll a page of plain text, which has nothing to focus.
class TvTextScroll extends StatelessWidget {
  const TvTextScroll({super.key, required this.controller, required this.child});

  final ScrollController controller;
  final Widget child;

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    if (event is KeyUpEvent || !controller.hasClients) return KeyEventResult.ignored;
    final by = event.logicalKey == LogicalKeyboardKey.arrowDown ? 180.0 : event.logicalKey == LogicalKeyboardKey.arrowUp ? -180.0 : 0.0;
    if (by == 0) return KeyEventResult.ignored;
    final p = controller.position;
    controller.animateTo((p.pixels + by).clamp(p.minScrollExtent, p.maxScrollExtent), duration: const Duration(milliseconds: 160), curve: Curves.easeOut);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) => isTv ? Focus(autofocus: true, onKeyEvent: _onKey, child: child) : child;
}
