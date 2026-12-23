//! What the keyboard and mouse do while an Android window has the focus: play with the key
//! map, edit it, record and replay, and copy everything to the mirrored instances.

use std::path::PathBuf;
use std::time::Duration;

use crate::Result;
use crate::key::Key;
use crate::keymap::{Binding, KeyMap, Point};
use crate::mapper::{Mapper, Touch};
use crate::operation::{Operation, Player};

/// The finger that the mouse itself moves. Key bindings count up from one.
const MOUSE_FINGER: i32 = 1000;
/// Added to a replayed finger, so that playing along doesn't disturb a replay.
const REPLAY_FINGERS: i32 = 2000;

/// Where a session's results go.
pub trait Sink {
    /// Touches for every instance.
    fn touches(&mut self, touches: &[Touch]);
    /// A plain key for the mirrored instances. The window in front already got it.
    fn mirrored_key(&mut self, linux_code: i32, down: bool);
}

/// The files a session works with.
pub struct Files {
    pub keymap: PathBuf,
    pub operation: PathBuf,
}

pub struct Session<S> {
    mapper: Mapper,
    aspect: f32,
    files: Files,
    sink: S,
    /// Whether keys are mapped. When off, they type.
    enabled: bool,
    editing: bool,
    show_overlay: bool,
    cursor: Point,
    dragging: bool,
    /// Plain keys that the mirrored instances hold.
    mirrored: Vec<i32>,
    shift: bool,
    ctrl: bool,
    /// A modifier that was pressed alone while editing binds itself on release.
    lone_modifier: bool,
    recording: Option<(Duration, Operation)>,
    player: Option<Player>,
    notice: String,
}

impl<S: Sink> Session<S> {
    pub fn new(files: Files, aspect: f32, sink: S) -> Result<Self> {
        let map = KeyMap::load(&files.keymap)?;
        let notice = if map.bindings.is_empty() {
            "No keys are mapped yet. Press F8 to add some."
        } else {
            ""
        };
        Ok(Self {
            mapper: Mapper::new(map, aspect),
            aspect,
            files,
            sink,
            enabled: true,
            editing: false,
            show_overlay: true,
            cursor: Point { x: 0.5, y: 0.5 },
            dragging: false,
            mirrored: Vec::new(),
            shift: false,
            ctrl: false,
            lone_modifier: false,
            recording: None,
            player: None,
            notice: notice.into(),
        })
    }

    /// Whether the mouse turns the view instead of moving the cursor.
    pub fn is_looking(&self) -> bool {
        self.mapper.is_looking()
    }

    /// The marks to draw over Android, and a line of text.
    pub fn overlay(&self) -> (Vec<(String, Point)>, String) {
        let visible = self.editing || (self.show_overlay && self.enabled);
        let marks = match visible {
            true => {
                let bindings = &self.mapper.map().bindings;
                bindings.iter().map(|b| (b.label(), b.at())).collect()
            }
            false => Vec::new(),
        };
        let text = if self.editing {
            "EDIT  point and press a key: tap   Ctrl+W: WASD stick   Ctrl+L: mouse look   \
             Shift+key: aimed skill   Ctrl+key: turbo   Delete: remove   F8: save"
        } else if self.recording.is_some() {
            "Recording. F9 stops."
        } else if self.player.is_some() {
            "Replaying. F10 stops."
        } else {
            &self.notice
        };
        (marks, text.to_string())
    }

    fn emit(&mut self, now: Duration, touches: &[Touch]) {
        if touches.is_empty() {
            return;
        }
        self.sink.touches(touches);
        if let Some((started, operation)) = &mut self.recording {
            operation.push(now - *started, touches);
        }
    }

    /// Handles a key or a mouse button. Returns whether Windows should keep it from the
    /// emulator window. `linux_code` is for keys that Android gets as they are.
    pub fn key(&mut self, now: Duration, key: Key, linux_code: Option<i32>, down: bool) -> bool {
        match key {
            Key::SHIFT => self.shift = down,
            Key::CTRL => self.ctrl = down,
            _ => {}
        }
        if [Key::F7, Key::F8, Key::F9, Key::F10, Key::F12].contains(&key) {
            if down {
                self.command(now, key);
            }
            return true;
        }
        if self.editing {
            self.edit(key, down);
            return true;
        }
        let mapped = match self.enabled {
            true => self.mapper.key(key, down),
            false => None,
        };
        if let Some(touches) = mapped {
            self.emit(now, &touches);
            return true;
        }
        if key == Key::MOUSE_LEFT {
            self.drag(now, down);
            return true;
        }
        if let Some(code) = linux_code {
            self.mirrored.retain(|held| *held != code);
            if down {
                self.mirrored.push(code);
            }
            self.sink.mirrored_key(code, down);
        }
        // A stray click would move the view, or open the emulator's own menu.
        self.is_looking() && linux_code.is_none()
    }

    fn command(&mut self, now: Duration, key: Key) {
        self.notice.clear();
        match key {
            Key::F7 => self.show_overlay = !self.show_overlay,
            Key::F8 => {
                self.release(now);
                self.editing = !self.editing;
                if !self.editing {
                    self.notice = match self.mapper.map().save(&self.files.keymap) {
                        Ok(()) => "Keys saved.".into(),
                        Err(error) => error.to_string(),
                    };
                }
            }
            Key::F9 => self.toggle_recording(now),
            Key::F10 => self.toggle_replay(now),
            _ => {
                self.release(now);
                self.enabled = !self.enabled;
                if !self.enabled {
                    self.notice = "Key mapping is off, so keys type. F12 turns it on.".into();
                }
            }
        }
    }

    fn toggle_recording(&mut self, now: Duration) {
        let Some((started, mut operation)) = self.recording.take() else {
            self.release(now);
            self.recording = Some((now, Operation::default()));
            return;
        };
        operation.finish(now - started);
        self.notice = match operation.save(&self.files.operation) {
            Ok(()) => format!("Recorded {} touches. F10 replays.", operation.steps.len()),
            Err(error) => error.to_string(),
        };
    }

    fn toggle_replay(&mut self, now: Duration) {
        if let Some(player) = self.player.take() {
            let touches = replayed(player.stop());
            self.emit(now, &touches);
            return;
        }
        match Operation::load(&self.files.operation) {
            Ok(operation) => self.player = Some(Player::new(operation, now)),
            Err(_) => self.notice = "Nothing is recorded yet. F9 records.".into(),
        }
    }

    fn edit(&mut self, key: Key, down: bool) {
        let modifier = key == Key::SHIFT || key == Key::CTRL;
        if modifier && down {
            self.lone_modifier = true;
            return;
        }
        // Other keys act when pressed, and a modifier when released with nothing in between.
        if down == modifier || (modifier && !self.lone_modifier) {
            return;
        }
        self.lone_modifier = false;
        let mut map = self.mapper.map().clone();
        let at = self.cursor;
        let named = |name| Key::from_name(name).expect("a known key name");
        if key == Key::DELETE {
            map.remove_near(at);
        } else if self.ctrl && key == named("W") {
            map.put(Binding::Stick {
                up: named("W"),
                left: named("A"),
                down: named("S"),
                right: named("D"),
                at,
                radius: 0.12,
            });
        } else if self.ctrl && key == named("L") {
            map.put(Binding::Look {
                toggle: named("`"),
                at,
                sensitivity: 1.0,
            });
        } else if self.shift && !modifier {
            map.put(Binding::Skill {
                key,
                at,
                radius: 0.12,
            });
        } else {
            let turbo = self.ctrl && !modifier;
            map.put(Binding::Tap { key, at, turbo });
        }
        self.mapper = Mapper::new(map, self.aspect);
    }

    fn drag(&mut self, now: Duration, down: bool) {
        if down == self.dragging {
            return;
        }
        // While looking, the cursor stands still and a click would hit the middle.
        if down && self.is_looking() {
            return;
        }
        self.dragging = down;
        self.emit_mouse(now, down);
    }

    fn emit_mouse(&mut self, now: Duration, down: bool) {
        let touch = Touch {
            finger: MOUSE_FINGER,
            at: self.cursor,
            down,
        };
        self.emit(now, &[touch]);
    }

    /// Follows the cursor over Android.
    pub fn cursor(&mut self, now: Duration, at: Point) {
        self.cursor = at.clamped();
        if self.editing {
            return;
        }
        if self.dragging {
            self.emit_mouse(now, true);
        }
        let touches = self.mapper.cursor(self.cursor);
        self.emit(now, &touches);
    }

    /// Turns the view by a mouse movement, given as a share of the screen height.
    pub fn look(&mut self, now: Duration, dx: f32, dy: f32) {
        let touches = self.mapper.look(dx, dy);
        self.emit(now, &touches);
    }

    /// Runs what depends on time: turbo keys and a replay.
    pub fn tick(&mut self, now: Duration) {
        let touches = self.mapper.tick(now);
        self.emit(now, &touches);
        if let Some(player) = &mut self.player {
            match player.due(now) {
                Some(touches) => self.emit(now, &replayed(touches)),
                None => self.player = None,
            }
        }
    }

    /// Lifts every finger the user holds, for example when the window loses the focus.
    pub fn release(&mut self, now: Duration) {
        let touches = self.mapper.release_all();
        self.emit(now, &touches);
        if self.dragging {
            self.drag(now, false);
        }
        for code in std::mem::take(&mut self.mirrored) {
            self.sink.mirrored_key(code, false);
        }
        (self.shift, self.ctrl) = (false, false);
    }

    /// Ends the session and lifts everything, also what a replay holds.
    pub fn close(mut self, now: Duration) -> S {
        self.release(now);
        if self.player.is_some() {
            self.toggle_replay(now);
        }
        self.sink
    }
}

fn replayed(mut touches: Vec<Touch>) -> Vec<Touch> {
    for touch in &mut touches {
        touch.finger += REPLAY_FINGERS;
    }
    touches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log {
        touches: Vec<Touch>,
        keys: Vec<(i32, bool)>,
    }

    impl Sink for Log {
        fn touches(&mut self, touches: &[Touch]) {
            self.touches.extend(touches);
        }
        fn mirrored_key(&mut self, code: i32, down: bool) {
            self.keys.push((code, down));
        }
    }

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    fn session(dir: &tempfile::TempDir) -> Session<Log> {
        let files = Files {
            keymap: dir.path().join("map.json"),
            operation: dir.path().join("operation.json"),
        };
        Session::new(files, 16.0 / 9.0, Log::default()).unwrap()
    }

    fn press(s: &mut Session<Log>, name: &str) {
        let key = Key::from_name(name).unwrap();
        assert!(s.key(ms(0), key, Some(1), true));
        s.key(ms(0), key, Some(1), false);
    }

    fn hold(s: &mut Session<Log>, modifier: Key, name: &str) {
        s.key(ms(0), modifier, None, true);
        press(s, name);
        s.key(ms(0), modifier, None, false);
    }

    #[test]
    fn keys_are_placed_in_the_editor_and_kept_for_the_next_session() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = session(&dir);
        press(&mut s, "F8");
        s.cursor(ms(0), Point { x: 0.2, y: 0.7 });
        hold(&mut s, Key::CTRL, "W");
        s.cursor(ms(0), Point { x: 0.9, y: 0.8 });
        press(&mut s, "Space");
        s.cursor(ms(0), Point { x: 0.7, y: 0.6 });
        hold(&mut s, Key::SHIFT, "Q");
        s.cursor(ms(0), Point { x: 0.5, y: 0.3 });
        s.key(ms(0), Key::SHIFT, None, true);
        s.key(ms(0), Key::SHIFT, None, false);
        press(&mut s, "R");
        press(&mut s, "Delete");
        press(&mut s, "F8");
        assert!(s.sink.touches.is_empty());

        let labels: Vec<_> = session(&dir).overlay().0.into_iter().map(|m| m.0).collect();
        assert_eq!(labels, ["WASD", "Space", "Q aim", "Shift"]);
    }

    #[test]
    fn the_mouse_and_mapped_keys_touch_while_other_keys_are_mirrored() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = session(&dir);
        press(&mut s, "F8");
        press(&mut s, "Space");
        press(&mut s, "F8");
        press(&mut s, "Space");
        assert_eq!(s.sink.touches.len(), 2);
        assert!(!s.key(ms(0), Key::from_name("K").unwrap(), Some(37), true));
        assert_eq!(s.sink.keys, [(37, true)]);
        assert!(s.key(ms(0), Key::MOUSE_LEFT, None, true));
        s.cursor(ms(0), Point { x: 0.1, y: 0.1 });
        s.release(ms(0));
        assert_eq!(s.sink.keys, [(37, true), (37, false)]);
        let mouse = &s.sink.touches[2..];
        assert_eq!(mouse.len(), 3);
        assert!(mouse[0].down && mouse[1].at.x == 0.1 && !mouse[2].down);

        press(&mut s, "F12");
        assert!(!s.key(ms(0), Key::from_name("Space").unwrap(), Some(57), true));
    }

    #[test]
    fn a_recording_replays_with_its_own_fingers() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = session(&dir);
        press(&mut s, "F10");
        assert!(s.overlay().1.contains("Nothing is recorded"));
        s.key(ms(100), Key::F9, None, true);
        s.key(ms(150), Key::MOUSE_LEFT, None, true);
        s.key(ms(200), Key::F9, None, true);
        s.release(ms(210));
        s.sink.touches.clear();

        s.key(ms(1000), Key::F10, None, true);
        s.tick(ms(1040));
        assert!(s.sink.touches.is_empty());
        s.tick(ms(1060));
        assert_eq!(s.sink.touches[0].finger, MOUSE_FINGER + REPLAY_FINGERS);
        let log = s.close(ms(1070));
        assert!(!log.touches.last().unwrap().down);
    }
}
