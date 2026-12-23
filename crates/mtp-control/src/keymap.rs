//! Key maps: which key touches which place. They are JSON files that people can edit and share.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::{Error, Result};

/// A place on the screen. Both go from 0 at the top left to 1 at the bottom right, so a map
/// fits every resolution of the same shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    /// Keeps the point on the screen.
    pub fn clamped(self) -> Self {
        Self {
            x: self.x.clamp(0.0, 0.999),
            y: self.y.clamp(0.0, 0.999),
        }
    }

    fn is_on_screen(self) -> bool {
        (0.0..=1.0).contains(&self.x) && (0.0..=1.0).contains(&self.y)
    }
}

/// What one key, or one group of keys, does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Binding {
    /// Holds a finger on `at` while the key is down. With `turbo` it taps quickly instead.
    Tap {
        key: Key,
        at: Point,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        turbo: bool,
    },
    /// Four keys that move an on-screen joystick. `radius` is a share of the screen height.
    Stick {
        up: Key,
        left: Key,
        down: Key,
        right: Key,
        at: Point,
        #[serde(default = "stick_radius")]
        radius: f32,
    },
    /// Drags from `at` towards the mouse cursor while the key is down, and casts on release.
    Skill {
        key: Key,
        at: Point,
        #[serde(default = "stick_radius")]
        radius: f32,
    },
    /// Turns mouse look on and off. Moving the mouse then drags a finger around `at`.
    Look {
        toggle: Key,
        at: Point,
        #[serde(default = "one")]
        sensitivity: f32,
    },
}

fn stick_radius() -> f32 {
    0.12
}

fn one() -> f32 {
    1.0
}

impl Binding {
    /// The keys this binding listens to.
    pub fn keys(&self) -> Vec<Key> {
        match self {
            Self::Tap { key, .. } | Self::Skill { key, .. } => vec![*key],
            Self::Stick {
                up,
                left,
                down,
                right,
                ..
            } => vec![*up, *left, *down, *right],
            Self::Look { toggle, .. } => vec![*toggle],
        }
    }

    /// Where the binding sits on the screen.
    pub fn at(&self) -> Point {
        match self {
            Self::Tap { at, .. }
            | Self::Stick { at, .. }
            | Self::Skill { at, .. }
            | Self::Look { at, .. } => *at,
        }
    }

    /// The short text that marks it on the screen.
    pub fn label(&self) -> String {
        match self {
            Self::Tap { key, turbo, .. } => format!("{key}{}", if *turbo { "*" } else { "" }),
            Self::Skill { key, .. } => format!("{key} aim"),
            Self::Look { toggle, .. } => format!("{toggle} look"),
            Self::Stick {
                up,
                left,
                down,
                right,
                ..
            } => format!("{up}{left}{down}{right}"),
        }
    }

    fn is_valid(&self) -> bool {
        let size = match self {
            Self::Tap { .. } => 1.0,
            Self::Stick { radius, .. } | Self::Skill { radius, .. } => *radius,
            Self::Look { sensitivity, .. } => *sensitivity,
        };
        self.at().is_on_screen() && size.is_finite() && size > 0.0 && size <= 20.0
    }
}

/// The key map of one game.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyMap {
    pub bindings: Vec<Binding>,
}

impl KeyMap {
    /// Reads a map. A file that doesn't exist yet is an empty map.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path).map_err(|e| Error::file(path, e))?;
        let map: Self = serde_json::from_str(&text).map_err(|e| Error::file(path, e))?;
        match map.bindings.iter().find(|b| !b.is_valid()) {
            Some(bad) => Err(Error::file(
                path,
                format!("{} has a place or size out of range", bad.label()),
            )),
            None => Ok(map),
        }
    }

    /// Writes the map.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|e| Error::file(folder, e))?;
        }
        let text = serde_json::to_string_pretty(self).expect("a key map serializes");
        fs::write(path, text).map_err(|e| Error::file(path, e))
    }

    /// Adds a binding, and drops every other one that uses one of its keys.
    pub fn put(&mut self, binding: Binding) {
        let keys = binding.keys();
        self.bindings
            .retain(|old| !old.keys().iter().any(|key| keys.contains(key)));
        self.bindings.push(binding);
    }

    /// Removes the binding closest to `point`, if one is near it.
    pub fn remove_near(&mut self, point: Point) -> Option<Binding> {
        let distance = |b: &Binding| (b.at().x - point.x).hypot(b.at().y - point.y);
        let (index, _) = self
            .bindings
            .iter()
            .enumerate()
            // Of two in the same place, the newer one is on top.
            .rev()
            .filter(|(_, b)| distance(b) < 0.06)
            .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))?;
        Some(self.bindings.remove(index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tap(name: &str, x: f32, y: f32) -> Binding {
        Binding::Tap {
            key: Key::from_name(name).unwrap(),
            at: Point { x, y },
            turbo: false,
        }
    }

    #[test]
    fn a_map_survives_a_save_and_a_missing_one_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("maps/game.json");
        assert_eq!(KeyMap::load(&path).unwrap(), KeyMap::default());
        let mut map = KeyMap::default();
        map.put(tap("Space", 0.9, 0.8));
        map.put(Binding::Look {
            toggle: Key::from_name("`").unwrap(),
            at: Point { x: 0.6, y: 0.5 },
            sensitivity: 1.5,
        });
        map.save(&path).unwrap();
        assert_eq!(KeyMap::load(&path).unwrap(), map);
    }

    #[test]
    fn a_hand_written_map_loads_and_a_wrong_one_names_its_problem() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.json");
        let write = |text: &str| fs::write(&path, text).unwrap();
        write(
            r#"{"bindings":[{"type":"stick","up":"W","left":"A","down":"S","right":"D","at":{"x":0.2,"y":0.7}}]}"#,
        );
        assert_eq!(KeyMap::load(&path).unwrap().bindings[0].label(), "WASD");
        for (key, x, problem) in [("Foo", "0.5", "Foo"), ("Q", "7", "out of range")] {
            write(&format!(
                r#"{{"bindings":[{{"type":"tap","key":"{key}","at":{{"x":{x},"y":0.5}}}}]}}"#
            ));
            let error = KeyMap::load(&path).unwrap_err().to_string();
            assert!(error.contains(problem), "{error}");
        }
    }

    #[test]
    fn a_key_has_one_binding_and_the_nearest_is_removed() {
        let mut map = KeyMap::default();
        map.put(tap("Q", 0.1, 0.1));
        map.put(tap("E", 0.5, 0.5));
        map.put(tap("Q", 0.52, 0.5));
        assert_eq!(map.bindings.len(), 2);
        assert_eq!(map.remove_near(Point { x: 0.9, y: 0.9 }), None);
        let removed = map.remove_near(Point { x: 0.53, y: 0.5 }).unwrap();
        assert_eq!(removed.label(), "Q");
    }
}
