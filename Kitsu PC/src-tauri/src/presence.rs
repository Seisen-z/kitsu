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

impl Presence {
    /// Shows `details` (the title) and `state` (the episode), with the clock started at `started_at` (unix seconds).
    pub fn show(&self, details: &str, state: &str, image: Option<&str>, started_at: Option<i64>) {
        let mut slot = self.client.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            let mut client = DiscordIpcClient::new(APP_ID);
            if client.connect().is_err() {
                return;
            }
            *slot = Some(client);
        }
        let Some(client) = slot.as_mut() else { return };

        let mut assets = Assets::new().small_image("kitsu").small_text("Kitsu");
        assets = match image {
            Some(url) => assets.large_image(url).large_text(details),
            None => assets.large_image("kitsu").large_text("Kitsu"),
        };
        let mut activity = Activity::new().details(details).state(state).assets(assets);
        if let Some(t) = started_at {
            activity = activity.timestamps(Timestamps::new().start(t));
        }
        // A closed Discord makes the send fail. Forget the connection so the next call reconnects.
        if client.set_activity(activity).is_err() {
            *slot = None;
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
