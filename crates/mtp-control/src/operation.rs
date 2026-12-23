//! Recorded operations: the touches of a session with their times, to be played again.

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::mapper::Touch;
use crate::{Error, Result};

/// One touch and when it happened, in milliseconds after the recording started.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub ms: u64,
    #[serde(flatten)]
    pub touch: Touch,
}

/// A recording.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    pub steps: Vec<Step>,
}

impl Operation {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).map_err(|e| Error::file(path, e))?;
        serde_json::from_str(&text).map_err(|e| Error::file(path, e))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|e| Error::file(folder, e))?;
        }
        let text = serde_json::to_string(self).expect("a recording serializes");
        fs::write(path, text).map_err(|e| Error::file(path, e))
    }

    pub fn push(&mut self, at: Duration, touches: &[Touch]) {
        let ms = at.as_millis() as u64;
        self.steps
            .extend(touches.iter().map(|touch| Step { ms, touch: *touch }));
    }

    /// Ends the recording. A finger that is still down is lifted, so that playing it never
    /// leaves one on the screen.
    pub fn finish(&mut self, at: Duration) {
        let mut held = Vec::<Touch>::new();
        for step in &self.steps {
            held.retain(|touch| touch.finger != step.touch.finger);
            if step.touch.down {
                held.push(step.touch);
            }
        }
        for touch in &mut held {
            touch.down = false;
        }
        self.push(at, &held);
    }
}

/// Plays an operation from its start.
pub struct Player {
    operation: Operation,
    next: usize,
    started: Duration,
}

impl Player {
    pub fn new(operation: Operation, now: Duration) -> Self {
        Self {
            operation,
            next: 0,
            started: now,
        }
    }

    /// The touches that are due by now. `None` once everything has been played.
    pub fn due(&mut self, now: Duration) -> Option<Vec<Touch>> {
        let steps = &self.operation.steps[self.next..];
        if steps.is_empty() {
            return None;
        }
        let elapsed = now.saturating_sub(self.started).as_millis() as u64;
        let due: Vec<_> = steps
            .iter()
            .take_while(|step| step.ms <= elapsed)
            .map(|step| step.touch)
            .collect();
        self.next += due.len();
        Some(due)
    }

    /// Stops early. Returns what lifts the fingers that are down.
    pub fn stop(self) -> Vec<Touch> {
        let mut played = Operation {
            steps: self.operation.steps[..self.next].to_vec(),
        };
        played.finish(Duration::ZERO);
        played.steps[self.next..].iter().map(|s| s.touch).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Point;

    fn touch(finger: i32, down: bool) -> Touch {
        let at = Point { x: 0.25, y: 0.5 };
        Touch { finger, at, down }
    }

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    fn sample() -> Operation {
        let mut operation = Operation::default();
        operation.push(ms(0), &[touch(1, true)]);
        operation.push(ms(100), &[touch(2, true)]);
        operation.push(ms(150), &[touch(1, false)]);
        operation.finish(ms(200));
        operation
    }

    #[test]
    fn a_recording_lifts_held_fingers_and_survives_a_save() {
        let operation = sample();
        assert_eq!(operation.steps.len(), 4);
        assert_eq!(operation.steps[3].touch, touch(2, false));
        let path = tempfile::tempdir().unwrap().path().join("a/b.json");
        operation.save(&path).unwrap();
        assert_eq!(Operation::load(&path).unwrap(), operation);
    }

    #[test]
    fn playing_keeps_the_times_and_ends() {
        let mut player = Player::new(sample(), ms(1000));
        assert_eq!(player.due(ms(1000)), Some(vec![touch(1, true)]));
        assert_eq!(player.due(ms(1050)), Some(vec![]));
        assert_eq!(player.due(ms(5000)).unwrap().len(), 3);
        assert_eq!(player.due(ms(5001)), None);
    }

    #[test]
    fn stopping_early_lifts_what_is_down() {
        let mut player = Player::new(sample(), ms(0));
        player.due(ms(120));
        assert_eq!(player.stop(), vec![touch(1, false), touch(2, false)]);
    }
}
