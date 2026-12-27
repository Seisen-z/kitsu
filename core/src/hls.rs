//! Direct HTTP HLS anime source: searches, resolves episode servers and embed payloads,
//! and parses WebVTT subtitles without torrents.

use crate::error::{CoreError, ErrorKind, Result};
use crate::model::AnimeSummary;
use crate::source::{Candidate, SourceProvider};
use crate::subtitles::Cue;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT_LANGUAGE, ORIGIN, REFERER, USER_AGENT};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const BASE: &str = "https://hianime.fm";
const REST: &str = "https://hianime.fm/api/theme/";
const OBF_KEY: &[u8] = b"otaku-embed-v1";
const CACHE_TTL: Duration = Duration::from_secs(600);
const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

#[derive(Debug, Clone)]
pub struct HlsSubtitle {
    pub label: String,
    pub language: String,
    pub url: String,
    pub referer: String,
}

#[derive(Debug, Clone)]
pub struct ResolvedHls {
    pub m3u8: String,
    pub edges: Vec<String>,
    pub referer: String,
    pub subtitles: Vec<HlsSubtitle>,
}

#[derive(Debug, Clone)]
struct SearchHit {
    title: String,
    href: String,
}

#[derive(Debug, Clone)]
struct EpisodeEntry {
    num: u32,
    id: String,
}

#[derive(Debug, Clone)]
struct ServerEntry {
    name: String,
    kind: String, // "sub" or "dub"
    embed: String,
}

pub(crate) fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(CHROME_UA));
        headers.insert(ACCEPT_LANGUAGE, HeaderValue::from_static("en-US,en;q=0.9"));
        reqwest::Client::builder()
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(60))
            .timeout(Duration::from_secs(60))
            .build()
            .expect("hls http client")
    })
}

fn net(msg: impl std::fmt::Display) -> CoreError {
    CoreError::new(ErrorKind::Network, msg.to_string())
}

fn cache_get<T: Clone + 'static>(map: &'static OnceLock<Mutex<HashMap<String, (Instant, T)>>>, key: &str) -> Option<T> {
    let guard = map.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
    let (exp, val) = guard.get(key)?;
    (*exp > Instant::now()).then(|| val.clone())
}

fn cache_set<T: Clone + 'static>(map: &'static OnceLock<Mutex<HashMap<String, (Instant, T)>>>, key: String, val: T) {
    let mut guard = map.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() > 256 {
        let now = Instant::now();
        guard.retain(|_, (exp, _)| *exp > now);
    }
    guard.insert(key, (Instant::now() + CACHE_TTL, val));
}

pub(crate) async fn get_text(url: &str, referer: &str) -> Result<String> {
    let backoffs = [Duration::from_millis(400), Duration::from_millis(1200)];
    let mut last_err = String::from("request failed");
    for attempt in 0..3 {
        let mut req = http_client().get(url).header(REFERER, referer);
        if url.starts_with(BASE) {
            req = req.header("X-Requested-With", "XMLHttpRequest");
        }
        let res = req.send().await;
        match res {
            Ok(r) if r.status().is_success() => match r.text().await {
                Ok(t) => return Ok(t),
                Err(e) => last_err = e.to_string(),
            },
            Ok(r) => last_err = format!("status {}", r.status().as_u16()),
            Err(e) => last_err = e.to_string(),
        }
        if attempt < backoffs.len() {
            tokio::time::sleep(backoffs[attempt]).await;
        }
    }
    Err(net(format!("Could not reach anime stream source: {last_err}")))
}

/// Stable local cache key for a downloaded HLS stream (`hls://...`).
/// Ignores the `#q=<height>` download-quality suffix so saved copies match when opened from Home/Details too.
pub fn local_key(input: &str) -> Option<String> {
    let embed = input.trim().strip_prefix("hls://")?;
    let embed = embed.split("#q=").next().unwrap_or(embed).trim();
    if embed.is_empty() {
        return None;
    }
    // 64-bit FNV-1a hash is deterministic across runs and platforms.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in embed.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    Some(format!("local:hls:{h:016x}"))
}

pub struct HlsProvider;

impl HlsProvider {
    pub fn new() -> Self {
        Self
    }
}

impl Default for HlsProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl SourceProvider for HlsProvider {
    fn name(&self) -> &str {
        "Hls"
    }

    async fn search(&self, anime: &AnimeSummary, episode: u32) -> Result<Vec<Candidate>> {
        let mut queries = vec![anime.title.as_str()];
        if let Some(romaji) = anime.title_romaji.as_deref() {
            if !romaji.eq_ignore_ascii_case(&anime.title) {
                queries.push(romaji);
            }
        }
        let mut hit = None;
        for q in &queries {
            let hits = search_titles(q).await.unwrap_or_default();
            if let Some(best) = pick_best_hit(&hits, &queries) {
                hit = Some(best);
                break;
            }
        }
        let Some(hit) = hit else {
            return Ok(Vec::new());
        };
        let anime_id = resolve_anime_id(&hit.href).await?;
        let eps = fetch_episodes(&anime_id).await?;
        let ep = eps
            .iter()
            .find(|e| e.num == episode)
            .or_else(|| (anime.format.as_deref() == Some("MOVIE") || anime.episodes == Some(1)).then(|| eps.first()).flatten());
        let Some(ep) = ep else {
            return Ok(Vec::new());
        };
        let svs = fetch_servers(&ep.id).await?;
        let mut out = Vec::new();
        for (idx, s) in svs.into_iter().enumerate() {
            let is_sub = s.kind.eq_ignore_ascii_case("sub");
            let tag = if is_sub { "Sub" } else { "Dub" };
            let name = if s.name.is_empty() { format!("Server {}", idx + 1) } else { s.name };
            out.push(Candidate {
                label: format!("{name} ({tag})"),
                quality: "1080p".to_string(),
                size_bytes: 0,
                seeders: if is_sub { 100 - (idx as u32).min(40) } else { 50 - (idx as u32).min(40) },
                magnet: format!("hls://{}", s.embed),
                subtitles: vec![tag.to_string()],
                codec: String::new(),
            });
        }
        Ok(out)
    }
}

async fn search_titles(query: &str) -> Result<Vec<SearchHit>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<SearchHit>)>>> = OnceLock::new();
    let key = query.trim().to_lowercase();
    if let Some(hit) = cache_get(&CACHE, &key) {
        return Ok(hit);
    }
    let url = format!("{BASE}/search?keyword={}", crate::cinema::encode(query.trim()));
    let html = get_text(&url, &format!("{BASE}/")).await?;
    let hits = parse_search_html(&html);
    cache_set(&CACHE, key, hits.clone());
    Ok(hits)
}

fn parse_search_html(html: &str) -> Vec<SearchHit> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for card in html.split("flw-item").skip(1) {
        let block = &card[..card.len().min(4000)];
        let href = attr_in_tag(block, "film-poster", "href")
            .or_else(|| find_href_containing(block, "watch"))
            .or_else(|| attr_after(block, "href=\""));
        let title = title_from_card(block);
        if let (Some(href), Some(title)) = (href, title) {
            let title = decode_html(title.trim());
            if !title.is_empty() && seen.insert(href.to_string()) {
                out.push(SearchHit { title, href: decode_html(href) });
            }
        }
    }
    out
}

fn title_from_card(block: &str) -> Option<&str> {
    let pos = block.find("film-name")?;
    let rest = &block[pos..];
    if let Some(t) = attr_after(rest, "title=\"") {
        if !t.trim().is_empty() {
            return Some(t);
        }
    }
    let a = rest.find("<a ")?;
    let after_a = &rest[a..];
    let gt = after_a.find('>')?;
    let inner = &after_a[gt + 1..];
    let end = inner.find("</a>")?;
    Some(inner[..end].trim())
}

fn attr_in_tag<'a>(s: &'a str, marker: &str, attr: &str) -> Option<&'a str> {
    let pos = s.find(marker)?;
    let start = s[..pos].rfind('<')?;
    let end = s[pos..].find('>')? + pos;
    attr_after(&s[start..=end], &format!("{attr}=\""))
}

fn find_href_containing<'a>(s: &'a str, needle: &str) -> Option<&'a str> {
    let mut rest = s;
    while let Some(i) = rest.find("href=\"") {
        let after = &rest[i + 6..];
        let Some(end) = after.find('"') else { break };
        let val = &after[..end];
        if val.contains(needle) {
            return Some(val);
        }
        rest = &after[end + 1..];
    }
    None
}

fn pick_best_hit(hits: &[SearchHit], titles: &[&str]) -> Option<SearchHit> {
    if hits.is_empty() {
        return None;
    }
    let norm = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let targets: Vec<String> = titles.iter().map(|t| norm(t)).filter(|t| !t.is_empty()).collect();
    hits.iter()
        .max_by_key(|h| {
            let cand = norm(&h.title);
            targets
                .iter()
                .map(|t| {
                    if cand == *t {
                        1000i32
                    } else if cand.contains(t.as_str()) || t.contains(cand.as_str()) {
                        500 - (cand.len() as i32 - t.len() as i32).abs()
                    } else {
                        let cw: HashSet<&str> = cand.split_whitespace().collect();
                        let tw: HashSet<&str> = t.split_whitespace().collect();
                        (cw.intersection(&tw).count() as i32) * 20
                    }
                })
                .max()
                .unwrap_or(0)
        })
        .cloned()
}

async fn resolve_anime_id(href: &str) -> Result<String> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, String)>>> = OnceLock::new();
    if let Some(hit) = cache_get(&CACHE, href) {
        return Ok(hit);
    }
    // Many links look like "/watch/naruto-677" or "/naruto-677". Check page #ani_detail for exact data-anime-id.
    let url = if href.starts_with("http") { href.to_string() } else { format!("{BASE}/{}", href.trim_start_matches('/')) };
    let html = get_text(&url, &format!("{BASE}/")).await?;
    let id = attr_in_tag(&html, "ani_detail", "data-anime-id")
        .map(str::to_string)
        .or_else(|| {
            let path = href.split(['?', '#']).next().unwrap_or(href);
            path.rsplit('-').next().filter(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())).map(str::to_string)
        })
        .ok_or_else(|| CoreError::new(ErrorKind::NotFound, "Could not find this anime on the stream source"))?;
    cache_set(&CACHE, href.to_string(), id.clone());
    Ok(id)
}

async fn fetch_episodes(anime_id: &str) -> Result<Vec<EpisodeEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<EpisodeEntry>)>>> = OnceLock::new();
    if let Some(hit) = cache_get(&CACHE, anime_id) {
        return Ok(hit);
    }
    let text = get_text(&format!("{REST}episode/list/{anime_id}"), &format!("{BASE}/")).await?;
    let json: Value = serde_json::from_str(&text).map_err(|e| net(format!("Invalid episode list: {e}")))?;
    let html = json["html"].as_str().unwrap_or("");
    let mut eps = parse_episodes_html(html);
    eps.sort_by_key(|e| e.num);
    cache_set(&CACHE, anime_id.to_string(), eps.clone());
    Ok(eps)
}

fn parse_episodes_html(html: &str) -> Vec<EpisodeEntry> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for part in html.split("<a ").skip(1) {
        let Some(gt) = part.find('>') else { continue };
        let tag = &part[..gt];
        if !tag.contains("ep-item") && !tag.contains("data-number") && !tag.contains("?ep=") {
            continue;
        }
        let num = attr_after(tag, "data-number=\"")
            .and_then(|n| n.parse::<u32>().ok())
            .or_else(|| {
                let href = attr_after(tag, "href=\"")?;
                let (_, rest) = href.split_once("ep=")?;
                rest.take_digits().parse::<u32>().ok()
            });
        let id = attr_after(tag, "data-id=\"").map(str::to_string).or_else(|| num.map(|n| n.to_string()));
        if let (Some(num), Some(id)) = (num, id) {
            if seen.insert(num) {
                out.push(EpisodeEntry { num, id });
            }
        }
    }
    out
}

trait DigitsExt {
    fn take_digits(&self) -> &str;
}
impl DigitsExt for str {
    fn take_digits(&self) -> &str {
        let end = self.bytes().take_while(u8::is_ascii_digit).count();
        &self[..end]
    }
}

async fn fetch_servers(ep_id: &str) -> Result<Vec<ServerEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<ServerEntry>)>>> = OnceLock::new();
    if let Some(hit) = cache_get(&CACHE, ep_id) {
        return Ok(hit);
    }
    let text = get_text(&format!("{REST}episode/servers?episodeId={ep_id}"), &format!("{BASE}/")).await?;
    let json: Value = serde_json::from_str(&text).map_err(|e| net(format!("Invalid server list: {e}")))?;
    let html = json["html"].as_str().unwrap_or("");
    let svs = parse_servers_html(html);
    cache_set(&CACHE, ep_id.to_string(), svs.clone());
    Ok(svs)
}

fn parse_servers_html(html: &str) -> Vec<ServerEntry> {
    let mut out = Vec::new();
    for chunk in html.split("server-item").skip(1) {
        let Some(gt) = chunk.find('>') else { continue };
        let tag = &chunk[..gt];
        let Some(hash) = attr_after(tag, "data-hash=\"") else { continue };
        let Ok(bytes) = base64_decode(hash) else { continue };
        let Ok(embed) = String::from_utf8(bytes) else { continue };
        if !embed.starts_with("http://") && !embed.starts_with("https://") {
            continue;
        }
        let name = attr_after(tag, "data-server-name=\"").unwrap_or("").to_string();
        let kind = attr_after(tag, "data-type=\"").unwrap_or("sub").to_string();
        out.push(ServerEntry { name, kind, embed });
    }
    out
}

/// Resolves an upstream embed URL to its HLS manifest, edge hosts, and subtitle tracks.
pub async fn resolve_embed(embed_url: &str) -> Result<ResolvedHls> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, ResolvedHls)>>> = OnceLock::new();
    if let Some(hit) = cache_get(&CACHE, embed_url) {
        return Ok(hit);
    }
    let html = get_text(embed_url, &format!("{BASE}/")).await?;
    let blob = extract_p_blob(&html).ok_or_else(|| CoreError::new(ErrorKind::NotFound, "Could not find the video stream on this server"))?;
    let obj = deobfuscate_payload(blob)?;
    let m3u8 = obj["src"]
        .as_str()
        .map(str::to_string)
        .or_else(|| find_m3u8_in_json(&obj))
        .ok_or_else(|| CoreError::new(ErrorKind::NotFound, "No playable stream URL returned by this server"))?;
    let edges: Vec<String> = obj["edges"]["hosts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| h["base"].as_str().map(str::to_string))
        .collect();
    let subtitles = extract_subtitles(&obj, embed_url);
    let resolved = ResolvedHls { m3u8, edges, referer: embed_url.to_string(), subtitles };
    cache_set(&CACHE, embed_url.to_string(), resolved.clone());
    Ok(resolved)
}

/// Pulls subtitle tracks from any of the common keys used by embed payloads (`subtitles`, `tracks`, `captions`, `subs`),
/// skipping non-subtitle entries such as thumbnail sprites or chapter markers.
fn extract_subtitles(obj: &Value, embed_url: &str) -> Vec<HlsSubtitle> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for key in ["subtitles", "tracks", "captions", "subs"] {
        let Some(arr) = obj[key].as_array() else { continue };
        for s in arr {
            let kind = s["kind"].as_str().unwrap_or("").trim().to_ascii_lowercase();
            if matches!(kind.as_str(), "thumbnails" | "thumbnail" | "chapters" | "chapter" | "preview" | "metadata") {
                continue;
            }
            let Some(raw_url) = s["url"]
                .as_str()
                .or_else(|| s["src"].as_str())
                .or_else(|| s["file"].as_str())
                .map(str::trim)
                .filter(|u| !u.is_empty())
            else {
                continue;
            };
            let url_low = raw_url.split(['?', '#']).next().unwrap_or(raw_url).to_ascii_lowercase();
            if matches!(url_low.rsplit('.').next(), Some("jpg" | "jpeg" | "png" | "webp" | "gif")) {
                continue;
            }
            let url = resolve_url(embed_url, raw_url);
            if !seen.insert(url.clone()) {
                continue;
            }
            let label = s["label"]
                .as_str()
                .or_else(|| s["name"].as_str())
                .or_else(|| s["title"].as_str())
                .or_else(|| s["language"].as_str())
                .or_else(|| s["lang"].as_str())
                .unwrap_or("Sub")
                .trim()
                .to_string();
            let language = s["lang"]
                .as_str()
                .or_else(|| s["language"].as_str())
                .or_else(|| s["srclang"].as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            out.push(HlsSubtitle {
                language: if language.is_empty() { language_named(&label) } else { language },
                label: if label.is_empty() { "Sub".to_string() } else { label },
                url,
                referer: embed_url.to_string(),
            });
        }
    }
    out
}

fn extract_p_blob(html: &str) -> Option<&str> {
    let pos = html.find("window.__P")?;
    let rest = &html[pos..];
    let eq = rest.find('=')?;
    let after_eq = rest[eq + 1..].trim_start();
    let quote = after_eq.as_bytes().first().copied()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let body = &after_eq[1..];
    let end = body.find(quote as char)?;
    Some(&body[..end])
}

fn find_m3u8_in_json(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if s.contains(".m3u8") || s.to_ascii_lowercase().contains("playlist") => Some(s.clone()),
        Value::Object(m) => m.values().find_map(find_m3u8_in_json),
        Value::Array(a) => a.iter().find_map(find_m3u8_in_json),
        _ => None,
    }
}

pub(crate) fn deobfuscate_payload(blob: &str) -> Result<Value> {
    let raw = base64_decode(blob).map_err(|_| net("Could not decode stream payload"))?;
    let xored: Vec<u8> = raw.iter().enumerate().map(|(i, b)| b ^ OBF_KEY[i % OBF_KEY.len()]).collect();
    let text = String::from_utf8(xored).map_err(|_| net("Stream payload was not valid UTF-8"))?;
    serde_json::from_str(&text).map_err(|e| net(format!("Stream payload was not valid JSON: {e}")))
}

/// Fetches a WebVTT or SRT subtitle file with the required referer and parses its cues.
pub async fn fetch_vtt(url: &str, referer: &str) -> Result<Vec<Cue>> {
    // A `local:` address is a subtitle file saved with a download: WebVTT, or the lines as JSON for movies and shows.
    let text = match url.strip_prefix("local:") {
        Some(path) => {
            let text = tokio::fs::read_to_string(path).await.map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
            if path.ends_with(".json") {
                return serde_json::from_str(&text).map_err(|e| net(format!("Saved subtitles were unreadable: {e}")));
            }
            text
        }
        None => get_text(url, referer).await?,
    };
    Ok(parse_vtt(&text))
}

/// Parses WebVTT (and SRT-style) subtitle files into `Cue`s.
pub fn parse_vtt(text: &str) -> Vec<Cue> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut seen = HashSet::new();
    let mut cues = Vec::new();
    for block in text.split("\n\n") {
        let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
        let Some(timing) = lines.next() else { continue };
        let Some((from, to)) = timing.split_once("-->") else { continue };
        let (Some(start), Some(end)) = (vtt_timestamp(from), vtt_timestamp(to.split_whitespace().next().unwrap_or(""))) else { continue };
        let body = lines.collect::<Vec<_>>().join("\n");
        let cleaned = clean_vtt_tags(&body);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert((start.to_bits(), trimmed.to_string())) {
            cues.push(Cue { start, end, text: trimmed.to_string(), top: false });
        }
    }
    cues
}

fn vtt_timestamp(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    match parts.as_slice() {
        [h, m, sec] => Some(h.parse::<f64>().ok()? * 3600.0 + m.parse::<f64>().ok()? * 60.0 + sec.parse::<f64>().ok()?),
        [m, sec] => Some(m.parse::<f64>().ok()? * 60.0 + sec.parse::<f64>().ok()?),
        _ => None,
    }
}

fn clean_vtt_tags(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        match rest[i..].find('>') {
            Some(j) => {
                let tag = rest[i..i + j + 1].to_ascii_lowercase();
                if tag == "<i>" || tag == "</i>" {
                    out.push_str(&tag);
                }
                rest = &rest[i + j + 1..];
            }
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Resolves a relative or absolute URL against `base_url`.
pub(crate) fn resolve_url(base_url: &str, rel: &str) -> String {
    let rel = rel.trim();
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    if let Ok(base) = reqwest::Url::parse(base_url) {
        if let Ok(joined) = base.join(rel) {
            return joined.into();
        }
    }
    let dir = base_url.rsplit_once('/').map_or(base_url, |(d, _)| d);
    format!("{dir}/{}", rel.trim_start_matches('/'))
}

/// The picture heights a master playlist offers, tallest first, with no repeats. Empty for a plain media playlist.
pub(crate) fn variant_heights(master_text: &str) -> Vec<u32> {
    let mut heights: Vec<u32> = master_text
        .lines()
        .filter(|l| l.trim().starts_with("#EXT-X-STREAM-INF"))
        .filter_map(|l| {
            let attrs = l.trim().strip_prefix("#EXT-X-STREAM-INF:").unwrap_or(l.trim());
            let res = attrs.split(',').find_map(|p| p.trim().strip_prefix("RESOLUTION="))?;
            res.split('x').nth(1)?.trim().parse::<u32>().ok()
        })
        .collect();
    heights.sort_unstable_by(|a, b| b.cmp(a));
    heights.dedup();
    heights
}

/// Like `pick_best_variant`, but when `want` is a picture height it takes that one, or the tallest one below it.
pub(crate) fn pick_variant(master_text: &str, base_url: &str, want: Option<u32>) -> Option<String> {
    let Some(want) = want else { return pick_best_variant(master_text, base_url) };
    let mut best: Option<(u32, u64, String)> = None; // (height, bandwidth, url)
    let mut pending: Option<(u32, u64)> = None;
    for line in master_text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with("#EXT-X-STREAM-INF") {
            let attrs = line.strip_prefix("#EXT-X-STREAM-INF:").unwrap_or(line);
            let bw = attrs.split(',').find_map(|p| p.trim().strip_prefix("BANDWIDTH=")).and_then(|v| v.parse::<u64>().ok()).unwrap_or(1);
            let h = attrs.split(',').find_map(|p| p.trim().strip_prefix("RESOLUTION=")).and_then(|r| r.split('x').nth(1)).and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0);
            pending = Some((h, bw));
        } else if !line.starts_with('#') {
            if let Some((h, bw)) = pending.take() {
                if h <= want && best.as_ref().is_none_or(|(bh, bb, _)| (h, bw) > (*bh, *bb)) {
                    best = Some((h, bw, resolve_url(base_url, line)));
                }
            }
        }
    }
    best.map(|(_, _, u)| u).or_else(|| pick_best_variant(master_text, base_url))
}

/// Picks the highest-resolution / highest-bandwidth variant playlist URL from a master `.m3u8`.
/// Returns `None` if `text` is already a media playlist (no `#EXT-X-STREAM-INF`).
pub(crate) fn pick_best_variant(master_text: &str, base_url: &str) -> Option<String> {
    let mut best: Option<(u64, String)> = None;
    let mut pending_score: Option<u64> = None;
    for line in master_text.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with("#EXT-X-STREAM-INF") {
            let attrs = t.strip_prefix("#EXT-X-STREAM-INF:").unwrap_or(t);
            let bw = attrs
                .split(',')
                .find_map(|p| p.trim().strip_prefix("BANDWIDTH="))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(1);
            pending_score = Some(bw);
        } else if !t.starts_with('#') {
            if let Some(score) = pending_score.take() {
                let url = resolve_url(base_url, t);
                if best.as_ref().is_none_or(|(s, _)| score > *s) {
                    best = Some((score, url));
                }
            }
        }
    }
    best.map(|(_, u)| u)
}

/// Extracts all media segment URLs in order from an HLS media playlist.
pub(crate) fn segment_urls(playlist_text: &str, base_url: &str) -> Vec<String> {
    playlist_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| resolve_url(base_url, l))
        .collect()
}

/// The length of each segment in seconds, in playlist order (the `#EXTINF` values).
pub(crate) fn segment_durations(playlist_text: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut pending = 0.0;
    for line in playlist_text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            pending = rest.split(',').next().and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0);
        } else if !line.is_empty() && !line.starts_with('#') {
            out.push(pending);
        }
    }
    out
}

/// The language a subtitle's name says it has, for sources that give no language. English when it says nothing.
pub(crate) fn language_named(label: &str) -> String {
    const NAMES: [(&str, &str); 24] = [
        ("portugu", "pt"), ("brazil", "pt"), ("spanish", "es"), ("espa\u{f1}ol", "es"), ("espanol", "es"), ("castilian", "es"),
        ("french", "fr"), ("german", "de"), ("deutsch", "de"), ("italian", "it"), ("arabic", "ar"), ("russian", "ru"),
        ("korean", "ko"), ("chinese", "zh"), ("hindi", "hi"), ("turkish", "tr"), ("thai", "th"), ("vietnamese", "vi"),
        ("indonesian", "id"), ("malay", "ms"), ("polish", "pl"), ("dutch", "nl"), ("japanese", "ja"), ("fran\u{e7}ais", "fr"),
    ];
    let label = label.to_lowercase();
    if label.contains("english") {
        return "en".to_string();
    }
    NAMES.iter().find(|(name, _)| label.contains(name)).map_or("en", |(_, code)| code).to_string()
}

/// Extracts subtitle playlist/file URLs from `#EXT-X-MEDIA:TYPE=SUBTITLES` lines in a master `.m3u8`.
pub(crate) fn extract_m3u8_subtitles(master_text: &str, base_url: &str, referer: &str) -> Vec<HlsSubtitle> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in master_text.lines().map(str::trim) {
        let Some(attrs) = line.strip_prefix("#EXT-X-MEDIA:") else { continue };
        if !attrs.to_ascii_uppercase().contains("TYPE=SUBTITLES") {
            continue;
        }
        let Some(raw_uri) = attr_after(attrs, "URI=\"") else { continue };
        let url = resolve_url(base_url, raw_uri);
        if !seen.insert(url.clone()) {
            continue;
        }
        let language = attr_after(attrs, "LANGUAGE=\"").unwrap_or("").trim().to_string();
        let label = attr_after(attrs, "NAME=\"").unwrap_or(&language).trim().to_string();
        out.push(HlsSubtitle {
            language: if language.is_empty() { language_named(&label) } else { language },
            label: if label.is_empty() { "Sub".to_string() } else { label },
            url,
            referer: referer.to_string(),
        });
    }
    out
}

/// Fetches a URL using `edges` fallback when `url` is relative or primary host fails.
pub(crate) async fn fetch_with_edges(url: &str, referer: &str, edges: &[String]) -> Result<(reqwest::Response, String)> {
    let mut candidates = Vec::new();
    if url.starts_with("http://") || url.starts_with("https://") {
        candidates.push(url.to_string());
        if let Ok(parsed) = reqwest::Url::parse(url) {
            let path = match parsed.query() {
                Some(q) => format!("{}?{q}", parsed.path()),
                None => parsed.path().to_string(),
            };
            for host in edges {
                candidates.push(format!("{}/{}", host.trim_end_matches('/'), path.trim_start_matches('/')));
            }
        }
    } else {
        for host in edges {
            candidates.push(format!("{}/{}", host.trim_end_matches('/'), url.trim_start_matches('/')));
        }
    }

    let origin = reqwest::Url::parse(referer)
        .ok()
        .map(|u| u.origin().ascii_serialization())
        .filter(|o| o.starts_with("http://") || o.starts_with("https://"));

    let mut last_err = String::from("no candidate hosts");
    let total = candidates.len();
    for (n, cand) in candidates.into_iter().enumerate() {
        let mut req = http_client().get(&cand);
        if !referer.is_empty() {
            req = req.header(REFERER, referer);
        }
        if let Some(ref o) = origin {
            req = req.header(ORIGIN, o);
        }
        // A host that does not answer is given up on quickly, so the next edge is tried at once instead of after a minute.
        let patience = if n + 1 < total { Duration::from_secs(8) } else { Duration::from_secs(40) };
        match tokio::time::timeout(patience, req.send()).await {
            Ok(Ok(r)) if r.status().is_success() => return Ok((r, cand)),
            Ok(Ok(r)) => last_err = format!("status {}", r.status().as_u16()),
            Ok(Err(e)) => last_err = e.to_string(),
            Err(_) => last_err = "timed out".to_string(),
        }
    }
    Err(net(format!("Stream fetch failed: {last_err}")))
}

fn attr_after<'a>(s: &'a str, start: &str) -> Option<&'a str> {
    let rest = &s[s.find(start)? + start.len()..];
    Some(&rest[..rest.find('"')?])
}

fn decode_html(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Pure-Rust standard/URL-safe base64 decoder (tolerates missing padding and whitespace).
pub(crate) fn base64_decode(input: &str) -> std::result::Result<Vec<u8>, ()> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err(()),
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_deobfuscate_roundtrip() {
        let payload = r#"{"src":"https://edge.example/master.m3u8","edges":{"hosts":[{"base":"https://edge2.example"}]}}"#;
        let xored: Vec<u8> = payload.bytes().enumerate().map(|(i, b)| b ^ OBF_KEY[i % OBF_KEY.len()]).collect();
        // Encode xored as base64
        const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut b64 = String::new();
        for chunk in xored.chunks(3) {
            let n = (u32::from(chunk[0]) << 16)
                | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
                | u32::from(*chunk.get(2).unwrap_or(&0));
            b64.push(TABLE[((n >> 18) & 63) as usize] as char);
            b64.push(TABLE[((n >> 12) & 63) as usize] as char);
            b64.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
            b64.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
        }
        let decoded = deobfuscate_payload(&b64).unwrap();
        assert_eq!(decoded["src"], "https://edge.example/master.m3u8");
    }

    #[test]
    fn parses_vtt_with_short_and_long_timestamps() {
        let vtt = "WEBVTT\n\n00:01.500 --> 00:04.250 align:middle\n<i>Hello</i> <c.yellow>world</c>\n\n01:02:03.000 --> 01:02:05.500\nSecond line\n";
        let cues = parse_vtt(vtt);
        assert_eq!(cues.len(), 2);
        assert!((cues[0].start - 1.5).abs() < 1e-6);
        assert_eq!(cues[0].text, "<i>Hello</i> world");
        assert!((cues[1].start - 3723.0).abs() < 1e-6);
        assert_eq!(cues[1].text, "Second line");
    }

    #[test]
    fn picks_highest_bandwidth_variant() {
        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1200000,RESOLUTION=1280x720\n720/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=4500000,RESOLUTION=1920x1080\n1080/index.m3u8\n";
        assert_eq!(
            pick_best_variant(master, "https://cdn.example/a/master.m3u8").as_deref(),
            Some("https://cdn.example/a/1080/index.m3u8")
        );
    }

    #[test]
    fn extracts_subtitles_from_tracks_captions_and_filters_thumbnails() {
        let obj: Value = serde_json::from_str(r#"{
            "tracks": [
                {"kind": "thumbnails", "file": "/thumbs.vtt"},
                {"kind": "captions", "file": "/en.vtt", "label": "English", "lang": "en"},
                {"kind": "subtitles", "src": "https://cdn.example/es.vtt", "name": "Spanish", "srclang": "es"}
            ],
            "subtitles": [
                {"url": "https://cdn.example/en.vtt", "label": "English", "lang": "en"}
            ]
        }"#).unwrap();
        let subs = extract_subtitles(&obj, "https://embed.example/e/1");
        assert_eq!(subs.len(), 3);
        assert_eq!(subs[0].url, "https://cdn.example/en.vtt");
        assert_eq!(subs[1].url, "https://embed.example/en.vtt");
        assert_eq!(subs[2].url, "https://cdn.example/es.vtt");
        assert_eq!(subs[2].language, "es");
    }

    #[test]
    fn a_subtitle_without_a_language_is_known_by_its_name() {
        let obj: Value = serde_json::from_str(r#"{"tracks": [
            {"kind": "captions", "file": "/pt.vtt", "label": "Portuguese"},
            {"kind": "captions", "file": "/es.vtt", "label": "Spanish - Latin America"},
            {"kind": "captions", "file": "/en.vtt", "label": "English (- (Crunchyroll))"},
            {"kind": "captions", "file": "/x.vtt", "label": "CR"}
        ]}"#).unwrap();
        let subs = extract_subtitles(&obj, "https://embed.example/e/1");
        assert_eq!(subs.iter().map(|s| s.language.as_str()).collect::<Vec<_>>(), ["pt", "es", "en", "en"]);
        let list = extract_m3u8_subtitles("#EXT-X-MEDIA:TYPE=SUBTITLES,NAME=\"Portuguese\",URI=\"pt.m3u8\"", "https://a.example/m.m3u8", "");
        assert_eq!(list[0].language, "pt");
    }

    #[test]
    fn local_key_is_deterministic_for_hls_links() {
        assert_eq!(local_key("hls://https://embed.example/1"), local_key("hls://https://embed.example/1"));
        assert_eq!(local_key("hls://https://embed.example/1"), local_key("hls://https://embed.example/1#q=720"));
        assert_ne!(local_key("hls://https://embed.example/1"), local_key("hls://https://embed.example/2"));
        assert_eq!(local_key("magnet:?xt=urn:btih:abc"), None);
    }
}
