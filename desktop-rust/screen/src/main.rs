#![windows_subsystem = "windows"]
//! What the desktop tools do on this computer's own screen: take a part of it as a picture, pick a colour, measure,
//! read text, change the hosts file.
//! Each start does one of these and ends with it.

mod canvas;
mod capture;
mod card;
mod color;
mod editor;
mod hint;
mod hosts;
mod lens;
mod marks;
mod ocr;
mod overlay;
mod picture;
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
    card::close_others();
    let mut take = || {
        tool.before();
        Shot::take()
    };
    // Started by its key it has nothing to put away. Then the picture comes before the overlay, which would close an
    // open menu.
    let early = away.none().then(&mut take);
    let before = unsafe { GetForegroundWindow() };
    // There already is one: this was a second click.
    let Some(overlay) = Overlay::open() else {
        return false;
    };
    away.put();
    let Some(shot) = early.unwrap_or_else(take) else {
        away.back();
        drop(overlay);
        system::problem(NO_SHOT);
        return false;
    };
    let done = overlay.run(&shot, tool);
    // Before the overlay goes, as long as this program may still bring windows to the front.
    if away.none() {
        // Pasting goes on where the user was.
        unsafe { SetForegroundWindow(before) };
    } else if !done {
        away.back();
    }
    done
}

fn capture(mut away: Away) {
    let mut capture = capture::Capture::default();
    look(&mut capture, &mut away);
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
    let word = |place: usize| words.get(place).map(String::as_str).unwrap_or_default();
    match word(0) {
        "capture" => {
            // For a menu that was used to start it and is still closing.
            if let Ok(wait) = word(1).parse() {
                thread::sleep(Duration::from_millis(wait));
            }
            capture(Away::new(tools));
        }
        "color" => pick_color(Away::new(tools)),
        "ruler" => {
            look(&mut ruler::Ruler::default(), &mut Away::new(tools));
        }
        "text" => read_text(Away::new(tools)),
        "hosts" => {
            let place = words.iter().position(|word| word == "--file");
            let file = place.and_then(|place| words.get(place + 1));
            editor::run(&tools, file.map(Into::into));
        }
        editor::HELPER => std::process::exit(editor::helper(word(1), word(2))),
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
        assert_eq!(tools.len(), 5);
        for tool in tools {
            let job = format!("\n        \"{}\" => ", tool.split('"').next().unwrap());
            assert!(include_str!("main.rs").contains(&job), "{job}");
        }
    }

    #[test]
    fn windows_are_named_by_their_handles() {
        let words = ["color", "--tools", "12,0x3,34", "--file", "56"].map(String::from);
        let numbers = |name| {
            let list = handles(&words, name).into_iter();
            list.map(|handle| handle as usize).collect::<Vec<_>>()
        };
        assert_eq!(numbers("--tools"), [12, 34]);
        assert_eq!(numbers("--file"), [56]);
        assert!(numbers("--other").is_empty());
    }
}
