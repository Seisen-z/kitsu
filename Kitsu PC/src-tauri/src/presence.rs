//! Discord Rich Presence: shows what is playing on the user's Discord profile.
//! If Discord is not running, every call quietly does nothing.

use discord_rich_presence::activity::{Activity, Assets, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use std::sync::Mutex;

/// The Kitsu application on the Discord developer portal.
const APP_ID: &str = "1580550642756362282";

#[derive(Default)]
pub struct Presence {
    client: Mutex<Option<DiscordIpcClient>>,
}

/// Clamps/pads a string to Discord's 2..=128 byte requirement on valid UTF-8 boundaries.
fn fit_discord(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.len() < 2 {
        return format!("{trimmed: <2}");
    }
    if trimmed.len() <= 128 {
        return trimmed.to_string();
    }
    let mut end = 125;
    while !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &trimmed[..end])
}

impl Presence {
    /// Shows `details` (the title) and `state` (the episode), with the clock started at `started_at` (unix seconds).
    pub fn show(&self, details: &str, state: &str, image: Option<&str>, started_at: Option<i64>) {
        let mut slot = self.client.lock().unwrap_or_else(|e| e.into_inner());
        let details = fit_discord(details);
        let state = fit_discord(state);
        let build_activity = || {
            let mut assets = Assets::new().small_image("kitsu").small_text("Kitsu");
            assets = match image {
                Some(url) => assets.large_image(url).large_text(&details),
                None => assets.large_image("kitsu").large_text("Kitsu"),
            };
            let mut activity = Activity::new().details(&details).state(&state).assets(assets);
            if let Some(t) = started_at {
                activity = activity.timestamps(Timestamps::new().start(t));
            }
            activity
        };

        for _ in 0..2 {
            if slot.is_none() {
                let mut client = DiscordIpcClient::new(APP_ID);
                if client.connect().is_err() {
                    return;
                }
                *slot = Some(client);
            }
            if let Some(client) = slot.as_mut() {
                if client.set_activity(build_activity()).is_ok() {
                    return;
                }
                // A restarted Discord makes the send fail once; reconnect and retry once.
                *slot = None;
            }
        }
    }

    /// Removes the presence.
    pub fn clear(&self) {
        let mut slot = self.client.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut client) = slot.take() {
            let _ = client.clear_activity();
            let _ = client.close();
        }
    }
}
