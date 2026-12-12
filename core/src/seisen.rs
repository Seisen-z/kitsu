//! Seisen: finds releases on Nyaa (nyaa.iss.one, with nyaa.si as a backup).
//! It reads the HTML result page, which both sites share.

use crate::error::{CoreError, ErrorKind, Result};
use crate::model::AnimeSummary;
use crate::source::{Candidate, SourceProvider};

const HOSTS: [&str; 2] = ["https://nyaa.iss.one", "https://nyaa.si"];

/// Loads a Nyaa search page. A trait so tests run without the network.
#[allow(async_fn_in_trait)]
pub trait Pages {
    async fn search_page(&self, query: &str) -> Result<String>;

    /// The same search across every anime category, not only the English-translated one.
    async fn any_category(&self, query: &str) -> Result<String> {
        self.search_page(query).await
    }
}

pub struct HttpPages {
    client: reqwest::Client,
}

impl HttpPages {
    pub fn new() -> Self {
        Self { client: reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build().expect("http client") }
    }
}

impl Default for HttpPages {
    fn default() -> Self {
        Self::new()
    }
}

impl Pages for HttpPages {
    async fn search_page(&self, query: &str) -> Result<String> {
        // c=1_2 is English-translated anime.
        self.fetch("1_2", query).await
    }

    async fn any_category(&self, query: &str) -> Result<String> {
        self.fetch("1_0", query).await
    }
}

impl HttpPages {
    /// One result page, most seeded first.
    async fn fetch(&self, category: &str, query: &str) -> Result<String> {
        let mut last = CoreError::new(ErrorKind::Network, "Could not reach Nyaa");
        for host in HOSTS {
            let sent = self.client.get(format!("{host}/")).query(&[("f", "0"), ("c", category), ("q", query), ("s", "seeders"), ("o", "desc")]).send().await;
            match sent {
                Ok(res) if res.status().is_success() => match res.text().await {
                    Ok(body) if body.contains("magnet:") || body.contains("No results found") => return Ok(body),
                    _ => {}
                },
                Ok(res) => last = CoreError::new(ErrorKind::Network, format!("Nyaa returned status {}", res.status().as_u16())),
                Err(e) => last = CoreError::new(ErrorKind::Network, format!("Could not reach Nyaa: {e}")),
            }
        }
        Err(last)
    }
}

pub struct SeisenProvider<P: Pages = HttpPages> {
    pages: P,
}

impl SeisenProvider<HttpPages> {
    pub fn new() -> Self {
        Self { pages: HttpPages::new() }
    }
}

impl Default for SeisenProvider<HttpPages> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P: Pages> SeisenProvider<P> {
    pub fn with_pages(pages: P) -> Self {
        Self { pages }
    }
}

impl<P: Pages> SourceProvider for SeisenProvider<P> {
    fn name(&self) -> &str {
        "Seisen"
    }

    async fn search(&self, anime: &AnimeSummary, episode: u32) -> Result<Vec<Candidate>> {
        // Release groups name shows by their romaji title.
        let title = anime.title_romaji.as_deref().unwrap_or(&anime.title);
        // A movie or one-off has no episode number in its release names, so it is searched by name alone.
        if anime.format.as_deref() == Some("MOVIE") || anime.episodes == Some(1) {
            let (a, b) = tokio::join!(
                self.pages.search_page(title),
                async { if anime.title == title { None } else { self.pages.search_page(&anime.title).await.ok() } },
            );
            let mut seen = std::collections::HashSet::new();
            let mut out = Vec::new();
            for html in [Some(a?), b].into_iter().flatten() {
                out.extend(parse_page(&html).into_iter().filter(|c| seen.insert(c.magnet.clone())));
            }
            return Ok(out);
        }
        // Three searches: the romaji name, the English name (many groups use it), and whole-season packs.
        let first = format!("{title} {episode:02}");
        let english = english_query(&anime.title, title, episode);
        let packs = format!("{title} batch");
        let (a, b, c) = tokio::join!(
            self.pages.search_page(&first),
            async { match &english { Some(q) => self.pages.search_page(q).await.ok(), None => None } },
            self.pages.search_page(&packs),
        );
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for html in [a.map(Some)?, b, c.ok()].into_iter().flatten() {
            for mut found in parse_page(&html) {
                if !seen.insert(found.magnet.clone()) {
                    continue;
                }
                if covers(&found.label, episode) {
                    // A pack of many episodes. The engine is told which one to play out of it.
                    found.magnet.push_str(&format!("&kep={episode}"));
                    found.subtitles.insert(0, "Batch".to_string());
                    out.push(found);
                } else if has_episode(&found.label, episode) {
                    out.push(found);
                }
            }
        }
        if out.is_empty() {
            out = self.wider(anime, title, episode).await;
        }
        Ok(out)
    }
}

impl<P: Pages> SeisenProvider<P> {
    /// For a show the numbered searches miss: uploads that write `S01E11`, use a shorter name, or sit outside the
    /// English-translated category. Searches by name alone and picks the episode out of the results.
    async fn wider(&self, anime: &AnimeSummary, romaji: &str, episode: u32) -> Vec<Candidate> {
        let (mut season, mut names) = (1, Vec::new());
        for title in [romaji, anime.title.as_str()] {
            let (name, n) = bare_name(title);
            season = season.max(n);
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        // English-translated first. Anything from the other categories is marked as having no subtitles.
        for any in [false, true] {
            let mut seen = std::collections::HashSet::new();
            let mut out = Vec::new();
            for name in &names {
                let page = if any { self.pages.any_category(name).await } else { self.pages.search_page(name).await };
                let Ok(html) = page else { continue };
                for mut found in parse_page(&html) {
                    // The site matches words anywhere, so "Soul Land 2" would also bring up the first "Soul Land".
                    let label = plain(&found.label);
                    let named = names.iter().any(|n| label.contains(&plain(n)));
                    if !named || !seen.insert(found.magnet.clone()) || !right_season(&found.label, season) {
                        continue;
                    }
                    let pack = season == 1 && covers(&found.label, episode);
                    if !pack && !has_episode(&found.label, episode) {
                        continue;
                    }
                    if any {
                        found.subtitles = vec!["Raw".to_string()];
                    }
                    if pack {
                        found.magnet.push_str(&format!("&kep={episode}"));
                        found.subtitles.insert(0, "Batch".to_string());
                    }
                    out.push(found);
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
        Vec::new()
    }
}

/// Lower case words only, padded, so one name can be looked for inside another.
fn plain(s: &str) -> String {
    let s = s.to_lowercase().replace('ⅱ', " 2 ").replace('ⅲ', " 3 ");
    let words: Vec<&str> = s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    format!(" {} ", words.join(" "))
}

/// The name without its season, and the season number: "Show (TV) 2nd Season" gives ("Show", 2). A subtitle
/// after a numbered name is dropped too, as in "Soul Land 2: The Peerless Tang Clan".
fn bare_name(title: &str) -> (String, u32) {
    // Chinese titles write "Di Wu Ji" for the fifth season.
    const CHINESE: [&str; 9] = ["er", "san", "si", "wu", "liu", "qi", "ba", "jiu", "shi"];
    let title = title.replace("(TV)", " ");
    let title = match title.split_once(':') {
        Some((head, _)) if head.trim_end().ends_with(|c: char| c.is_ascii_digit()) => head.to_string(),
        _ => title,
    };
    let mut words: Vec<&str> = title.split_whitespace().collect();
    let number = |w: &str| w.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse::<u32>().ok();
    let mut season = 1;
    let n = words.len();
    if n > 3 && words[n - 3].eq_ignore_ascii_case("di") && words[n - 1].eq_ignore_ascii_case("ji") {
        if let Some(i) = CHINESE.iter().position(|w| words[n - 2].eq_ignore_ascii_case(w)) {
            season = i as u32 + 2;
            words.truncate(n - 3);
        }
    } else if let Some(i) = words.iter().position(|w| w.eq_ignore_ascii_case("season")) {
        if let Some(s) = words.get(i + 1).and_then(|w| w.parse().ok()) {
            (season, words) = (s, words[..i].to_vec());
        } else if let Some(s) = i.checked_sub(1).and_then(|p| number(words[p])) {
            (season, words) = (s, words[..i - 1].to_vec());
        }
    }
    (words.join(" "), season)
}

/// False when a release says it is another season. A later season must say so, or its numbers could be anyone's.
fn right_season(label: &str, season: u32) -> bool {
    let named = label.split(|c: char| !c.is_ascii_alphanumeric()).find_map(|word| {
        let (s, e) = word.strip_prefix(['S', 's'])?.split_once(['E', 'e'])?;
        e.starts_with(|c: char| c.is_ascii_digit()).then(|| s.parse::<u32>().ok())?
    });
    named.map_or(season == 1, |s| s == season)
}

/// Every release row on a result page.
fn parse_page(html: &str) -> Vec<Candidate> {
    html.split("<tr class=\"").skip(1).filter_map(parse_row).collect()
}

fn parse_row(row: &str) -> Option<Candidate> {
    let row = &row[..row.find("</tr>")?];
    let magnet = format!("magnet:{}", decode(attr_after(row, "href=\"magnet:")?));
    let label = decode(&title_of(row)?);
    // Cells in order: size, date, seeders, leechers, downloads.
    let cells: Vec<&str> = row.split("<td class=\"text-center\"").skip(1).map(|c| c.split_once('>').map_or("", |(_, t)| t.split("</td>").next().unwrap_or(""))).collect();
    let size = cells.iter().find_map(|c| parse_size(c.trim()))?;
    let seeders = cells.iter().rev().nth(2).and_then(|c| c.trim().parse().ok()).unwrap_or(0);
    let subtitles = subtitle_tags(&label);
    Some(Candidate { quality: quality_of(&label), label, size_bytes: size, seeders, magnet, subtitles, codec: String::new() })
}

fn attr_after<'a>(s: &'a str, start: &str) -> Option<&'a str> {
    let rest = &s[s.find(start)? + start.len()..];
    Some(&rest[..rest.find('"')?])
}

/// The torrent name, from the second link in the title cell (the first is the comment count).
fn title_of(row: &str) -> Option<String> {
    let cell = &row[row.find("<td colspan=\"2\">")?..];
    let mut links = cell.split("<a href=\"/view/").skip(1);
    let link = links.find(|l| !l.contains("class=\"comments\""))?;
    let (_, rest) = link.split_once("title=\"")?;
    Some(rest[..rest.find('"')?].to_string())
}

fn parse_size(s: &str) -> Option<u64> {
    let (n, unit) = s.split_once(' ')?;
    let mult = match unit {
        "KiB" => 1u64 << 10,
        "MiB" => 1 << 20,
        "GiB" => 1 << 30,
        "TiB" => 1 << 40,
        "Bytes" => 1,
        _ => return None,
    };
    Some((n.parse::<f64>().ok()? * mult as f64) as u64)
}

fn decode(s: &str) -> String {
    s.replace("&amp;", "&").replace("&#34;", "\"").replace("&#39;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">")
}

/// The search by the English name, when it differs from the romaji one. A later season is asked for as `S02E05`,
/// which is how releases under the English name write it.
fn english_query(english: &str, romaji: &str, episode: u32) -> Option<String> {
    if english == romaji {
        return None;
    }
    let words: Vec<&str> = english.split_whitespace().collect();
    let number = |w: &str| w.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse::<u32>().ok();
    for (i, w) in words.iter().enumerate() {
        if !w.eq_ignore_ascii_case("season") {
            continue;
        }
        // "Season 3" or "3rd Season".
        let after = words.get(i + 1).and_then(|n| n.parse::<u32>().ok()).map(|n| (n, i));
        let before = i.checked_sub(1).and_then(|p| number(words[p]).map(|n| (n, p)));
        if let Some((season, cut)) = after.or(before) {
            let base = words[..cut].join(" ");
            return Some(format!("{} S{season:02}E{episode:02}", base.trim_end_matches([':', '-'])));
        }
    }
    Some(format!("{english} {episode:02}"))
}

/// True when a release is a pack holding this episode: it names a range around it ("01 ~ 37", "13-24"),
/// or calls itself a batch without naming a range.
fn covers(label: &str, episode: u32) -> bool {
    let mut numbers: Vec<(usize, usize, u32)> = Vec::new();
    let b = label.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if let Ok(n) = label[start..i].parse() {
                numbers.push((start, i, n));
            }
        } else {
            i += 1;
        }
    }
    let mut ranged = false;
    for w in numbers.windows(2) {
        let ((s1, e1, from), (s2, e2, to)) = (w[0], w[1]);
        let between = label[e1..s2].trim();
        let alone = |s: usize, e: usize| (s == 0 || !b[s - 1].is_ascii_alphabetic()) && b.get(e).map_or(true, |c| !c.is_ascii_alphabetic());
        if (between == "-" || between == "~") && from < to && to - from < 2000 && alone(s1, e1) && alone(s2, e2) && label[s2..e2].len() >= 2 {
            ranged = true;
            if from <= episode && episode <= to {
                return true;
            }
        }
    }
    !ranged && label.to_lowercase().contains("batch")
}

/// Subtitle kinds named in a release title. A raw, or one that says it has none, is tagged "Raw".
/// Nyaa's English-translated category means an unlabelled release still carries subtitles, so it is tagged "Subbed".
fn subtitle_tags(label: &str) -> Vec<String> {
    let l = label.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| l.contains(w));
    let word = |w: &str| l.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == w);
    if word("raw") || has(&["no sub", "nosub", "no-sub"]) {
        return vec!["Raw".to_string()];
    }
    let mut tags = Vec::new();
    if word("srt") {
        tags.push("SRT");
    }
    if has(&["multisub", "multi-sub", "multi sub", "multiple subtitle", "multi-subs"]) {
        tags.push("Multi-sub");
    }
    if has(&["hardsub", "hard sub", "hardsubbed"]) {
        tags.push("Hardsub");
    }
    if tags.is_empty() {
        tags.push("Subbed");
    }
    tags.into_iter().map(String::from).collect()
}

fn quality_of(label: &str) -> String {
    let lower = label.to_lowercase();
    ["2160p", "1080p", "720p", "480p"].iter().find(|q| lower.contains(*q)).map_or("Unknown", |q| *q).to_string()
}

/// True when the release name carries this episode number, such as " - 10 " or "S02E10".
pub(crate) fn has_episode(label: &str, episode: u32) -> bool {
    let b = label.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let before = start.checked_sub(1).map(|p| b[p]);
        let after = b.get(i).copied();
        let lead_ok = match before {
            None => true,
            Some(c) if !c.is_ascii_alphanumeric() => true,
            Some(b'E' | b'e') => start < 2 || !b[start - 2].is_ascii_alphabetic(),
            _ => false,
        };
        let trail_ok = match after {
            None => true,
            Some(c) if !c.is_ascii_alphanumeric() => true,
            Some(b'v') => b.get(i + 1).is_some_and(u8::is_ascii_digit),
            _ => false,
        };
        if lead_ok && trail_ok && label[start..i].parse::<u32>() == Ok(episode) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::releases;

    const ROW: &str = r#"<tr class="success"><td><a href="/?c=1_2" title="Anime"></a></td>
<td colspan="2"><a href="/view/1#comments" class="comments" title="1 comment"><i></i>1</a>
<a href="/view/1" title="[Erai-raws] Sousou no Frieren 2nd Season - 10 [1080p CR WEB-DL][5A357DEE]">x</a></td>
<td class="text-center"><a href="/download/1.torrent"></a><a href="magnet:?xt=urn:btih:abc&amp;dn=x&amp;tr=udp%3A%2F%2Ft"></a></td>
<td class="text-center">1.4 GiB</td><td class="text-center" data-timestamp="1">2026-03-27</td>
<td class="text-center">580</td><td class="text-center">2</td><td class="text-center">35428</td></tr>"#;

    fn page() -> String {
        let row2 = ROW.replace("- 10 [1080p", "- 11 [720p").replace("1.4 GiB", "700 MiB").replace(">580<", ">9<");
        format!("<table><tbody>{ROW}{row2}</tbody></table>")
    }

    struct Fake(String);
    impl Pages for Fake {
        async fn search_page(&self, _: &str) -> Result<String> {
            Ok(self.0.clone())
        }
    }

    fn anime() -> AnimeSummary {
        AnimeSummary { id: 1, title: "Frieren".into(), title_romaji: Some("Sousou no Frieren".into()), ..Default::default() }
    }

    #[test]
    fn reads_a_row() {
        let list = parse_page(&page());
        assert_eq!(list.len(), 2);
        let c = &list[0];
        assert_eq!(c.quality, "1080p");
        assert_eq!(c.seeders, 580);
        assert_eq!(c.size_bytes, (1.4 * (1u64 << 30) as f64) as u64);
        assert_eq!(c.magnet, "magnet:?xt=urn:btih:abc&dn=x&tr=udp%3A%2F%2Ft");
        assert!(c.label.starts_with("[Erai-raws] Sousou no Frieren"));
        assert_eq!(list[1].quality, "720p");
        assert_eq!(list[1].seeders, 9);
    }

    #[test]
    fn reads_subtitle_tags() {
        let tags = |s: &str| subtitle_tags(s);
        assert_eq!(tags("[G] Show - 10 [1080p][MultiSub]"), vec!["Multi-sub"]);
        assert_eq!(tags("[G] Show - 10 [1080p][SRT][HardSub]"), vec!["SRT", "Hardsub"]);
        assert_eq!(tags("[G] Show - 10 [1080p]"), vec!["Subbed"]);
        assert_eq!(tags("[G] Show - 10 [1080p][RAW]"), vec!["Raw"]);
        assert_eq!(tags("[G] Show - 10 [1080p] No Subs"), vec!["Raw"]);
        assert_eq!(tags("[G] Strawberry - 10 [1080p]"), vec!["Subbed"]);
    }

    #[test]
    fn matches_episode_numbers() {
        assert!(has_episode("[G] Show - 10 [1080p]", 10));
        assert!(has_episode("[G] Show S02E10 [1080p]", 10));
        assert!(has_episode("[G] Show - 10v2 [1080p]", 10));
        assert!(!has_episode("[G] Show - 11 [1080p]", 10));
        assert!(!has_episode("[G] Show 2nd Season - 11 [1080p][A10B]", 10));
        assert!(!has_episode("[G] Show [1080p]", 1080));
    }

    #[tokio::test]
    async fn keeps_only_the_wanted_episode_best_first() {
        let p = SeisenProvider::with_pages(Fake(page()));
        let list = releases(&p, &anime(), 10).await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].quality, "1080p");
    }

    #[tokio::test]
    async fn a_batch_holding_the_episode_is_offered_and_says_which_one() {
        let page = ROW.replace("Season - 10 [1080p", "Season (01-12) [Batch] [1080p");
        let p = SeisenProvider::with_pages(Fake(page));
        let list = releases(&p, &anime(), 10).await.unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].magnet.ends_with("&kep=10"));
        assert_eq!(list[0].subtitles[0], "Batch");
        assert!(releases(&p, &anime(), 20).await.unwrap().is_empty());
    }

    #[test]
    fn packs_are_recognised_and_the_english_name_is_searched() {
        assert!(covers("[G] Death Note - 01 ~ 37 [1080p][BATCH]", 2));
        assert!(covers("[G] Death Note - 13-24 [BD 1080p]", 20));
        assert!(!covers("[G] Death Note - 13-24 [BD 1080p] [Batch]", 2));
        assert!(covers("Death Note [BDRip] [Batch]", 2));
        assert!(!covers("[G] Show - 10 [1080p]", 10));
        assert_eq!(english_query("The Apothecary Diaries Season 3", "Kusuriya", 2).as_deref(), Some("The Apothecary Diaries S03E02"));
        assert_eq!(english_query("Black Clover 2nd Season", "BC", 2).as_deref(), Some("Black Clover S02E02"));
        assert_eq!(english_query("Death Note", "Death Note", 2), None);
    }

    #[test]
    fn season_is_taken_out_of_the_name() {
        assert_eq!(bare_name("Fanren Xiu Xian Zhuan Di Wu Ji"), ("Fanren Xiu Xian Zhuan".to_string(), 5));
        assert_eq!(bare_name("Nezumi-kun no Chokki (TV) 2nd Season"), ("Nezumi-kun no Chokki".to_string(), 2));
        assert_eq!(bare_name("Soul Land 2: The Peerless Tang Clan"), ("Soul Land 2".to_string(), 1));
        assert_eq!(bare_name("Re:Zero"), ("Re:Zero".to_string(), 1));
        assert!(right_season("Show S05E28 [1080p]", 5) && !right_season("Show S01E28", 5) && !right_season("Show - 28", 5));
        assert!(right_season("Show - 28", 1) && right_season("Show S01E28", 1));
        assert!(plain("[G] Soul Land Ⅱ - 183").contains(&plain("Soul Land 2")));
        assert!(!plain("Soul Land (Douluo Dalu) | 001-264 | 2160p").contains(&plain("Soul Land 2")));
    }

    /// The numbered searches find nothing, and only the name alone does, outside the English category.
    struct NameOnly;
    impl Pages for NameOnly {
        async fn search_page(&self, _: &str) -> Result<String> {
            Ok("No results found".into())
        }
        async fn any_category(&self, query: &str) -> Result<String> {
            assert_eq!(query, "Sirotan");
            Ok(ROW.replace("[Erai-raws] Sousou no Frieren 2nd Season - 10", "[G] Sirotan S01E11"))
        }
    }

    #[tokio::test]
    async fn a_show_the_numbered_search_misses_is_found_by_name() {
        let show = AnimeSummary { id: 1, title: "Sirotan".into(), ..Default::default() };
        let p = SeisenProvider::with_pages(NameOnly);
        let list = releases(&p, &show, 11).await.unwrap();
        assert_eq!((list.len(), list[0].subtitles[0].as_str()), (1, "Raw"));
        assert!(releases(&p, &show, 12).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_empty_page_gives_no_releases() {
        let p = SeisenProvider::with_pages(Fake("No results found".into()));
        assert!(releases(&p, &anime(), 1).await.unwrap().is_empty());
    }
}
