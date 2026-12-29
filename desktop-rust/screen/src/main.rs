#![windows_subsystem = "windows"]
//! What the desktop tools do on this computer's own screen: take a part of it as a picture, pick a colour, measure,
//! read text, keep a window in front.
//! Each start does one of these and ends with it.

mod canvas;
mod capture;
mod card;
mod color;
mod editor;
mod frame;
mod hint;
mod hosts;
mod lens;
mod marks;
mod ocr;
mod overlay;
mod picture;
mod pin;
mod ruler;
mod shot;
mod system;
mod text;
mod words;

use overlay::{Overlay, Tool};
use shot::Shot;
use std::{thread, time::Duration};
use system::Away;
use windows_sys::Win32::{Foundation::*, UI::HiDpi::*, UI::WindowsAndMessaging::*};

const NO_SHOT: &str = "没有截到屏幕的画面，请再点一次";

/// Lets a tool work over all screens. The windows of the dev tools come back when the user leaves it without a result.
fn look(tool: &mut dyn Tool, away: &mut Away) -> bool {
    // There already is one: this was a second click.
    let Some(overlay) = Overlay::open() else {
        return false;
    };
    away.put();
    let Some(shot) = Shot::take() else {
        away.back();
        drop(overlay);
        system::problem(NO_SHOT);
        return false;
    };
    let done = overlay.run(&shot, tool);
    if !done {
        // Before the overlay goes, as long as this program may still bring windows to the front.
        away.back();
    }
    done
}

/// `wait` is for a menu that was used to start it and is still closing.
fn capture(tools: Vec<HWND>, wait: Option<u64>) {
    let mut capture = capture::Capture::default();
    if tools.is_empty() {
        thread::sleep(Duration::from_millis(wait.unwrap_or_default()));
        // Started by its key: the picture comes before the overlay, which would close an open menu.
        card::close_others();
        capture.windows = capture::windows();
        let Some(shot) = Shot::take() else {
            return system::problem(NO_SHOT);
        };
        let before = unsafe { GetForegroundWindow() };
        let Some(overlay) = Overlay::open() else {
            return;
        };
        overlay.run(&shot, &mut capture);
        // Pasting goes on where the user was. Only while the overlay is there may this program say so.
        unsafe { SetForegroundWindow(before) };
    } else {
        card::close_others();
        look(&mut capture, &mut Away::new(tools));
    }
    if let Some(taken) = capture.taken {
        taken.show();
    }
}

fn pick_color(mut away: Away) {
    loop {
        let mut picker = color::Picker::default();
        if !look(&mut picker, &mut away) {
            return;
        }
        let Some(picked) = picker.picked else { return };
        if !picked.card().show(picked.at) {
            return;
        }
    }
}

fn read_text(mut away: Away) {
    loop {
        let mut reader = text::Reader::default();
        if !look(&mut reader, &mut away) {
            return;
        }
        let Some(found) = reader.found else { return };
        let at = found.at;
        if !found.card().show(at) {
            return;
        }
    }
}

/// `near` is the button that was clicked.
fn pin_window(near: HWND, tools: &[HWND]) {
    let mut under = RECT::default();
    unsafe {
        if GetWindowRect(near, &mut under) == 0 {
            let mut at = POINT::default();
            GetCursorPos(&mut at);
            under = canvas::area(at.x, at.y, 0, 0);
        }
    }
    let at = POINT {
        x: under.left,
        y: under.bottom,
    };
    let host = system::Host::new(at);
    let Some(window) = pin::choose(host.0, under, tools) else {
        return;
    };
    let card = pin::change(window, host.0);
    drop(host);
    card.show(at);
}

/// Handles of windows, as the dev tools write them.
fn handles(words: &[String], name: &str) -> Vec<HWND> {
    let place = words.iter().position(|word| word == name);
    let list = place.and_then(|place| words.get(place + 1));
    let list = list.map(String::as_str).unwrap_or_default().split(',');
    list.filter_map(|handle| handle.parse::<usize>().ok())
        .map(|handle| handle as HWND)
        .collect()
}

fn main() {
    // Real points of every screen, whatever its scale.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let words: Vec<String> = std::env::args().skip(1).collect();
    let tools = handles(&words, "--tools");
    let near = handles(&words, "--near");
    let word = |place: usize| words.get(place).map(String::as_str).unwrap_or_default();
    let window = || word(1).parse::<usize>().unwrap_or_default() as HWND;
    match word(0) {
        "capture" => capture(tools, word(1).parse().ok()),
        "color" => pick_color(Away::new(tools)),
        "ruler" => {
            look(&mut ruler::Ruler::default(), &mut Away::new(tools));
        }
        "text" => read_text(Away::new(tools)),
        "pin" => pin_window(near.first().copied().unwrap_or_default(), &tools),
        "hosts" => {
            let place = words.iter().position(|word| word == "--file");
            let file = place.and_then(|place| words.get(place + 1));
            editor::run(&tools, file.map(Into::into));
        }
        "frames" => frame::run(window()),
        editor::HELPER => std::process::exit(editor::helper(word(1), word(2))),
        pin::HELPER => std::process::exit(i32::from(!pin::helper(window(), word(2) == "1"))),
        _ => system::problem("请从“开发工具 → 更多工具”打开"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_has_its_job() {
        let text = include_str!("../../../desktop/dev-tools/text.json");
        let tools: Vec<_> = text.split("\"Tool\": \"").skip(1).collect();
        assert_eq!(tools.len(), 6);
        for tool in tools {
            let job = format!("\n        \"{}\" => ", tool.split('"').next().unwrap());
            assert!(include_str!("main.rs").contains(&job), "{job}");
        }
    }

    #[test]
    fn windows_are_named_by_their_handles() {
        let words = ["color", "--tools", "12,0x3,34", "--near", "56"].map(String::from);
        let numbers = |name| {
            let list = handles(&words, name).into_iter();
            list.map(|handle| handle as usize).collect::<Vec<_>>()
        };
        assert_eq!(numbers("--tools"), [12, 34]);
        assert_eq!(numbers("--near"), [56]);
        assert!(numbers("--other").is_empty());
    }
}
