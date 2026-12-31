//! What a pane does with a lot of output at once.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::Notify;
use zellij_utils::data::{BareKey, KeyModifier, KeyWithModifier};

/// Output kept for a scrolled pane in log mode before its program has to wait.
pub const MAX_HELD_BYTES: usize = 256 * 1024;
/// Lines taken from that output each time the reader gets to the end of what is there.
pub const CATCH_UP_LINES: usize = 200;
/// Jump mode shows the end once output has paused for this long...
pub const JUMP_QUIET: Duration = Duration::from_millis(20);
/// ...and this often if it never does.
pub const JUMP_MAX_DELAY: Duration = Duration::from_millis(500);
/// How often a waiting pane is looked at again, whatever else happens.
pub const RECHECK: Duration = Duration::from_millis(500);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    #[default]
    Live,
    /// Skip to the end of a big dump; what went by is in the scrollback.
    Jump,
    /// While scrolled, keep the place and lose nothing: the program waits when the buffer is
    /// full, and its output comes in as fast as the reader scrolls down.
    Log,
}

impl OutputMode {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "live" => Some(Self::Live),
            "jump" => Some(Self::Jump),
            "log" => Some(Self::Log),
            _ => None,
        }
    }
    /// The mode of new panes, set by the terminal that started the session.
    pub fn initial() -> Self {
        std::env::var("RUTTY_OUTPUT")
            .ok()
            .and_then(|name| Self::parse(&name))
            .unwrap_or_default()
    }
    pub fn next(self) -> Self {
        match self {
            Self::Live => Self::Jump,
            Self::Jump => Self::Log,
            Self::Log => Self::Live,
        }
    }
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Live => None,
            Self::Jump => Some("[jump]"),
            Self::Log => Some("[log]"),
        }
    }
}

/// rutty asks for a mode with keys nobody types: all four modifiers and a letter.
/// `Some(None)` means the next mode.
pub fn requested_by(key: &KeyWithModifier) -> Option<Option<OutputMode>> {
    let all = [
        KeyModifier::Ctrl,
        KeyModifier::Alt,
        KeyModifier::Shift,
        KeyModifier::Super,
    ];
    if !all.iter().all(|m| key.key_modifiers.contains(m)) {
        return None;
    }
    match key.bare_key {
        BareKey::Char('m') => Some(None),
        BareKey::Char('v') => Some(Some(OutputMode::Live)),
        BareKey::Char('j') => Some(Some(OutputMode::Jump)),
        BareKey::Char('l') => Some(Some(OutputMode::Log)),
        _ => None,
    }
}

lazy_static::lazy_static! {
    /// Terminals whose output nobody should read for now.
    static ref HELD: Mutex<HashMap<u32, Arc<Notify>>> = Mutex::new(HashMap::new());
}

pub fn set_held(terminal_id: u32, held: bool) {
    let mut all = HELD.lock().unwrap();
    if held {
        all.entry(terminal_id).or_default();
    } else if let Some(waiting) = all.remove(&terminal_id) {
        waiting.notify_one();
    }
}

pub fn held(terminal_id: u32) -> Option<Arc<Notify>> {
    HELD.lock().unwrap().get(&terminal_id).cloned()
}
