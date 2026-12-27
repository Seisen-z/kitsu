import 'package:flutter_test/flutter_test.dart';
import 'package:kitsu/screens/player.dart';

typedef _T = (String? language, String? title);

void main() {
  _T? best(List<_T> list, String language) => bestInLanguage(list, language, (t) => t.$1, (t) => t.$2);

  test('every way of writing a language gives one code', () {
    for (final (raw, code) in [('jpn', 'ja'), ('ja-JP', 'ja'), ('Japanese', 'ja'), ('spa', 'es'), ('ger', 'de'), ('deu', 'de'), ('por', 'pt'), ('pob', 'pt'), ('zho', 'zh'), ('tur', 'tr'), ('en_US', 'en'), ('und', ''), (null, '')]) {
      expect(langCode(raw), code, reason: '$raw');
    }
    // Estonian is not Spanish, although both start with "es".
    expect(langCode('est'), 'est');
  });

  test('full subtitles win over signs, forced and hearing-impaired ones', () {
    const signs = ('eng', 'Signs & Songs'), sdh = ('eng', 'SDH'), full = ('eng', 'Dialogue'), forced = ('hin', 'Latin (Forced)');
    expect(best([forced, signs, sdh, full], 'en'), full);
    expect(best([forced, signs, sdh], 'en'), sdh);
    expect(best([forced, signs], 'en'), signs);
    expect(best([full], 'es'), null);
  });

  test('a track that only names its language is found, and the first of equals is kept', () {
    expect(best([(null, 'Japanese 5.1'), (null, 'English 5.1')], 'en'), (null, 'English 5.1'));
    expect(best([('hin', null), ('eng', null), ('en', 'Stereo')], 'en'), ('eng', null));
  });

  test('the first country decides the language, and web addresses are not names', () {
    expect(languageOfCountry('United States, Canada, Spain'), 'en');
    expect(languageOfCountry('India'), 'hi');
    expect(languageOfCountry('South Korea, United States'), 'ko');
    expect(languageOfCountry(null), null);
    expect(trackTitle('VegaMoviez.TV'), '');
    expect(trackTitle('Dolby 5.1'), 'Dolby 5.1');
  });

  test('Japanese and Korean titles keep their own sound, the rest is English', () {
    String first(String? country, {bool anime = false}) => soundOrder(country, anime: anime).first;
    expect(first(null, anime: true), 'ja');
    expect(first('Japan'), 'ja');
    expect(first('South Korea'), 'ko');
    expect(first('United States, South Korea'), 'en');
    expect(first('Spain'), 'en');
    expect(first(null), 'en');
  });

  test('a Korean title with dubbed sound only is noticed, and likelier sources go first', () {
    bool dubbed(List<_T> l, String? country) => dubbedOnly(l, country, (t) => t.$1, (t) => t.$2);
    expect(dubbed([('hin', null), ('eng', null)], 'South Korea'), true);
    expect(dubbed([('hin', null), ('kor', null)], 'South Korea'), false);
    expect(dubbed([(null, null)], 'South Korea'), false);
    expect(dubbed([('hin', null), ('eng', null)], 'United States'), false);
    expect(dubbed([('hin', null), ('eng', null)], null), false);
    const list = [{'label': 'Auto · Source: KissKH'}, {'label': '1080p · Audio: English, Hindi'}, {'label': '1080p'}, {'label': '720p · Audio: Multi'}, {'label': '480p · Audio: Hindi, Korean'}];
    List<int> order(String language) => [for (final r in soundFirst(list, language)) list.indexWhere((l) => l['label'] == r['label'])];
    expect(order('ko'), [2, 3, 4, 1, 0]);
    expect(order('en'), [1, 2, 3, 4, 0]);
  });

  test('only English subtitles are listed, or those that do not say', () {
    List<_T> english(List<_T> l) => onlyIn(l, const {'en'}, (t) => t.$1, (t) => t.$2);
    expect(english([('spa', null), ('eng', null), ('eng', 'SDH')]), [('eng', null), ('eng', 'SDH')]);
    expect(english([('spa', null), (null, null)]), [(null, null)]);
    expect(english([('spa', null), (null, 'French')]), isEmpty);
  });
}
