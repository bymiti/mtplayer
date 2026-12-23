//! Turns key presses and mouse movement into fingers on the screen. It knows nothing about
//! Windows or Android, so every rule can be tested on its own.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::keymap::{Binding, KeyMap, Point};

/// One change of one finger.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Touch {
    pub finger: i32,
    pub at: Point,
    pub down: bool,
}

/// How far a mouse-look finger may travel before it is lifted and put back.
const LOOK_REACH: f32 = 0.2;
const TURBO_PERIOD: Duration = Duration::from_millis(50);

/// The state of one key map while it is used.
pub struct Mapper {
    map: KeyMap,
    /// Screen width divided by height, so that a stick moves the same distance every way.
    aspect: f32,
    pressed: BTreeSet<Key>,
    /// The fingers that touch the screen. A finger's number is its binding's index plus one.
    fingers: BTreeMap<i32, Point>,
    cursor: Point,
    looking: bool,
    turbo_at: Duration,
}

impl Mapper {
    pub fn new(map: KeyMap, aspect: f32) -> Self {
        Self {
            map,
            aspect,
            pressed: BTreeSet::new(),
            fingers: BTreeMap::new(),
            cursor: Point { x: 0.5, y: 0.5 },
            looking: false,
            turbo_at: Duration::ZERO,
        }
    }

    pub fn map(&self) -> &KeyMap {
        &self.map
    }

    /// Whether mouse look is on.
    pub fn is_looking(&self) -> bool {
        self.looking
    }

    fn put(&mut self, finger: i32, at: Point, out: &mut Vec<Touch>) {
        let at = at.clamped();
        self.fingers.insert(finger, at);
        out.push(Touch {
            finger,
            at,
            down: true,
        });
    }

    fn lift(&mut self, finger: i32, out: &mut Vec<Touch>) {
        if let Some(at) = self.fingers.remove(&finger) {
            out.push(Touch {
                finger,
                at,
                down: false,
            });
        }
    }

    /// Handles a key. Returns `None` when the map doesn't use it, so that it can go to
    /// Android as a normal key.
    pub fn key(&mut self, key: Key, down: bool) -> Option<Vec<Touch>> {
        let known = self.pressed.contains(&key);
        if !down && !known {
            // It went down before this map was in use.
            return None;
        }
        let uses = |b: &Binding| b.keys().contains(&key);
        if !self.map.bindings.iter().any(uses) {
            return None;
        }
        let mut out = Vec::new();
        if down {
            // Windows repeats a held key.
            if known {
                return Some(out);
            }
            self.pressed.insert(key);
        } else {
            self.pressed.remove(&key);
        }
        for (index, binding) in self.map.bindings.clone().iter().enumerate() {
            if uses(binding) {
                self.apply(index as i32 + 1, binding, down, &mut out);
            }
        }
        Some(out)
    }

    fn apply(&mut self, finger: i32, binding: &Binding, down: bool, out: &mut Vec<Touch>) {
        match binding {
            Binding::Tap { at, .. } if down => self.put(finger, *at, out),
            Binding::Skill { at, radius, .. } if down => {
                self.put(finger, *at, out);
                self.put(finger, self.aimed(*at, *radius), out);
            }
            Binding::Tap { .. } | Binding::Skill { .. } => self.lift(finger, out),
            Binding::Look { .. } if down => {
                self.looking = !self.looking;
                if !self.looking {
                    self.lift(finger, out);
                }
            }
            Binding::Look { .. } => {}
            Binding::Stick {
                up,
                left,
                down,
                right,
                at,
                radius,
            } => {
                let held = |key: &Key| f32::from(u8::from(self.pressed.contains(key)));
                let (x, y) = (held(right) - held(left), held(down) - held(up));
                if x == 0.0 && y == 0.0 {
                    return self.lift(finger, out);
                }
                // Games only see a joystick move if the finger first lands on its centre.
                if !self.fingers.contains_key(&finger) {
                    self.put(finger, *at, out);
                }
                self.put(finger, self.offset(*at, x, y, *radius), out);
            }
        }
    }

    /// The point `radius` away from `at` in a direction.
    fn offset(&self, at: Point, x: f32, y: f32, radius: f32) -> Point {
        let length = x.hypot(y).max(f32::EPSILON);
        Point {
            x: at.x + x / length * radius / self.aspect,
            y: at.y + y / length * radius,
        }
    }

    /// Where a skill at `at` points: the cursor's direction and distance from the middle of
    /// the screen, where most games keep the player. Half a screen height is full strength.
    fn aimed(&self, at: Point, radius: f32) -> Point {
        let x = (self.cursor.x - 0.5) * self.aspect;
        let y = self.cursor.y - 0.5;
        let strength = (x.hypot(y) / 0.5).min(1.0);
        self.offset(at, x, y, radius * strength)
    }

    /// Follows the mouse cursor, which aims every skill that is held.
    pub fn cursor(&mut self, cursor: Point) -> Vec<Touch> {
        self.cursor = cursor;
        let mut out = Vec::new();
        for (index, binding) in self.map.bindings.clone().iter().enumerate() {
            let finger = index as i32 + 1;
            if let Binding::Skill { at, radius, .. } = binding
                && self.fingers.contains_key(&finger)
            {
                self.put(finger, self.aimed(*at, *radius), &mut out);
            }
        }
        out
    }

    /// Turns the view by a mouse movement, given as a share of the screen height.
    pub fn look(&mut self, dx: f32, dy: f32) -> Vec<Touch> {
        let mut out = Vec::new();
        if !self.looking || (dx == 0.0 && dy == 0.0) {
            return out;
        }
        let found = self.map.bindings.iter().enumerate().find_map(|(i, b)| {
            if let Binding::Look {
                at, sensitivity, ..
            } = b
            {
                Some((i as i32 + 1, *at, *sensitivity))
            } else {
                None
            }
        });
        let Some((finger, home, sensitivity)) = found else {
            return out;
        };
        let start = match self.fingers.get(&finger) {
            Some(at) => *at,
            None => {
                self.put(finger, home, &mut out);
                home
            }
        };
        let next = Point {
            x: start.x + dx * sensitivity / self.aspect,
            y: start.y + dy * sensitivity,
        };
        self.put(finger, next, &mut out);
        let far = (next.x - home.x).abs() > LOOK_REACH || (next.y - home.y).abs() > LOOK_REACH;
        if far || next != next.clamped() {
            // The next movement starts from the middle again, like a thumb would.
            self.lift(finger, &mut out);
        }
        out
    }

    /// Keeps turbo keys tapping. Call it often, with a clock that only moves forward.
    pub fn tick(&mut self, now: Duration) -> Vec<Touch> {
        let mut out = Vec::new();
        if now < self.turbo_at + TURBO_PERIOD {
            return out;
        }
        self.turbo_at = now;
        for (index, binding) in self.map.bindings.clone().iter().enumerate() {
            let finger = index as i32 + 1;
            if let Binding::Tap {
                key,
                at,
                turbo: true,
            } = binding
                && self.pressed.contains(key)
            {
                if self.fingers.contains_key(&finger) {
                    self.lift(finger, &mut out);
                } else {
                    self.put(finger, *at, &mut out);
                }
            }
        }
        out
    }

    /// Lifts every finger and forgets every key.
    pub fn release_all(&mut self) -> Vec<Touch> {
        self.pressed.clear();
        self.looking = false;
        let mut out = Vec::new();
        for finger in self.fingers.keys().copied().collect::<Vec<_>>() {
            self.lift(finger, &mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> Key {
        Key::from_name(name).unwrap()
    }

    fn at(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    fn mapper() -> Mapper {
        let bindings = vec![
            Binding::Stick {
                up: key("W"),
                left: key("A"),
                down: key("S"),
                right: key("D"),
                at: at(0.2, 0.7),
                radius: 0.1,
            },
            Binding::Tap {
                key: key("Space"),
                at: at(0.9, 0.8),
                turbo: false,
            },
            Binding::Look {
                toggle: key("`"),
                at: at(0.6, 0.5),
                sensitivity: 1.0,
            },
            Binding::Skill {
                key: key("Q"),
                at: at(0.8, 0.6),
                radius: 0.1,
            },
            Binding::Tap {
                key: key("J"),
                at: at(0.7, 0.9),
                turbo: true,
            },
        ];
        Mapper::new(KeyMap { bindings }, 2.0)
    }

    fn near(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4
    }

    #[test]
    fn a_tap_holds_one_finger_and_ignores_key_repeat() {
        let mut m = mapper();
        let down = m.key(key("Space"), true).unwrap();
        assert_eq!((down.len(), down[0].finger, down[0].down), (1, 2, true));
        assert_eq!(m.key(key("Space"), true), Some(vec![]));
        assert!(!m.key(key("Space"), false).unwrap()[0].down);
        assert_eq!(m.key(key("Space"), false), None);
        assert_eq!(m.key(key("K"), true), None);
    }

    #[test]
    fn a_stick_lands_on_its_centre_then_moves_and_lifts_with_the_last_key() {
        let mut m = mapper();
        let start = m.key(key("W"), true).unwrap();
        assert!(near(start[0].at, at(0.2, 0.7)));
        assert!(near(start[1].at, at(0.2, 0.6)));
        let diagonal = m.key(key("D"), true).unwrap();
        assert_eq!(diagonal.len(), 1);
        let step = 0.1 / 2f32.sqrt();
        assert!(near(diagonal[0].at, at(0.2 + step / 2.0, 0.7 - step)));
        let right = m.key(key("W"), false).unwrap();
        assert!(near(right[0].at, at(0.25, 0.7)));
        assert!(!m.key(key("D"), false).unwrap()[0].down);
    }

    #[test]
    fn fingers_of_different_keys_are_held_together() {
        let mut m = mapper();
        m.key(key("W"), true);
        let jump = m.key(key("Space"), true).unwrap();
        assert_ne!(jump[0].finger, 1);
        assert_eq!(m.release_all().len(), 2);
        assert_eq!(m.release_all(), vec![]);
    }

    #[test]
    fn mouse_look_drags_and_starts_again_at_its_reach() {
        let mut m = mapper();
        assert_eq!(m.look(0.1, 0.0), vec![]);
        m.key(key("`"), true);
        m.key(key("`"), false);
        assert!(m.is_looking());
        let first = m.look(0.1, 0.0);
        assert!(near(first[0].at, at(0.6, 0.5)) && near(first[1].at, at(0.65, 0.5)));
        let far = m.look(0.4, 0.0);
        assert!(!far.last().unwrap().down);
        assert!(near(m.look(0.0, 0.01)[0].at, at(0.6, 0.5)));
        let off = m.key(key("`"), true).unwrap();
        assert!(!off[0].down && !m.is_looking());
    }

    #[test]
    fn a_skill_follows_the_cursor_until_release() {
        let mut m = mapper();
        m.cursor(at(0.5, 0.0));
        let cast = m.key(key("Q"), true).unwrap();
        assert!(near(cast[1].at, at(0.8, 0.5)));
        assert!(near(m.cursor(at(0.5, 0.75))[0].at, at(0.8, 0.65)));
        assert!(!m.key(key("Q"), false).unwrap()[0].down);
        assert_eq!(m.cursor(at(0.1, 0.1)), vec![]);
    }

    #[test]
    fn turbo_taps_until_the_key_is_released() {
        let mut m = mapper();
        m.key(key("J"), true);
        let ms = Duration::from_millis;
        assert!(!m.tick(ms(50))[0].down);
        assert_eq!(m.tick(ms(60)), vec![]);
        assert!(m.tick(ms(100))[0].down);
        m.key(key("J"), false);
        assert_eq!(m.tick(ms(200)), vec![]);
    }
}
