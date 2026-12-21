//! The recovery's pages mirrored into a computer's browser: the server is
//! started as the recovery starts, the loop hands it the frame it last drew
//! while a browser waits for one, and what a browser clicks and presses is
//! acted on as the phone's own fingers and keys are.

use anyhow::Result;
use skyward_info::DeviceInfo;
use skyward_net::mirror::{Button, Input, Phase, Server};
use skyward_ui::app::{App, Effect, Key, Touch};
use skyward_ui::{Canvas, Fonts};
use std::os::fd::RawFd;
use std::sync::OnceLock;

/// The port the server is asked for first; it takes the next free one.
const PORT: u16 = 8080;

static SERVER: OnceLock<Server> = OnceLock::new();

/// Start the server, once. Nothing is started where one already runs or
/// where the port cannot be taken.
pub fn start() {
    if SERVER.get().is_some() {
        return;
    }
    match Server::start(skyward_net::mirror::token(), PORT) {
        Ok(server) => {
            let _ = skyward_sys::kmsg(&format!("the mirror serves on port {}", server.port()));
            let _ = SERVER.set(server);
        }
        Err(e) => {
            let _ = skyward_sys::kmsg(&format!("the mirror did not start: {e:#}"));
        }
    }
}

/// The port the server took, once it runs.
pub fn port() -> Option<u16> {
    SERVER.get().map(Server::port)
}

/// The token every request is held to, once the server runs: the advanced
/// page writes it into the address a browser is opened at.
pub fn token() -> Option<&'static str> {
    SERVER.get().map(Server::token)
}

/// Readable while a browser has asked for something, so that the loop
/// answers it at once.
pub fn fd() -> Option<RawFd> {
    SERVER.get().map(Server::fd)
}

/// Whether a browser was heard from lately: it keeps the phone awake while
/// it is looked at and worked.
pub fn watching() -> bool {
    SERVER.get().is_some_and(Server::watching)
}

/// Hand a browser waiting for a picture the frame the loop last drew, where
/// `drawn` says the pages drew it again since the last one. Nothing is done
/// at all while nobody waits.
pub fn show(frame: &Canvas, drawn: bool) -> Result<()> {
    let Some(server) = SERVER.get() else { return Ok(()) };
    if !server.wanted() {
        return Ok(());
    }
    // Drawing a whole screen as a PNG takes long, so a browser asking again
    // while nothing was drawn gets the picture handed out before.
    let png = if drawn || !server.has_frame() {
        let mut png = Vec::new();
        frame.write_png(&mut png)?;
        Some(png)
    } else {
        None
    };
    server.show(png);
    Ok(())
}

/// What a browser clicked and pressed, acted on as the phone's own fingers
/// and keys act on the pages; what the pages ask for in answer is the
/// caller's to carry out.
pub fn act(app: &mut App, fonts: &Fonts, info: &DeviceInfo, now: u64) -> Vec<Effect> {
    let mut effects = Vec::new();
    for input in SERVER.get().map(Server::take).unwrap_or_default() {
        // A finger on the dark panel lights nothing, and the browser is
        // looking at the panel: the power key lights it first, as it lights
        // the phone. A power press does that of its own.
        if !app.display_on() && !matches!(input, Input::Button(Button::Power)) {
            effects.extend(app.key(Key::Power, now));
        }
        match input {
            Input::Touch { phase: Phase::Down, x, y } => {
                // The page as it now stands is drawn before the finger
                // lands on it, as the phone's own panel draws it.
                app.frame(fonts, info);
                effects.extend(app.touch(Touch::Down(0, x, y), fonts, now));
            }
            Input::Touch { phase: Phase::Move, x, y } => effects.extend(app.touch(Touch::Move(0, x, y), fonts, now)),
            Input::Touch { phase: Phase::Up, .. } => effects.extend(app.touch(Touch::Up(0), fonts, now)),
            Input::Type(text) => effects.extend(app.typed_text(&text, now)),
            Input::Button(button) => {
                let key = match button {
                    Button::Back => Key::Back,
                    Button::Power => Key::Power,
                    Button::VolumeUp => Key::VolumeUp,
                    Button::VolumeDown => Key::VolumeDown,
                };
                effects.extend(app.key(key, now));
                effects.extend(app.key_up(key, now));
            }
        }
    }
    effects
}
