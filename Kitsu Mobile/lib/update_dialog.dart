import 'dart:async';

import 'package:flutter/material.dart';

import 'theme.dart';
import 'updates.dart';

/// The update window, the same as on the PC: it downloads, installs, and Kitsu opens again by itself.
Future<void> runInAppUpdate(BuildContext context, UpdateInfo info) =>
    showDialog<void>(context: context, barrierDismissible: false, builder: (_) => UpdateWindow(info: info));

class UpdateWindow extends StatefulWidget {
  const UpdateWindow({super.key, required this.info, this.autoStart = true});

  final UpdateInfo info;
  final bool autoStart;

  @override
  State<UpdateWindow> createState() => _UpdateWindowState();
}

class _UpdateWindowState extends State<UpdateWindow> {
  static const _cols = 24, _rows = 6;

  /// The blocks fill in a scattered order.
  static final _order = () {
    final list = [for (var i = 0; i < _cols * _rows; i++) i];
    var seed = 7;
    for (var i = list.length - 1; i > 0; i--) {
      seed = (seed * 1103515245 + 12345) & 0x7fffffff;
      final j = seed % (i + 1);
      final t = list[i];
      list[i] = list[j];
      list[j] = t;
    }
    return list;
  }();

  UpdateCancel _cancel = UpdateCancel();
  int _received = 0, _total = 0, _shown = -1;
  bool _installing = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    if (widget.autoStart) unawaited(_run());
  }

  @override
  void dispose() {
    _cancel.cancelled = true;
    super.dispose();
  }

  int get _percent => _total > 0 ? (_received * 100 ~/ _total).clamp(0, 100) : 0;

  Future<void> _run() async {
    final cancel = _cancel = UpdateCancel();
    setState(() { _received = _total = 0; _shown = -1; _installing = false; _error = null; });
    try {
      final file = await downloadUpdate(widget.info, cancel: cancel, onProgress: (r, t) {
        _received = r;
        _total = t;
        // Thousands of small pieces arrive. Only a change that can be seen is drawn.
        final step = r ~/ (512 * 1024);
        if (mounted && step != _shown) setState(() => _shown = step);
      });
      if (file == null || !mounted) return;
      setState(() => _installing = true);
      await installUpdate(file, (why) {
        if (mounted) setState(() { _installing = false; _error = why ?? 'The update was not installed.'; });
      });
    } catch (_) {
      if (mounted) setState(() => _error = 'Could not download the update. Check your internet and try again.');
    }
  }

  @override
  Widget build(BuildContext context) {
    final lit = (_percent / 100 * _order.length).round();
    final on = _order.take(lit).toSet();
    String mb(int n) => (n / 1048576).toStringAsFixed(1);
    final note = _error ?? (_installing ? 'Download complete. If Android asks, choose Install.' : "Downloading the update. Kitsu will restart when it's done.");
    return PopScope(
      canPop: _error != null,
      child: Dialog(
        backgroundColor: surface,
        insetPadding: const EdgeInsets.all(24),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 480),
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(24),
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(_error == null ? 'Updating Kitsu to ${widget.info.version}' : 'Update failed', style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w600)),
              const SizedBox(height: 4),
              Text(note, style: const TextStyle(color: muted, fontSize: 14)),
              if (_error == null) ...[
                const SizedBox(height: 20),
                for (var r = 0; r < _rows; r++)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 3),
                    child: Row(children: [
                      for (var c = 0; c < _cols; c++)
                        Expanded(
                          child: AspectRatio(
                            aspectRatio: 1,
                            child: Container(
                              margin: const EdgeInsets.only(right: 3),
                              decoration: BoxDecoration(color: on.contains(r * _cols + c) ? accent : const Color(0x1FFFFFFF), borderRadius: BorderRadius.circular(3)),
                            ),
                          ),
                        ),
                    ]),
                  ),
                const SizedBox(height: 12),
                Row(children: [
                  Text('$_percent%', style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w700)),
                  const Spacer(),
                  Text(_total > 0 ? '${mb(_received)} of ${mb(_total)} MB' : '${mb(_received)} MB', style: const TextStyle(color: muted, fontSize: 14)),
                ]),
              ],
              if (!_installing)
                Padding(
                  padding: const EdgeInsets.only(top: 12),
                  child: Row(mainAxisAlignment: MainAxisAlignment.end, children: [
                    TextButton(onPressed: () => Navigator.pop(context), child: Text(_error != null ? 'Close' : 'Cancel')),
                    if (_error != null) TextButton(autofocus: true, onPressed: _run, child: const Text('Try again')),
                  ]),
                ),
            ]),
          ),
        ),
      ),
    );
  }
}
