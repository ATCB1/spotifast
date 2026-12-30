//! Brings back the level Soloist was left at.
use super::OutputVolume;
use serde_json::Value;
use std::time::{Duration, Instant};

/// How long a restored level may go unconfirmed before it is asked for again.
const RESTORE_RETRY: Duration = Duration::from_secs(2);
/// How many times a player taking commands may ignore it before its level stands.
const RESTORE_TRIES: u32 = 5;
/// How long after a song starts a new level is Soloist's new audio stream,
/// not a listener. It reports one about 100 ms after `playing`.
const FRESH_STREAM: Duration = Duration::from_secs(2);

/// Spotify's player starts at a level of its own every launch, so the level
/// it was left at is kept here and given back once it can take a command.
///
/// Soloist also takes the volume of each audio stream it opens as its own,
/// even over `--initial-volume`: full on a new PipeWire stream, or whatever
/// the session manager restored (spotify/soloist#23). It opens one as a song
/// starts, so a level reported then is given the kept one back, not kept
/// (#1418). Joining a route that already runs, the stream has its volume told
/// only once pausing stops the route, so a full level then is the stream's
/// too (#1567).
#[derive(Default)]
pub(super) struct ListeningVolume {
    restored: bool,
    asked: Option<Instant>,
    tries: u32,
    status: String,
    /// Until when a new level is the new stream's, and whether it has been
    /// answered.
    fresh: Option<(Instant, bool)>,
    /// Whether that began with a pause: then only a full level is the
    /// stream's, which PipeWire holds there, and any other a listener's.
    paused: bool,
}
impl ListeningVolume {
    /// Returns the level to send, and whether the level to keep changed.
    pub fn observe(
        &mut self,
        message: &Value,
        ready: bool,
        output: &OutputVolume,
        now: Instant,
    ) -> (Option<u8>, bool) {
        let kind = message["type"].as_str();
        if let Some(status) = message["status"].as_str()
            && matches!(kind, Some("playback_state" | "playback_changed"))
        {
            // The stream may open while buffering, the level come after `playing`.
            let sounding = |status: &str| matches!(status, "playing" | "buffering");
            if sounding(status) && self.status != status {
                self.fresh = Some((now + FRESH_STREAM, false));
                self.paused = false;
            } else if sounding(&self.status) && !sounding(status) {
                self.fresh = Some((now + FRESH_STREAM, false));
                self.paused = true;
            }
            status.clone_into(&mut self.status);
        }
        if kind == Some("track_changed") {
            self.fresh = Some((now + FRESH_STREAM, false));
            self.paused = false;
        }
        if !matches!(kind, Some("playback_state" | "volume_changed")) {
            return (None, false);
        }
        let Some(percent) = message["volume"].as_u64().map(|v| v.min(100) as u8) else {
            return (None, false);
        };
        if !ready {
            return (None, false);
        }
        if self.restored
            && let Some((until, answered)) = self.fresh
            && now < until
            && (!self.paused || percent == 100)
            && let Some(wanted) = output.remembered().filter(|wanted| *wanted != percent)
        {
            // Heard at the kept level meanwhile; asked for it once.
            self.fresh = Some((until, true));
            return (if answered { None } else { Some(wanted) }, false);
        }
        if !self.restored {
            match output.remembered().filter(|wanted| *wanted != percent) {
                None => self.restored = true,
                Some(_) if self.tries >= RESTORE_TRIES => self.restored = true,
                Some(wanted) => {
                    if self
                        .asked
                        .is_some_and(|at| now.duration_since(at) < RESTORE_RETRY)
                    {
                        return (None, false);
                    }
                    self.asked = Some(now);
                    self.tries += u32::from(message["is_active"] == true);
                    return (Some(wanted), false);
                }
            }
        }
        (None, output.remember(percent))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(volume: u8) -> Value {
        json!({"type":"volume_changed", "volume":volume})
    }

    fn listening(volume: u8) -> Value {
        json!({"type":"playback_state", "volume":volume, "is_active":true})
    }

    #[test]
    fn soloist_comes_back_at_the_level_it_was_left_at() {
        let mut restore = ListeningVolume::default();
        let output = OutputVolume::default();
        output.remember(70);
        let now = Instant::now();
        // Nothing is sent before login, and its own start level isn't kept.
        assert_eq!(
            restore.observe(&listening(33), false, &output, now),
            (None, false)
        );
        assert_eq!(
            restore.observe(&listening(33), true, &output, now),
            (Some(70), false)
        );
        // A state from before the command changes nothing.
        assert_eq!(
            restore.observe(&listening(33), true, &output, now),
            (None, false)
        );
        assert_eq!(output.remembered(), Some(70));
        assert_eq!(
            restore.observe(&listening(70), true, &output, now),
            (None, false)
        );
        // From there on the level is followed, so a phone's change is kept.
        assert_eq!(
            restore.observe(&event(40), true, &output, now),
            (None, true)
        );
        assert_eq!(output.remembered(), Some(40));
    }

    #[test]
    fn a_first_run_keeps_soloists_level_and_a_deaf_player_is_not_fought() {
        let mut restore = ListeningVolume::default();
        let output = OutputVolume::default();
        let now = Instant::now();
        assert_eq!(
            restore.observe(&listening(33), true, &output, now),
            (None, true)
        );
        assert_eq!(output.remembered(), Some(33));

        let mut restore = ListeningVolume::default();
        output.remember(70);
        let mut sent = 0;
        for second in 0..60 {
            let at = now + Duration::from_secs(second);
            sent += usize::from(
                restore
                    .observe(&listening(33), true, &output, at)
                    .0
                    .is_some(),
            );
        }
        assert_eq!(sent, RESTORE_TRIES as usize);
        assert_eq!(output.remembered(), Some(33));
    }

    /// Soloist takes its new stream's full volume as a song starts (#1418).
    #[test]
    fn a_new_song_s_stream_does_not_turn_the_kept_level_up() {
        let mut restore = ListeningVolume::default();
        let output = OutputVolume::default();
        output.remember(40);
        let now = Instant::now();
        let paused =
            json!({"type":"playback_state", "status":"paused", "volume":40, "is_active":true});
        assert_eq!(restore.observe(&paused, true, &output, now), (None, false));
        let playing = json!({"type":"playback_changed", "status":"playing", "is_active":true});
        restore.observe(&playing, true, &output, now);
        let soon = now + Duration::from_millis(100);
        assert_eq!(
            restore.observe(&event(100), true, &output, soon),
            (Some(40), false)
        );
        assert_eq!(output.remembered(), Some(40));
        // A snapshot from before the command is held, not asked again.
        assert_eq!(
            restore.observe(&listening(100), true, &output, soon),
            (None, false)
        );
        assert_eq!(output.remembered(), Some(40));
        assert_eq!(
            restore.observe(&event(40), true, &output, soon),
            (None, false)
        );

        // The next song opens another stream.
        let next = now + Duration::from_secs(200);
        restore.observe(&json!({"type":"track_changed"}), true, &output, next);
        assert_eq!(
            restore.observe(&event(100), true, &output, next),
            (Some(40), false)
        );
        assert_eq!(output.remembered(), Some(40));

        // Later, a change made on a phone is the listener's and is kept.
        let later = next + FRESH_STREAM;
        assert_eq!(
            restore.observe(&event(70), true, &output, later),
            (None, true)
        );
        assert_eq!(output.remembered(), Some(70));
    }

    /// A stream that joined a running route has its full volume told by the
    /// pause that stops the route, long after the song started (#1567).
    #[test]
    fn pausing_does_not_turn_the_kept_level_up() {
        let mut restore = ListeningVolume::default();
        let output = OutputVolume::default();
        output.remember(52);
        let start = Instant::now();
        let status =
            |status: &str| json!({"type":"playback_changed", "status":status, "is_active":true});
        restore.observe(&listening(52), true, &output, start);
        restore.observe(&status("playing"), true, &output, start);
        let pause = start + Duration::from_secs(60);
        restore.observe(&status("paused"), true, &output, pause);
        let soon = pause + Duration::from_millis(40);
        assert_eq!(
            restore.observe(&event(100), true, &output, soon),
            (Some(52), false)
        );
        // A snapshot from before the command is held, not asked again.
        assert_eq!(
            restore.observe(&listening(100), true, &output, soon),
            (None, false)
        );
        assert_eq!(output.remembered(), Some(52));

        // A level chosen on a phone just after pausing is still kept.
        assert_eq!(
            restore.observe(&event(30), true, &output, soon),
            (None, true)
        );
        assert_eq!(output.remembered(), Some(30));
        // So is full volume, once the stream has settled.
        let later = pause + FRESH_STREAM;
        assert_eq!(
            restore.observe(&event(100), true, &output, later),
            (None, true)
        );
        assert_eq!(output.remembered(), Some(100));
    }

    #[test]
    fn an_idle_player_is_asked_until_it_plays() {
        let mut restore = ListeningVolume::default();
        let output = OutputVolume::default();
        output.remember(70);
        let now = Instant::now();
        let idle = json!({"type":"playback_state", "volume":33, "is_active":false});
        for minute in 0..30 {
            let at = now + Duration::from_secs(minute * 60);
            assert_eq!(restore.observe(&idle, true, &output, at).0, Some(70));
        }
        assert_eq!(output.remembered(), Some(70));
    }
}
