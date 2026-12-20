//! core/api/tests/console.rs (v1.0)
//!
//! Headless coverage for the dev console (P2.4): the line editor (typing,
//! backspace, submit, history), the command registry (`usagi.console_cmd`
//! string keys, same-name replace), the eval seam driving the exact
//! production path (`features::console::eval`) against a real VM - expression
//! values, statements, `/commands` resolving State keys, and errors landing
//! in the buffer instead of killing the VM - and the print routing shim.
//! The key-toggle and overlay-draw paths are window-only (the example's
//! USAGI_CONSOLE_SMOKE self-run exercises them).

use crate::core::api::{setup_api, usagi_console};
use crate::features::console::{Console, eval};
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

fn boot(dev: bool) -> (Lua, Rc<RefCell<Console>>) {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let console = Rc::new(RefCell::new(Console::new()));
    usagi_console::register_console_api(&lua, &console, dev).unwrap();
    (lua, console)
}

fn last_line(console: &Console) -> String {
    console.lines().last().cloned().unwrap_or_default()
}

#[test]
fn typing_builds_a_line_and_enter_submits() {
    let mut c = Console::new();
    let mut typed = String::new();
    // Type "hp" through the editor (key ids: H=72, P=80), then Enter (257).
    for code in [72u32, 80, 257] {
        if let Some(line) = c.handle_keys(|k| k == code) {
            typed = line;
        }
    }
    assert_eq!(typed, "hp");
    assert_eq!(c.input(), "");
    assert!(c.lines().any(|l| l == "> hp"), "the prompt line is echoed");
}

#[test]
fn backspace_edits_and_history_recalls() {
    let mut c = Console::new();
    c.handle_keys(|k| k == 72 || k == 73); // "hi" typed
    assert_eq!(c.input(), "hi");
    c.handle_keys(|k| k == 259); // Backspace -> "h"
    assert_eq!(c.input(), "h");
    // Enter (same-frame typing works: type the missing i and submit).
    let submitted = c.handle_keys(|k| k == 73 || k == 257);
    assert_eq!(submitted.as_deref(), Some("hi"), "the full line submits");
    // Up recalls the submitted line verbatim.
    c.handle_keys(|k| k == 265);
    assert_eq!(c.input(), "hi");
    // Down past the newest entry clears the input.
    c.handle_keys(|k| k == 264);
    assert_eq!(c.input(), "");
}

#[test]
fn buffer_caps_at_two_hundred_lines() {
    let mut c = Console::new();
    for i in 0..250 {
        c.push_line(&format!("line {i}"));
    }
    let count = c.lines().count();
    assert_eq!(count, 200, "the cap drops the oldest");
    assert_eq!(c.lines().next().unwrap(), "line 50");
}

#[test]
fn eval_expression_prints_its_values() {
    let (lua, console) = boot(false);
    lua.load("State = { a = 7, b = 3 }").exec().unwrap();
    eval(&lua, &console, "State.a + State.b");
    assert_eq!(last_line(&console.borrow()), "10");
    eval(&lua, &console, "1, 'two'");
    assert_eq!(last_line(&console.borrow()), "1, two");
}

#[test]
fn eval_statement_runs_and_reports_ok() {
    let (lua, console) = boot(false);
    lua.load("State = { player = { hp = 10 } }").exec().unwrap();
    eval(&lua, &console, "State.player.hp = 99");
    let hp: i64 = lua.load("return State.player.hp").eval().unwrap();
    assert_eq!(hp, 99, "the assignment executed");
    assert_eq!(last_line(&console.borrow()), "ok");
}

#[test]
fn eval_error_lands_in_the_buffer_and_the_vm_survives() {
    let (lua, console) = boot(false);
    eval(&lua, &console, "error('boom')");
    // The error text is multiline (traceback tail lands as its own buffer
    // line) - check the whole buffer for the message.
    assert!(
        console.borrow().lines().any(|l| l.contains("boom")),
        "the error text surfaced"
    );
    // The VM still runs the next line fine.
    eval(&lua, &console, "2 + 2");
    assert_eq!(last_line(&console.borrow()), "4");
    assert!(lua.load("return 1").exec().is_ok(), "the VM survived");
}

#[test]
fn console_cmd_registers_and_resolves_state_keys() {
    let (lua, console) = boot(false);
    lua.load(
        "
        State = { heal = function(n) State.hp = tonumber(n) end, hp = 10 }
        usagi.console_cmd('heal', 'heal')
        ",
    )
    .exec()
    .unwrap();
    eval(&lua, &console, "/heal 99");
    let hp: i64 = lua.load("return State.hp").eval().unwrap();
    assert_eq!(hp, 99, "the command resolved State.heal at invocation time");
    // The buffer logged the run.
    assert!(
        console.borrow().lines().any(|l| l.contains("ran /heal")),
        "the command run is logged"
    );
}

#[test]
fn console_cmd_same_name_replaces() {
    let (lua, console) = boot(false);
    lua.load(
        "
        State = { one = function() State.v = 1 end, two = function() State.v = 2 end }
        usagi.console_cmd('go', 'one')
        usagi.console_cmd('go', 'two')
        ",
    )
    .exec()
    .unwrap();
    assert_eq!(
        console.borrow_mut().resolve_command("/go").unwrap().0,
        "two"
    );
    eval(&lua, &console, "/go");
    let v: i64 = lua.load("return State.v").eval().unwrap();
    assert_eq!(v, 2);
}

#[test]
fn unknown_command_errors_into_the_buffer() {
    let (lua, console) = boot(false);
    lua.load("State = {}").exec().unwrap();
    eval(&lua, &console, "/nope 3");
    let line = last_line(&console.borrow());
    assert!(
        line.contains("not a function") || line.contains("error"),
        "the miss surfaced: {line}"
    );
}

#[test]
fn console_cmd_validates_its_arguments() {
    let (lua, _console) = boot(false);
    let err = lua
        .load("usagi.console_cmd('1bad', 'x')")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("start with a letter"), "{err}");
    let err = lua
        .load("usagi.console_cmd('ok', '')")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("non-empty"), "{err}");
}

#[test]
fn print_routes_into_the_buffer_on_dev_builds() {
    let (lua, console) = boot(true);
    lua.load("print('hello', 'world')").exec().unwrap();
    assert!(
        console.borrow().lines().any(|l| l.contains("hello\tworld")),
        "the routed line is in the buffer"
    );
}

#[test]
fn print_stays_clean_on_release_builds() {
    let (lua, console) = boot(false);
    lua.load("print('quiet')").exec().unwrap();
    assert!(
        console.borrow().lines().next().is_none(),
        "no routing on release builds"
    );
}
