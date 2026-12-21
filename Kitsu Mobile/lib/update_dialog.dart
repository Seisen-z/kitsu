import 'package:flutter/material.dart';

import 'theme.dart';
import 'updates.dart';

/// Downloads the update and opens the installer, with progress on screen and in the notification shade.
Future<void> runInAppUpdate(BuildContext context, UpdateInfo info) async {
  var received = 0;
  var total = 0;
  String? error;
  var dialogOpen = true;
  StateSetter? setDialog;

  void refreshDialog() {
    if (dialogOpen && setDialog != null) setDialog!(() {});
  }

  final download = downloadAndInstallUpdate(
    info,
    onProgress: (r, t) {
      received = r;
      total = t;
      refreshDialog();
    },
  ).then((_) {
    if (dialogOpen && context.mounted) Navigator.of(context, rootNavigator: true).pop();
  }).catchError((Object e) {
    error = e.toString();
    refreshDialog();
  });

  await showDialog<void>(
    context: context,
    barrierDismissible: true,
    builder: (c) => StatefulBuilder(
      builder: (c, setStateDialog) {
        setDialog = setStateDialog;
        final pct = total > 0 ? (received / total).clamp(0.0, 1.0) : null;
        final gotMb = (received / (1024 * 1024)).toStringAsFixed(1);
        final label = error != null
            ? 'Could not download update.\n$error'
            : total > 0
                ? '${(pct! * 100).round()}%  ·  $gotMb / ${(total / (1024 * 1024)).toStringAsFixed(1)} MB'
                : '$gotMb MB downloaded';
        return AlertDialog(
          backgroundColor: surface,
          title: Text(error != null ? 'Update failed' : 'Updating Kitsu ${info.version}'),
          content: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (error == null) ...[
                LinearProgressIndicator(value: pct, color: accent, backgroundColor: const Color(0x26FFFFFF)),
                const SizedBox(height: 12),
              ],
              Text(label, style: const TextStyle(color: muted)),
              if (error == null) ...[
                const SizedBox(height: 6),
                const Text('You can hide this and watch progress in your notifications.', style: TextStyle(color: muted, fontSize: 12)),
              ],
            ],
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(c),
              child: Text(error != null ? 'Close' : 'Hide'),
            ),
          ],
        );
      },
    ),
  );
  dialogOpen = false;
  setDialog = null;
  await download;
}
