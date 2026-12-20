//! features/console.rs (v1.0)
//!
//! The dev console (docs/0003 P2.4): a Lua REPL over the game's globals,
//! toggled with Ctrl+Backquote (config `console_key` names the key; Ctrl is
//! fixed so a plain key never collides with game bindings). While open the
//! game's `_update` is paused (same gate as the pause menu; `_draw` keeps
//! running so the world stays visually alive behind the buffer) and typed
//! input is swallowed before it reaches Lua.
//!
//! Layering: this module is pure state + drawing - no Lua, no session
//! handles. The eval seam and the command resolution live in the frame loop
//! (`session/frame.rs`), which owns the `Lua` handle; the shared buffer
//! behind `print` routing is an `Rc<RefCell<Console>>` the API registration
//! (`api/usagi.rs`) closes over. Errors never escape: a bad line prints into
//! the buffer instead of ending the frame - the console must never kill the
//! session.
//!
//! Commands: `usagi.console_cmd(name, state_key)` stores STRING keys, not
//! closures (reload-safe re-binding): `/heal 99` resolves `State["heal"]` at
//! invocation time and calls it with the argument string. Typed input is
//! lowercase v1 (the input snapshot carries no shift state - documented).

use sola_raylib::prelude::*;
use std::collections::VecDeque;

/// Buffer capacity: the last 200 lines. Old lines drop as new ones arrive.
const BUFFER_CAP: usize = 200;

/// One frame's worth of typed keys -> text. Maps the engine's KEY_TABLE ids
/// to characters. Lowercase v1 (no shift state in the snapshot).
fn key_char(key: u32) -> Option<&'static str> {
    // Letters: KEY_A..KEY_Z are consecutive in raylib (32..90 range check by
    // name via the engine's key ids is overkill; raylib's KeyboardKey for
    // letters is A=65..Z=90, digits 48..57).
    let k = key;
    if (65..=90).contains(&k) {
        // Reuse a static table built once.
        LETTERS[(k - 65) as usize].into()
    } else if (48..=57).contains(&k) {
        DIGITS[(k - 48) as usize].into()
    } else {
        match k {
            32 => Some(" "),
            45 => Some("-"),
            46 => Some("."),
            47 => Some("/"),
            59 => Some(";"),
            61 => Some("="),
            91 => Some("["),
            93 => Some("]"),
            44 => Some(","),
            39 => Some("'"),
            96 => Some("`"),
            _ => None,
        }
    }
}

const LETTERS: [&str; 26] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
    "t", "u", "v", "w", "x", "y", "z",
];
const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];

/// The console state. Owned by the session behind `Rc<RefCell<>>` (the print
/// shim and the `usagi.console_cmd` closure share it with the frame loop).
pub struct Console {
    open: bool,
    input: String,
    buffer: VecDeque<String>,
    /// `(name, state_key)` pairs from `usagi.console_cmd`; string keys so a
    /// live reload re-binds them for free.
    commands: Vec<(String, String)>,
    history: Vec<String>,
    history_idx: Option<usize>,
}

impl Console {
    pub fn new() -> Self {
        Self {
            open: false,
            input: String::new(),
            buffer: VecDeque::with_capacity(BUFFER_CAP),
            commands: Vec::new(),
            history: Vec::new(),
            history_idx: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.input.clear();
            self.history_idx = None;
        }
    }

    /// Appends a line to the buffer (the `print` shim and eval results).
    /// Long lines truncate at 240 chars; the cap drops the oldest.
    pub fn push_line(&mut self, line: &str) {
        let line = if line.chars().count() > 240 {
            let mut s: String = line.chars().take(240).collect();
            s.push('…');
            s
        } else {
            line.to_string()
        };
        for part in line.lines() {
            self.buffer.push_back(part.to_string());
            while self.buffer.len() > BUFFER_CAP {
                self.buffer.pop_front();
            }
        }
    }

    /// Buffer snapshot for drawing (oldest first).
    pub fn lines(&self) -> impl Iterator<Item = &String> {
        self.buffer.iter()
    }

    /// `usagi.console_cmd(name, state_key)`: same name replaces in place.
    pub fn register_command(&mut self, name: &str, state_key: &str) {
        if let Some(slot) = self.commands.iter_mut().find(|(n, _)| n == name) {
            slot.1 = state_key.to_string();
        } else {
            self.commands
                .push((name.to_string(), state_key.to_string()));
        }
    }

    /// Resolves `/name rest` against the registered commands.
    /// `Some((state_key, rest))` when `name` matches.
    pub fn resolve_command(&self, line: &str) -> Option<(String, String)> {
        let rest = line.strip_prefix('/')?;
        let (name, args) = match rest.find(' ') {
            Some(i) => (&rest[..i], rest[i + 1..].to_string()),
            None => (rest, String::new()),
        };
        self.commands
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, key)| (key.clone(), args))
    }

    /// Feeds this frame's input snapshot into the line editor. `pressed` is
    /// the raw key id (the same ids `KEY_TABLE` wraps; the snapshot's
    /// `keys_pressed` bitmask already carries the edge). Returns the
    /// submitted line, if any. Control codes are raylib's stable key ids:
    /// ENTER 257/266, BACKSPACE 259, UP 265, DOWN 264.
    pub fn handle_keys<F>(&mut self, mut is_pressed: F) -> Option<String>
    where
        F: FnMut(u32) -> bool,
    {
        const KEY_KP_ENTER: u32 = 266;
        const KEY_ENTER: u32 = 257;
        const KEY_BACKSPACE: u32 = 259;
        const KEY_UP: u32 = 265;
        const KEY_DOWN: u32 = 264;
        // Printable range first (letters, digits, punctuation), so Enter in
        // the same frame submits the FULL typed line, not a prefix.
        for key in 32..=96u32 {
            if !is_pressed(key) {
                continue;
            }
            if let Some(c) = key_char(key) {
                self.input.push_str(c);
            }
        }
        // Control keys sit outside the printable range; they act on the
        // line the pass above just built.
        let mut submitted = None;
        for key in [KEY_ENTER, KEY_KP_ENTER, KEY_BACKSPACE, KEY_UP, KEY_DOWN] {
            if !is_pressed(key) {
                continue;
            }
            match key {
                KEY_ENTER | KEY_KP_ENTER => {
                    let line = self.input.clone();
                    self.push_line(&format!("> {line}"));
                    if !line.is_empty() {
                        self.history.push(line.clone());
                        submitted = Some(line);
                    }
                    self.input.clear();
                    self.history_idx = None;
                }
                KEY_BACKSPACE => {
                    self.input.pop();
                }
                KEY_UP => {
                    if !self.history.is_empty() {
                        let idx = match self.history_idx {
                            Some(i) => i.saturating_sub(1),
                            None => self.history.len() - 1,
                        };
                        self.history_idx = Some(idx);
                        self.input = self.history[idx].clone();
                    }
                }
                KEY_DOWN => {
                    if let Some(i) = self.history_idx {
                        if i + 1 < self.history.len() {
                            self.history_idx = Some(i + 1);
                            self.input = self.history[i + 1].clone();
                        } else {
                            self.history_idx = None;
                            self.input.clear();
                        }
                    }
                }
                _ => {}
            }
        }
        submitted
    }

    /// The current input line (for the caret draw).
    pub fn input(&self) -> &str {
        &self.input
    }
}

/// Draws the console overlay onto the RT, after `_draw`, in game pixels.
/// `caret_blink` gates the caret so it does not strobe at 60 Hz.
pub fn draw<D: RaylibDraw>(
    d: &mut D,
    console: &Console,
    font: &Font,
    res: (f32, f32),
    caret_on: bool,
) {
    let line_h = crate::core::assets::font::MONOGRAM_SIZE as f32;
    let max_lines = 9usize;
    let block_h = (max_lines as f32 + 1.0) * line_h + 8.0;
    let y0 = res.1 - block_h;
    // Backdrop over the game's own frame.
    d.draw_rectangle(
        0,
        y0 as i32,
        res.0 as i32,
        block_h as i32,
        Color::new(10, 10, 14, 220),
    );
    d.draw_rectangle(0, y0 as i32, res.0 as i32, 1, Color::new(90, 200, 120, 255));
    // Last `max_lines` buffer lines.
    let skip = console.buffer.len().saturating_sub(max_lines);
    let mut y = y0 + 4.0;
    for line in console.lines().skip(skip) {
        d.draw_text_ex(
            font,
            line,
            Vector2::new(4.0, y),
            line_h,
            0.0,
            Color::new(200, 205, 210, 255),
        );
        y += line_h;
    }
    // Input line with the caret.
    let prompt = format!("> {}{}", console.input(), if caret_on { "_" } else { " " });
    d.draw_text_ex(
        font,
        &prompt,
        Vector2::new(4.0, y0 + 4.0 + (max_lines as f32) * line_h),
        line_h,
        0.0,
        Color::new(255, 255, 255, 255),
    );
}

impl Default for Console {
    fn default() -> Self {
        Self::new()
    }
}

/// The eval seam (P2.4), free-standing so headless tests drive the exact
/// production path: an expression (compiles with `return ` prepended) prints
/// its values; a statement runs bare; `/name args` resolves the registered
/// command's State key and calls it with the argument string. Every failure
/// lands in the buffer - the console never kills the frame.
pub fn eval(lua: &mlua::Lua, console: &std::rc::Rc<std::cell::RefCell<Console>>, line: &str) {
    use mlua::prelude::*;
    let push = |text: String| console.borrow_mut().push_line(&text);
    let resolved = console.borrow().resolve_command(line).clone();
    if let Some((state_key, args)) = resolved {
        // State[key](args): resolve at invocation time (reload-safe keys).
        let chunk = format!(
            "local f = State and State[{state_key:?}] \
             if type(f) ~= 'function' then error('State.{state_key} is not a function (type: ' .. type(f) .. ')') end \
             return f({args:?})"
        );
        match lua.load(chunk).set_name("console-cmd").exec() {
            Ok(_) => push(format!(
                "ran /{} -> State[{}]",
                line.trim_start_matches('/').split(' ').next().unwrap_or(""),
                state_key
            )),
            Err(e) => push(format!("error: {e}")),
        }
        return;
    }
    // Expression first: `return <line>` compiles only for expressions.
    let expr = lua
        .load(format!("return {}", line))
        .set_name("console-eval")
        .into_function();
    if let Ok(f) = expr {
        match f.call::<LuaMultiValue>(()) {
            Ok(values) => {
                let parts: Vec<String> = values
                    .into_iter()
                    .map(|v| {
                        let tostring: LuaFunction = lua.globals().get("tostring").unwrap();
                        tostring.call::<String>(v).unwrap_or_else(|_| "?".into())
                    })
                    .collect();
                if parts.is_empty() {
                    push("nil".to_string());
                } else {
                    push(parts.join(", "));
                }
            }
            Err(e) => push(format!("error: {e}")),
        }
    } else {
        // Statement chunk.
        match lua.load(line.to_string()).set_name("console-eval").exec() {
            Ok(()) => push("ok".to_string()),
            Err(e) => push(format!("error: {e}")),
        }
    }
}
