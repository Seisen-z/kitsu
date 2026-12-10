# Kitsu design

Source: `KitsuUI.html` (temporary prototype, 8 screens) and section 8 of `BUILD_PLAN_COMPLETE.md`.
The prototype is a reference only. Both apps rebuild it: React and Tailwind on PC, Flutter on mobile.
Name "Kitsu" is a working name.

## 1. Prototype screens

| Platform | Screen | Frame | In prototype |
|---|---|---|---|
| Mobile | Home | 390 x 844 | yes |
| Mobile | Details | 390 x 844 | yes |
| Mobile | Watchlist | 390 x 844 | yes |
| Mobile | Player | 844 x 390 (landscape) | yes |
| PC | Home | 1280 x 800 | yes |
| PC | Details | 1280 x 800 | yes |
| PC | Watchlist | 1280 x 800 | yes |
| PC | Player | 1280 x 800 | yes |

Gaps. The plan lists Search and Settings, and both navs link to them, but neither is drawn.
Section 5 defines them below. The mobile Details has no releases list, which the PC Details has. Section 5 adds a bottom sheet.

## 2. Design tokens

The app is dark only for now. Every value below comes from the prototype.
One source file feeds both apps: `design/tokens.json`, mapped to a Tailwind v4 `@theme` block and a Dart `KitsuTokens` class.

### Color (oklch)

| Token | Value | Use |
|---|---|---|
| `bg` | `0.16 0 0` | App background |
| `surface` | `0.19 0 0` | PC sidebar |
| `field` | `0.23 0 0` | Search field |
| `raised` | `0.25 0 0` | Selected release card |
| `selected` | `0.27 0 0` | Active sidebar item |
| `divider` | `0.25 0 0` | Episode row separator |
| `border` | `0.28 0 0` | Sidebar edge |
| `border-card` | `0.33 0 0` | Unselected release card |
| `text` | `0.99 0 0` | Primary text |
| `text-soft` | `0.93 0 0` | Hero meta (`0.90` on PC hero) |
| `text-synopsis` | `0.85 0 0` | Synopsis |
| `text-muted` | `0.73 0 0` | Secondary text, inactive nav and tabs |
| `accent` | `0.6 0.23 23` | Primary action, progress, active nav and tab |
| `accent-text` | `0.72 0.19 23` | Small label over a hero (PC) |
| `on-accent` | `0.98 0.01 20` | Text on an accent button |
| `scrim` | `0.10 0 0` | Gradient over art, at 0.65 to 0.85 alpha |
| `track` | `text` at 0.25 alpha | Progress track (0.30 in player) |
| `outline` | `text` at 0.30 to 0.35 alpha | Secondary button border |
| `nav-glass` | `0.22 0.01 60` at 0.78 alpha, blur 20, 1px border `1 0 0 / 0.08` | Mobile bottom nav |

Hero gradient: `155deg, 0.72 0.16 52 0%, 0.42 0.10 32 55%, 0.22 0.05 20 100%`.
Player backdrop: `160deg, 0.40 0.08 40, 0.14 0.008 50`.
Fade into the page: `to top, bg 2 to 4%, bg at 0 alpha 64 to 70%`.

Poster fallback gradients (`160deg`, light to dark). Use these when a cover is missing. With a cover, use the AniList `coverImage.color` as the base.

| Hue | From | To |
|---|---|---|
| Orange | `0.72 0.16 52` | `0.30 0.07 30` |
| Green | `0.68 0.13 150` | `0.30 0.07 170` |
| Blue | `0.68 0.14 235` | `0.28 0.07 255` |
| Yellow | `0.78 0.15 85` | `0.34 0.08 60` |
| Rose | `0.68 0.12 10` | `0.30 0.07 350` |
| Teal | `0.66 0.10 200` | `0.28 0.06 215` |

Grain: an SVG `feTurbulence` filter (`fractalNoise`, base frequency 0.8, 2 octaves) laid over every gradient at 0.16 opacity with `mix-blend-mode: overlay`.
Flutter has no SVG filter. Ship one tiled noise PNG and draw it with `BlendMode.overlay` at 0.16.

### Type

| Role | Font | Weight |
|---|---|---|
| Display and headings | Bricolage Grotesque | 600, 700 |
| Body and UI | Hanken Grotesk | 400, 500, 600 |

Both are SIL OFL, so they can be bundled. Neither is Inter or Instrument Serif. Bundle the files. Do not load them from Google Fonts at runtime.

| Token | Size / weight | Tracking | Use |
|---|---|---|---|
| `display-xl` | 56 / 700, line 1 | -0.03em | PC home hero title |
| `display-l` | 52 / 700, line 1 | -0.03em | PC details title |
| `display-m` | 42 / 700, line 1 | -0.03em | Mobile home hero title |
| `title-l` | 40 / 700 | -0.03em | Mobile details title, PC watchlist title |
| `title-m` | 36 / 700 | -0.03em | Mobile watchlist title |
| `brand` | 26 / 700 | -0.02em | "Kitsu" wordmark |
| `section` | 22 / 600 | -0.01em | Section heading |
| `player-title` | 24 PC, 20 mobile / 700 | -0.01em | Player header |
| `body-l` | 16 / 400 to 600 | 0 | Buttons, rows, tabs |
| `body` | 15 / 400 to 600 | 0 | Cards, nav items, synopsis (line 1.45) |
| `caption` | 14 / 400 to 600 | 0 | Meta, "See all", poster badge |
| `nav-label` | 12 / 500 (600 active) | 0 | Mobile nav label |

Minimum size is 12. There are no all-caps labels.

### Spacing

Base unit 4. Values used: 2, 3, 4, 6, 8, 10, 12, 14, 16, 18, 20, 24, 28, 32, 36, 40, 48, 56.

| Use | Value |
|---|---|
| Mobile page padding | 16 |
| PC page padding | 32 |
| Mobile card gap | 12 (row), 20 (column) |
| PC grid gap | 16 (home), 20 x 16 (watchlist) |
| Section heading to content | 12 to 14 |
| PC sidebar | 232 wide, padding 28 x 16 |
| Details columns (PC) | gap 40, releases column 340 |
| Touch target minimum | 44 x 44 |

### Radius

| Token | Value | Use |
|---|---|---|
| `r-bar` | 2 to 3 | Progress bars |
| `r-s` | 10 | Sidebar item, search field, episode thumb |
| `r-m` | 12 | Buttons, release card |
| `r-l` | 14 | Poster |
| `r-xl` | 18 | PC hero card |
| `r-nav` | 22 | Mobile nav bar |

No radius goes above 22, and none is a full pill.

### Motion

| Token | Value | Use |
|---|---|---|
| `fast` | 120 ms, ease-out | Link hover (opacity 0.85), press |
| `press` | scale 0.97 | Pressed state on links and buttons |
| `screen` | 200 ms, ease-out | Screen change (fade and 8 px slide) |
| `controls` | 160 ms, ease-out | Player controls show and hide |

No bounce, spring or overshoot. Honor reduced motion by dropping slides and keeping fades.

### Icons

Line icons, 24 grid, 2 stroke, round caps and joins. Sizes: 16 (in button), 20 (sidebar), 24 (nav, top bar), 26 (PC back), 32 to 64 (player).
Set: home, search, bookmark (watchlist), sliders (settings), back chevron, play, pause, skip back, skip forward, next episode, fullscreen.
One icon pack for both apps. Copy the prototype paths.

## 3. Design rules (plan section 8)

1. Brief, clear wording with no redundant text.
2. Icons only, no emoji.
3. oklch colors, grainy gradients, snappy animation.
4. No Inter, no Instrument Serif.
5. None of these: purple gradients, gradient text, glow, glossy blobs, pill corners, stat banners, tiny all-caps labels, icon boxes, bouncing animation.
6. Not everything centered. Align to the left edge. Center only the player transport controls.
7. Both apps stay visually matched: same colors, spacing and type.

Notes for the build:
- Flutter: `Color` has no oklch. Convert tokens to sRGB at build time from `tokens.json`. Do not hand-convert.
- The nav blur on mobile is a frosted bar, not a glow. Keep it.
- Seeders and sizes are data, not stat banners. Keep them as plain text in the release row.

## 4. Shared components

Each component has one spec. The PC and mobile versions differ only in size.

### Poster card
Cover (2:3 on PC grid, 140 x 200 in the home rail, 230 high in the mobile watchlist grid) with radius 14, grain, a bottom scrim, a badge at bottom left, and the title below at 15 / 600.
Badge text: episode (`Ep 5`) on Home, `Ep n of N` in Watchlist. Optional progress bar along the bottom edge.

| State | Look |
|---|---|
| Default | As above |
| Hover (PC) | Opacity 0.85 |
| Pressed | Scale 0.97 |
| Focus (keyboard) | 2 px `accent` outline, 2 px offset |
| Loading | Flat `field` block with no title text |
| No cover | Poster fallback gradient, title over the art |
| Watchlist, in progress | Progress bar visible |
| Watchlist, planned or dropped | Progress bar hidden |

### Progress bar
Track `track`, fill `accent`. Heights: 3 (episode thumb), 4 (poster, hero, mobile player), 5 (PC player). Radius 2 to 3. Fill width is `position / duration`, clamped 0 to 100.

| State | Look |
|---|---|
| Empty | Track only |
| Partial | Fill width set |
| Finished | Full fill. Row note reads "Watched" |
| Seekable (player) | Thumb appears while dragging. Hit area 44 high |

### Episode row
Height 80 (mobile) or 84 (PC). Thumb 120 x 68 (mobile) or 128 x 72 (PC), radius 10, with a 3 px progress bar. Title at 16 / 600 and a note at 14 `text-muted`. PC rows have a bottom divider.
Note forms: `24 min`, `24 min · 10 min watched`, `Watched`.

| State | Look |
|---|---|
| Default | As above |
| In progress | Progress bar and "watched" note |
| Finished | Full bar, "Watched" |
| Current | Title in `accent` |
| Not aired | Title and note `text-muted`, air date as note, not tappable |
| Hover, pressed, focus | Same as poster card |

### Release row
A card with radius 12, padding 14 x 16, 1 px border. Line 1: quality (16 / 600). Line 2: size and seeders (14, `text-muted`).

| State | Look |
|---|---|
| Default | Border `border-card`, transparent fill |
| Selected | Border `accent`, fill `raised` |
| Best match | Pre-selected. Sorted by quality, then seeders |
| Few seeders | Seeder count in `text-muted`. No warning color |
| Loading | Three flat blocks |
| Empty | One line: "No releases found" |
| Error | One line with the cause, and a Retry link |

The list is empty until a provider exists. The empty state must look finished.

### Nav
- **PC sidebar:** 232 wide. Items: Home, Search, Watchlist, Settings. Each item is 44 high, radius 10, 20 px icon and a label at 15.
- **Mobile bottom bar:** floating, 64 high, inset 12 from the sides and 16 from the bottom, radius 22, frosted. Items: Home, Watchlist, Settings. Icon over a 12 px label. Search is a 44 px icon at the top right of Home.

| State | Look |
|---|---|
| Inactive | `text-muted`, weight 500 |
| Active | `accent`, weight 600. PC adds `selected` fill |
| Hover (PC) | Opacity 0.85 |
| Pressed | Scale 0.97 |
| Hidden | Not shown in the player or details (back button instead) |

The bar floats over content. Scroll areas get 96 px bottom padding so nothing hides behind it.

### Tab row (watchlist status)
Four tabs: Watching, Planned, Completed, Dropped. Text only, 16, 2 px underline on the active tab, gap 22 (mobile) or 28 (PC). Inactive `text-muted`, active `accent` at 600.

### Buttons
- **Primary:** 48 high (52 on mobile details), radius 12, `accent` fill, `on-accent` text, 16 / 600, optional 16 px leading icon.
- **Secondary:** same size, 1 px `outline` border, 16 / 500.
- States: pressed scale 0.97, hover opacity 0.85, disabled opacity 0.4, loading replaces the label with a 16 px spinner.

## 5. Screens and navigation

### PC (1280 x 800 reference, minimum 960 wide)

Layout: sidebar (232) on the left, content on the right.

| Screen | Content | Goes to |
|---|---|---|
| Home | Search field (480 wide), hero card "Continue watching" with Resume and Details, "Airing this week" six-column grid, "Popular" grid below | Resume: Player. Details button, poster: Details. Search field: Search |
| Search | Field, filter row (season, year, genre, format), result grid (six columns) | Result: Details |
| Details | Hero (300 high): back, title, meta, synopsis, "Watch episode n", "Add to list". Below: Episodes (left), Releases for the chosen episode (right, 340), Where to watch links | Episode or release: Player. Back: previous screen |
| Watchlist | Title, status tabs, poster grid (six columns) | Poster: Details |
| Player | Full window. Top: back, title, episode and quality. Center: back 10, play and pause, forward 10. Bottom: time, seek bar, duration; Subtitles, Audio, Speed, Next episode, Fullscreen | Back: Details. Next episode: Player |
| Settings | Theme, playback options (default subtitle language, default audio language, auto-play next), data (export, import) | None |

The sidebar is visible on Home, Search, Watchlist, Settings and Details. It is hidden in the Player.
Reference prototype shows the sidebar on Details too.

### Mobile (390 x 844, player 844 x 390)

Layout: one column, floating bottom bar on Home, Watchlist and Settings.

| Screen | Content | Goes to |
|---|---|---|
| Home | Hero (450 high) with title, resume and details, "Airing this week" horizontal rail (140 x 200 posters), "Popular" rail. Search icon top right | Resume: Player. Poster: Details. Search icon: Search |
| Search | Field at the top, filter chips scroll row, result grid (two columns) | Result: Details |
| Details | Hero (360 high) with back and add-to-list icons, title, meta, synopsis. Buttons, then Episodes list. Releases open in a bottom sheet after an episode tap | Episode: sheet, then Player. Back: previous |
| Watchlist | Title, status tabs, two-column poster grid | Poster: Details |
| Player | Landscape. Same layout as PC, scaled. No fullscreen button. Tap toggles controls | Back: Details |
| Settings | Same list as PC | None |

Search, Settings and the mobile releases sheet are not in the prototype. They reuse the components above. Review them in phase 7 and 8.

### Flow

```
Home ──poster / Details──> Details ──episode / release──> Player
 │  ^                       │  ^                            │
 │  └──────── back ─────────┘  └───────── back ─────────────┘
 ├──search──> Search ──result──> Details
 ├──Resume──────────────────────────────> Player
Watchlist ──poster──> Details
Settings
```

Player to Player is the Next episode action. Android back goes to the previous screen in this graph.

## 6. Data each screen needs from the Rust core

Types are core types. The UIs only call the functions. Names are proposals for phase 2 to 4.
Rust is the only place that holds logic: sorting, caching, progress math, "best release" choice.

Core types:

```
AnimeSummary { id, title, cover_url, cover_color, format, episodes, status, score, season, year }
AnimeDetails { summary, banner_url, synopsis, genres, next_airing: Option<Airing>,
               episode_list: Vec<EpisodeInfo>, external_links: Vec<ExternalLink> }
EpisodeInfo { number, title: Option, duration_min, thumb_url: Option, aired: bool }
Airing { episode, airs_at }
ExternalLink { site, url }
WatchEntry { anime: AnimeSummary, status, episodes_watched, updated_at }
Progress { anime_id, episode, position_s, duration_s, finished, watched_at }
ContinueItem { anime: AnimeSummary, episode, position_s, duration_s }
Candidate { label, quality, size_bytes, seeders, magnet }   // from SourceProvider
```

| Screen | Core calls | Fields shown |
|---|---|---|
| Home | `continue_watching() -> Option<ContinueItem>`, `airing_this_week() -> Vec<AiringItem>`, `popular(page) -> Vec<AnimeSummary>` | Hero: title, cover, episode, minutes left, progress. Cards: cover, title, episode |
| Search | `search(query, filters, page) -> Vec<AnimeSummary>` | Cover, title, format, year, score |
| Details | `anime_details(id) -> AnimeDetails`, `watch_entry(id) -> Option<WatchEntry>`, `episode_progress(id) -> Vec<Progress>`, `set_status(id, status)`, `remove_from_list(id)`, `releases(id, episode) -> Vec<Candidate>` | Title, format, episode count, airing status, synopsis, episode rows with progress, releases, links |
| Watchlist | `watchlist(status) -> Vec<WatchEntry>`, `progress_summary(ids) -> Vec<Progress>` | Cover, title, `Ep n of N`, progress bar |
| Player | `open_stream(anime_id, episode, source) -> StreamHandle { url, resume_s }`, `save_progress(anime_id, episode, position_s, duration_s)`, `next_episode(anime_id, episode) -> Option<u32>`, `finish_episode(anime_id, episode)` | Local stream URL, resume position, title, episode, quality. Tracks come from the player, not the core |
| Settings | `get_setting(key)`, `set_setting(key, value)`, `export_history(path)`, `import_history(path)` | Theme, subtitle language, audio language, auto-play next |

Notes:
- `releases` calls `SourceProvider::search`. Phase 3 to 4 ship an empty `SeisenProvider`, so it returns an empty list and the UI shows the empty state.
- `external_links` feeds "Where to watch".
- Every AniList call goes through the SQLite `cache`. The UI never knows if data is cached.
- Finished state is set by the core when position passes 90% of duration. The UI only reports position.
- Errors come back as one `CoreError` with a short message and a kind (`Network`, `RateLimited`, `NotFound`, `Storage`). Each screen shows one line plus Retry.

## 7. Screen states

Every data screen has four states, drawn with the same components.

| State | Look |
|---|---|
| Loading | Flat `field` blocks in the layout shape. No spinners except in buttons |
| Empty | One line of text and one action. Watchlist: "Nothing here yet", with a Search link |
| Error | One line with the cause, and Retry |
| Offline | Cached data stays visible. A single line at the top: "Offline. Showing saved data" |

## 8. Mobile patterns added later

- **Floating capsule nav** (`lib/widgets/nav_bar.dart`): replaces the 22 radius bar on mobile by request. 68 high, 16 side margin, 12 bottom, fully rounded. Tabs: Anime, Movies, TV Shows, Settings. The selected tab sits in a darker capsule with a `accent` icon and label; the change takes 200 ms ease-out, no bounce. Scroll areas leave `navClearance` at the bottom.
- **Browse page** (`lib/widgets/browse_page.dart`): used by Anime, Movies and TV Shows. A full-bleed trending hero carousel (cover art, title, meta, red Details button, dots), then two lists side by side of compact cards (46 x 66 poster, title, year and score), then horizontal poster shelves.
- **Details** (`lib/screens/details.dart`): banner, poster, title, chips, red Play button, synopsis with Read more, episode rows, Related and You may also like shelves. Shows the summary at once and fills the rest in. Every play action goes through `playEpisode` in `lib/playback.dart`.
- **Errors**: `friendly()` in `lib/core.dart` extracts only the core's message. Failed loads show one line and Try again. Loading uses flat blocks.
