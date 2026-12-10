import 'package:flutter/material.dart';

import 'format.dart';

/// The single entry point for playing something. Every Play button and episode
/// row calls this, so the player can be added here later without touching screens.
/// [episode] is the core's episode number (for movies, 1).
void playEpisode(BuildContext context, Json anime, int episode) {
  final messenger = ScaffoldMessenger.of(context);
  messenger
    ..hideCurrentSnackBar()
    ..showSnackBar(const SnackBar(content: Text('Playback is coming next')));
}
