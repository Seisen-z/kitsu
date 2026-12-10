# Kitsu: complete build plan

Anime tracker and player. PC app in Rust, React and Tailwind. Mobile app in Flutter. One shared Rust core.

The name "Kitsu" is a working name. It may change before release.

## 0. Kitsu UI (temporary)

The Kitsu UI is a temporary design prototype. It exists to settle layout, look and screen flow. It will be replaced later.

- File: `D:\Apps - Website\Kitsu\KitsuUI.html`
- Format: plain HTML. It is a reference, not production code.
- Screens: mobile (Home, Details, Watchlist, Player) and PC (Home, Details, Watchlist, Player).
- Final UI: rebuilt in each app's own language. React and Tailwind on PC, Flutter (Dart) on mobile. The HTML can be changed to match whichever language and framework the app uses.
- What carries over: the layout, spacing, colors, type and screen flow. Colors and spacing should be copied into shared design tokens.
- What does not carry over: the HTML and CSS code itself.
- Placeholder content: titles, episode counts, progress, and release sizes and seeders are sample data. Real data comes from AniList, SQLite and the Nyaa provider.

## 1. Goals

- Browse and search anime with AniList data.
- Keep a watchlist with status and episode progress.
- Play video from pasted magnet or URL links.
- PC: Windows, macOS, Linux. Mobile: Android first, iOS if you have a Mac.
- Free, personal use, no accounts required.

## 2. Languages and tools

| Layer | PC | Mobile |
|---|---|---|
| Shell | Tauri 2 | Flutter |
| UI | React, TypeScript, Tailwind CSS v4 | Dart, Flutter widgets |
| Core | Rust crate `kitsu_core` (shared) | Same crate through flutter_rust_bridge |
| Player | libmpv through Rust, or HTML5 video | media_kit (libmpv) |
| Database | SQLite (rusqlite) | SQLite (same core) |
| Torrents | librqbit | librqbit |
| HTTP server | axum, tower-http | axum, tower-http |
| HTTP client | reqwest | reqwest |
| Design | Figma (optional) | Figma (optional) |

## 3. Architecture

```
React + Tailwind (PC)        Flutter (mobile)
        |  Tauri commands            |  flutter_rust_bridge
        `-------------+--------------'
                 Rust core (kitsu_core)
   |-- anilist      metadata, covers, schedule, where-to-watch links
   |-- db           watchlist, progress, settings (SQLite)
   |-- server       local HTTP server, range requests
   |-- torrent      magnet streaming (librqbit)
   `-- sources      SourceProvider trait
```

Both apps call the same Rust functions, so features are built once in the core and then given a screen on each side. The player always plays from one local URL, whatever the source.

## 4. Data

- **Database and titles:** AniList GraphQL at `https://graphql.anilist.co`. It provides search, details, covers, scores, episode counts, airing schedule and `externalLinks` for official "where to watch" pages. It has no video.
- **Local data:** SQLite stores watchlist, status, progress and settings.

### Storage: SQLite (decided)

- One file, `kitsu.db`, in the app's data folder on each device. No server, no account, no hosting, free.
- Opened by the Rust core with `rusqlite` (`bundled`). The UI calls core functions and never writes SQL.
- Tables:
  - `watchlist`: AniList id, title, cover URL, status (watching, planned, completed, dropped).
  - `progress`: AniList id, episode, position in seconds, duration, finished flag, last watched time.
  - `cache`: AniList responses with a timestamp.
  - `settings`: key and value.
- History it provides: where you stopped in each episode, which episodes are finished, and how many episodes you watched per series.
- Moving to another device: export history to a file and import it on the other device. Syncing `kitsu.db` through a synced folder is an optional alternative.
- Hosted sync (Turso or Supabase) is not planned. It can be added later by changing only the storage layer in the core.

## 5. Sources

All sources implement one `SourceProvider` trait: given an anime and episode, return a playable stream.

1. **Magnet or URL:** pasted by the user and streamed through `librqbit`.
2. **Official links:** open the AniList "where to watch" page.
3. **Nyaa provider:** a search provider added by the owner. The slot exists so it plugs in without touching the rest of the app.

### Nyaa provider flow

Modeled on how Zenshin works: search, pick a release, stream it.

1. The UI sends the AniList id, title and episode number to the core.
2. The core calls `NyaaProvider::search(anime, episode)`. The owner implements this one function.
3. It returns a list of candidates: label, quality, size, seeders, and a magnet link.
4. The user picks a candidate. The UI shows them sorted by quality and seeders.
5. The core adds the magnet to `librqbit`, lists the files, and picks the video file.
6. The core serves that file on the local HTTP server with range support.
7. The player plays the local URL and saves progress to SQLite.

Interface:

```
trait SourceProvider {
    fn name(&self) -> &str;
    async fn search(&self, anime: &Anime, episode: u32) -> Result<Vec<Candidate>>;
}

struct Candidate { label, quality, size_bytes, seeders, magnet }
```

AniList ids can be mapped to other id systems with AniZip when the provider needs them.

The search and parsing inside `NyaaProvider` are left for the owner to write.

### Example: search Black Clover, play episode 1

1. **Search:** the user types "Black Clover". The core queries AniList and returns titles with covers and scores.
2. **Details page:** the user opens the show. AniList gives the synopsis and episode list. AniZip maps the AniList id to other ids if the provider needs them.
3. **Pick episode 1:** the UI calls `NyaaProvider::search(anime, 1)`. This is the owner-written step. It returns candidates with quality, size, seeders and a magnet link.
4. **Choose a release:** the app picks the best candidate by quality and seeders, or the user picks one.
5. **Join the torrent:** the core adds the magnet to `librqbit`, which connects to peers and lists the files.
6. **Stream:** the core serves the video file at `http://127.0.0.1:<port>/stream/<id>` with range support. The player starts after the first pieces arrive. Seeking jumps to the pieces it needs.
7. **Player:** subtitles and audio tracks come from the player (`media_kit` on mobile, libmpv on PC), so an external player button is not needed.
8. **History:** the core saves position and finished state to SQLite, and updates the episode count on the watchlist.

Steps 1, 2 and 4 to 8 are built into the app. Only step 3 is yours.

## 6. Phases

| # | Phase | Output |
|---|---|---|
| 1 | Design | Screens for PC and phone |
| 2 | Core setup | Rust workspace, `kitsu_core`, tests |
| 3 | Metadata | AniList search and details (core done) |
| 4 | Storage | SQLite watchlist, progress, history, export and import |
| 5 | Streaming server | Local HTTP with range requests |
| 6 | Sources | Magnet and URL, provider slot |
| 7 | PC app | Tauri shell, React screens, Tailwind theme, player |
| 8 | Mobile app | Flutter screens, bridge, media_kit player |
| 9 | Polish and release | Settings, themes, notifications, builds |

## 7. Screens (both apps)

- **Home:** continue watching, airing this week, popular.
- **Search:** title search with filters for season, year and genre.
- **Details:** cover, synopsis, episodes, where to watch, add to list.
- **Watchlist:** watching, planned, completed, dropped.
- **Player:** full screen, subtitles, audio, speed, next episode.
- **Settings:** theme, playback options.

PC uses a sidebar. Phone uses bottom tabs.

## 8. Design rules

- Brief, clear wording with no redundant text.
- Icons only, no emoji.
- oklch colors, grainy gradients, snappy animation.
- No Inter, no Instrument Serif.
- No purple gradients, gradient text, glow, glossy blobs, pill corners, stat banners, tiny all-caps labels, icon boxes, or bouncing animation.
- Not everything centered.
- Keep the two apps visually matched: same colors, spacing and type.

## 9. Risks

- **Two UIs:** every screen is built twice, in React and in Dart. Keep screens simple and put all logic in the core.
- **Design drift:** share one set of design tokens (colors, spacing, type) so both apps match.
- **iOS:** needs a Mac with Xcode. A free Apple account expires every 7 days.
- **Mobile background downloads:** Android needs a foreground service.
- **AniList rate limit:** cache responses in SQLite.
- **Content rights:** the app is a player and tracker. Users are responsible for the content they play.

## 10. Milestones

1. Core: AniList, SQLite, server.
2. PC app: search, details, watchlist.
3. PC app: playback with subtitles, magnet and URL.
4. Mobile app: same screens in Flutter.
5. Android build and install.
6. Polish and release.