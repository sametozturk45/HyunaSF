//! How many frames the client draws per second, for the counter on screen. Pure: the times of the frames go in, so
//! it is tested without a clock.

use std::collections::VecDeque;

/// The rate is averaged over the frames of this many past seconds: long enough to be readable, short enough to
/// show a stutter.
const AVERAGING_SECONDS: f64 = 0.5;

/// Remembers when the recent frames were drawn.
#[derive(Debug, Clone, Default)]
pub struct FrameRateCounter {
    /// Times of the frames inside the averaging window, oldest first (seconds on any steady clock).
    frame_times: VecDeque<f64>,
}

impl FrameRateCounter {
    /// Notes that a frame is drawn at `now`.
    pub fn record_frame(&mut self, now: f64) {
        self.frame_times.push_back(now);
        // The newest frame older than the window stays: it marks where the window's first interval starts.
        while self.frame_times.len() > 2 && now - self.frame_times[1] >= AVERAGING_SECONDS {
            self.frame_times.pop_front();
        }
    }

    /// Frames per second over the recent frames; `None` until two frames were drawn.
    pub fn frames_per_second(&self) -> Option<f64> {
        let (first, last) = (self.frame_times.front()?, self.frame_times.back()?);
        let elapsed_seconds = last - first;
        (elapsed_seconds > 0.0).then(|| (self.frame_times.len() - 1) as f64 / elapsed_seconds)
    }

    /// Milliseconds between two frames on average; `None` until two frames were drawn.
    pub fn frame_milliseconds(&self) -> Option<f64> {
        self.frames_per_second().map(|frames_per_second| 1000.0 / frames_per_second)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/frame_rate_counter.rs"]
mod tests;
