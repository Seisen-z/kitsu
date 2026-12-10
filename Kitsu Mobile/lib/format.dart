/// Small display helpers for the summaries the core returns.
typedef Json = Map<String, dynamic>;

/// Cinema ids start here; the core serves them from a different catalog.
bool isCinema(Json a) => (a['id'] as int) >= 2000000000;

bool isMovie(Json a) => a['format'] == 'MOVIE' && isCinema(a);

String? scoreText(Json a) {
  final s = a['score'];
  return s is num ? (s / 10).toStringAsFixed(1) : null;
}

String _title(String s) => s.isEmpty ? s : s[0].toUpperCase() + s.substring(1).toLowerCase();

String? formatText(Json a) {
  final f = a['format'] as String?;
  if (f == null) return null;
  if (f == 'TV') return 'TV';
  if (f == 'OVA' || f == 'ONA' || f == 'TV_SHORT') return f.replaceAll('_', ' ');
  return _title(f.replaceAll('_', ' '));
}

String? statusText(Json a) {
  final s = a['status'] as String?;
  return s == null ? null : _title(s.replaceAll('_', ' '));
}

/// Meta pieces in display order, skipping the ones the item does not have.
List<String> metaParts(Json a, {bool episodes = true}) => [
      ?formatText(a),
      if (a['year'] != null) '${a['year']}',
      if (scoreText(a) case final s?) 'Score $s',
      if (episodes && !isMovie(a) && a['episodes'] != null) '${a['episodes']} episodes',
    ];

/// Episode label. Series episodes arrive as season * 1000 + episode.
String episodeLabel(int number, {required bool cinema}) =>
    cinema && number >= 1000 ? 'S${number ~/ 1000} E${number % 1000}' : 'Episode $number';

String sizeLabel(num bytes) {
  const units = ['B', 'KB', 'MB', 'GB'];
  var v = bytes.toDouble();
  var i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return '${v.toStringAsFixed(i == 0 ? 0 : 1)} ${units[i]}';
}
