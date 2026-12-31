//! How often to draw, following the frame rate of the rutty windows that are attached.
//!
//! rutty keeps its rate in a small file and names it in `RUTTY_FPS_FILE`: "120 cap" for a rate
//! that was asked for, "165 display" for the display's own, "0 display" for no limit.
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// Draw once output has paused for this long...
    pub quiet: Duration,
    /// ...or has waited for this long...
    pub max_delay: Duration,
    /// ...but never sooner than this after the last time.
    pub gap: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Pace {
            quiet: crate::background_jobs::RENDER_QUIET_PERIOD,
            max_delay: crate::background_jobs::RENDER_MAX_DELAY,
            gap: Duration::ZERO,
        }
    }
}

/// Faster than this no terminal shows anything, and programs' redraws would be cut in half.
const FASTEST: f32 = 1000.0;
/// How long a rate is trusted before looking again.
const TRUST: Duration = Duration::from_millis(100);

impl Pace {
    fn parse(text: &str) -> Option<Pace> {
        let (fps, kind) = text.trim().split_once(' ')?;
        let fps = fps.parse::<f32>().ok().filter(|f| f.is_finite() && *f >= 0.0)?;
        let fps = if fps == 0.0 { FASTEST } else { fps.clamp(1.0, FASTEST) };
        let frame = Duration::from_secs_f32(1.0 / fps);
        let default = Pace::default();
        let max_delay = default.max_delay.min(frame);
        Some(Pace {
            quiet: default.quiet.min(max_delay * 2 / 3),
            max_delay,
            gap: if kind == "cap" { frame } else { Duration::ZERO },
        })
    }

    /// Everyone gets the same drawing, so the fastest window decides.
    fn fastest(self, other: Pace) -> Pace {
        Pace {
            quiet: self.quiet.min(other.quiet),
            max_delay: self.max_delay.min(other.max_delay),
            gap: self.gap.min(other.gap),
        }
    }
}

struct Attached {
    pid: i32,
    file: Option<PathBuf>,
}

struct Known {
    clients: Vec<Attached>,
    pace: Option<(Instant, Pace)>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known {
    clients: Vec::new(),
    pace: None,
});

/// The rate file of the terminal that a client runs in.
#[cfg(target_os = "linux")]
fn rate_file(pid: i32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let env = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    let name = env
        .split(|b| *b == 0)
        .find_map(|v| v.strip_prefix(b"RUTTY_FPS_FILE="))?;
    Some(std::ffi::OsStr::from_bytes(name).into())
}

/// A client has connected. It is forgotten once its process is gone.
#[cfg(target_os = "linux")]
pub fn connected(stream: &interprocess::local_socket::Stream) {
    use std::os::fd::{AsFd, AsRawFd};
    let interprocess::local_socket::Stream::UdSocket(stream) = stream;
    let mut peer = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            stream.as_fd().as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut peer as *mut _ as *mut libc::c_void,
            &mut size,
        )
    };
    if result != 0 || peer.pid <= 0 {
        return;
    }
    let file = rate_file(peer.pid);
    let mut known = KNOWN.lock().unwrap();
    known.clients.retain(|c| c.pid != peer.pid);
    known.clients.push(Attached { pid: peer.pid, file });
    known.pace = None;
}

#[cfg(not(target_os = "linux"))]
pub fn connected(_stream: &interprocess::local_socket::Stream) {}

pub fn current(now: Instant) -> Pace {
    let mut known = KNOWN.lock().unwrap();
    if let Some((since, pace)) = known.pace {
        if now.saturating_duration_since(since) < TRUST {
            return pace;
        }
    }
    known
        .clients
        .retain(|c| std::path::Path::new(&format!("/proc/{}", c.pid)).exists());
    let read = |c: &Attached| {
        let text = std::fs::read_to_string(c.file.as_ref()?).ok()?;
        Pace::parse(&text)
    };
    let pace = known
        .clients
        .iter()
        .map(|c| read(c).unwrap_or_default())
        .reduce(Pace::fastest)
        .unwrap_or_default();
    known.pace = Some((now, pace));
    pace
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates() {
        let ms = |s: &str| {
            let p = Pace::parse(s).unwrap();
            [p.quiet, p.max_delay, p.gap].map(|d| (d.as_secs_f32() * 1e4).round() / 10.0)
        };
        assert_eq!(ms("60 display"), [4.0, 6.0, 0.0]); // as without rutty
        assert_eq!(ms("250 display"), [2.7, 4.0, 0.0]);
        assert_eq!(ms("0 display"), [0.7, 1.0, 0.0]);
        assert_eq!(ms("30 cap\n"), [4.0, 6.0, 33.3]);
        assert_eq!(ms("500 cap"), [1.3, 2.0, 2.0]);
        assert_eq!(ms("9999 cap"), [0.7, 1.0, 1.0]);
        for bad in ["", "60", "x cap", "-1 cap", "inf cap"] {
            assert_eq!(Pace::parse(bad), None);
        }
    }

    #[test]
    fn the_fastest_window_decides() {
        let [slow, fast] = ["30 cap", "500 cap"].map(|s| Pace::parse(s).unwrap());
        assert_eq!(slow.fastest(fast), fast);
        assert_eq!(slow.fastest(Pace::default()), Pace::default());
    }
}
