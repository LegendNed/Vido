//! "Only buffer while a game runs": starts the buffer when a game runs and stops
//! it a minute after the game closes, whoever started it. Stopping it by hand
//! while a game runs keeps it stopped until that game closes.

use std::time::{Duration, Instant};

use super::{BufferState, Engine};

#[derive(Default)]
pub(super) struct GameBuffer {
    /// When the game was last seen running.
    last_seen: Option<Instant>,
    /// When the option was found on (a buffer already running then gets a minute too).
    since: Option<Instant>,
    /// The buffer was running at the last tick.
    was_running: bool,
    /// Stopped by hand during this game: not restarted until it closes.
    held: bool,
}

#[derive(Debug, PartialEq)]
enum BufferAction {
    Start,
    Stop,
}

impl GameBuffer {
    /// How long the buffer keeps running after the game closes (to save the end).
    const LINGER: Duration = Duration::from_secs(60);

    pub(super) fn tick(&mut self, engine: &Engine) {
        let s = engine.settings();
        if !s.capture.buffer_only_in_games || !s.first_run_completed {
            *self = Self::default();
            return;
        }
        let stopped = engine.status().state == BufferState::Stopped;
        let action = self.decide(
            Instant::now(),
            crate::games::game_running(),
            stopped,
            engine.is_recording(),
        );
        match action {
            // Low on space: the engine shows why; try again on the next tick.
            Some(BufferAction::Start) if engine.low_disk().is_some() => {
                self.was_running = false;
            }
            Some(BufferAction::Start) => match engine.start() {
                Ok(_) => tracing::info!("game running: buffer started"),
                Err(e) => {
                    tracing::warn!("buffer did not start: {}", e.message);
                    // Not a stop by hand.
                    self.was_running = false;
                }
            },
            Some(BufferAction::Stop) => {
                tracing::info!("no game for a minute: buffer stopped");
                engine.stop();
            }
            None => {}
        }
    }

    fn decide(
        &mut self,
        now: Instant,
        game: bool,
        stopped: bool,
        recording: bool,
    ) -> Option<BufferAction> {
        let since = *self.since.get_or_insert(now);
        let stopped_by_hand = self.was_running && stopped;
        self.was_running = !stopped;
        if game {
            self.last_seen = Some(now);
            if stopped_by_hand {
                self.held = true;
            }
            if stopped && !self.held {
                self.was_running = true;
                return Some(BufferAction::Start);
            }
            return None;
        }
        self.held = false;
        let idle_from = self.last_seen.map_or(since, |t| t.max(since));
        if !stopped && !recording && now.duration_since(idle_from) >= Self::LINGER {
            self.was_running = false;
            return Some(BufferAction::Stop);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_secs(3);

    #[test]
    fn game_buffer_stops_a_buffer_it_did_not_start() {
        let mut g = GameBuffer::default();
        let t0 = Instant::now();
        // Option turned on while buffering on the desktop: a minute's grace, then stop.
        assert_eq!(g.decide(t0, false, false, false), None);
        assert_eq!(g.decide(t0 + TICK, false, false, false), None);
        assert_eq!(
            g.decide(t0 + GameBuffer::LINGER, false, false, false),
            Some(BufferAction::Stop)
        );
        // A game starts: buffer on; it closes: off a minute later, not while recording.
        let t1 = t0 + Duration::from_secs(120);
        assert_eq!(g.decide(t1, true, true, false), Some(BufferAction::Start));
        assert_eq!(g.decide(t1 + TICK, true, false, false), None);
        let closed = t1 + 2 * TICK;
        assert_eq!(g.decide(closed, false, false, false), None);
        assert_eq!(
            g.decide(closed + GameBuffer::LINGER, false, false, true),
            None
        );
        assert_eq!(
            g.decide(closed + GameBuffer::LINGER + TICK, false, false, false),
            Some(BufferAction::Stop)
        );
    }

    #[test]
    fn game_buffer_respects_a_manual_stop_until_the_game_closes() {
        let mut g = GameBuffer::default();
        let t0 = Instant::now();
        assert_eq!(g.decide(t0, true, true, false), Some(BufferAction::Start));
        assert_eq!(g.decide(t0 + TICK, true, false, false), None);
        // Stopped by hand while playing: stays stopped.
        assert_eq!(g.decide(t0 + 2 * TICK, true, true, false), None);
        assert_eq!(g.decide(t0 + 3 * TICK, true, true, false), None);
        // The game closes, the next one starts the buffer again.
        assert_eq!(g.decide(t0 + 4 * TICK, false, true, false), None);
        assert_eq!(
            g.decide(t0 + 5 * TICK, true, true, false),
            Some(BufferAction::Start)
        );
    }
}
