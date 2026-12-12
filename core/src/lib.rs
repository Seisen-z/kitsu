//! Kitsu core. All app logic lives here; the PC and mobile UIs only call it.

pub mod anilist;
pub mod app;
pub mod cinema;
pub mod db;
pub mod downloads;
pub mod error;
pub mod link;
pub mod model;
pub mod opensubs;
pub mod play;
pub mod seisen;
mod chapters;
pub mod skip;
pub mod server;
pub mod source;
pub mod subtitles;
pub mod torrent;
pub mod torrentio;

pub use app::App;
pub use anilist::{AniList, CachedTransport, SearchFilters};
pub use db::{Db, ImportReport, SharedDb};
pub use error::{CoreError, ErrorKind};
pub use cinema::{is_cinema, Cinema, Kind as CinemaKind, Order as CinemaOrder};
pub use torrentio::TorrentioProvider;
pub use subtitles::{Cue, CuePage, SubTrack};
pub use skip::{skip_times, SkipTimes, Span};
pub use seisen::{HttpPages, Pages, SeisenProvider};
pub use link::{parse_link, Link};
pub use play::{AudioFallback, Playback, StreamHandle};
pub use server::{FileSource, HttpSource, StreamEntry, StreamServer, StreamSource};
pub use source::{releases, Candidate, SourceProvider};
pub use torrent::{TorrentEngine, TorrentSource};
