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
        let mut last = CoreError::new(ErrorKind::Network, "Could not reach Nyaa");
        for host in HOSTS {
            // c=1_2 is English-translated anime. Most seeded first.
            let sent = self.client.get(format!("{host}/")).query(&[("f", "0"), ("c", "1_2"), ("q", query), ("s", "seeders"), ("o", "desc")]).send().await;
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
        let html = self.pages.search_page(&format!("{title} {episode:02}")).await?;
        Ok(parse_page(&html).into_iter().filter(|c| !c.label.to_lowercase().contains("batch") && has_episode(&c.label, episode)).collect())
    }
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
    let subtitles = subtitle_tags(&label)?;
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

/// Subtitle kinds named in a release title. `None` for raws and releases that say they have none.
/// Nyaa's English-translated category means an unlabelled release still carries subtitles, so it is tagged "Subbed".
fn subtitle_tags(label: &str) -> Option<Vec<String>> {
    let l = label.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| l.contains(w));
    let word = |w: &str| l.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == w);
    if word("raw") || has(&["no sub", "nosub", "no-sub"]) {
        return None;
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
    Some(tags.into_iter().map(String::from).collect())
}

fn quality_of(label: &str) -> String {
    let lower = label.to_lowercase();
    ["2160p", "1080p", "720p", "480p"].iter().find(|q| lower.contains(*q)).map_or("Unknown", |q| *q).to_string()
}

/// True when the release name carries this episode number, such as " - 10 " or "S02E10".
fn has_episode(label: &str, episode: u32) -> bool {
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
        assert_eq!(tags("[G] Show - 10 [1080p][MultiSub]"), Some(vec!["Multi-sub".into()]));
        assert_eq!(tags("[G] Show - 10 [1080p][SRT][HardSub]"), Some(vec!["SRT".into(), "Hardsub".into()]));
        assert_eq!(tags("[G] Show - 10 [1080p]"), Some(vec!["Subbed".into()]));
        assert_eq!(tags("[G] Show - 10 [1080p][RAW]"), None);
        assert_eq!(tags("[G] Show - 10 [1080p] No Subs"), None);
        assert_eq!(tags("[G] Strawberry - 10 [1080p]"), Some(vec!["Subbed".into()]));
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
    async fn batches_are_left_out() {
        let page = ROW.replace("Season - 10 [1080p", "Season (01-10) [Batch] [1080p");
        let p = SeisenProvider::with_pages(Fake(page));
        assert!(releases(&p, &anime(), 10).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_empty_page_gives_no_releases() {
        let p = SeisenProvider::with_pages(Fake("No results found".into()));
        assert!(releases(&p, &anime(), 1).await.unwrap().is_empty());
    }
}
