//! Spaces the window's frames out when the player limits the frame rate, so that the graphics card rests in
//! between. Pure: it is told the time and says when the next frame is due; the window waits for that moment.

use std::num::NonZeroU32;
use std::time::{Duration, Instant};

/// Says when the next frame may begin. Without a limit that is always at once.
#[derive(Debug, Clone, Default)]
pub struct FramePacer {
    /// When the next frame is due; `None` before the first one and while nothing limits the rate.
    next_frame_at: Option<Instant>,
}

impl FramePacer {
    /// A frame begins at `now`. The next one is due one interval after this one was due, not after it began: that
    /// way frames that begin a little late do not lower the rate. Time lost to a long frame is not caught up.
    pub fn frame_began(&mut self, now: Instant, limit: Option<NonZeroU32>) {
        self.next_frame_at = limit.map(|frames_per_second| {
            let interval = Duration::from_secs(1) / frames_per_second.get();
            (self.next_frame_at.unwrap_or(now) + interval).max(now)
        });
    }

    /// The moment to wait for before the next frame; `None` when it may begin at `now`.
    pub fn wait_until(&self, now: Instant) -> Option<Instant> {
        self.next_frame_at.filter(|next_frame_at| *next_frame_at > now)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/frame_pacer.rs"]
mod tests;
