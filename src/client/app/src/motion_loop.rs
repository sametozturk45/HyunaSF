//! The part of a motion that is gone through several times before the motion ends: the archer's repeated shot draws
//! and lets go once per pass (`Group LoopData` of a `.msa`, `CActorInstance::CurrentMotionProcess`).
//!
//! Pure arithmetic between two clocks: the seconds since the motion began, and the place in the clip that shows then.

/// The repeated part of a motion and how often it is gone through.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionLoop {
    /// Where in the clip the part begins and ends, in seconds.
    start_seconds: f32,
    end_seconds: f32,
    /// At least 1: the motion as it is.
    pass_count: u32,
}

impl MotionLoop {
    /// A motion played from its beginning to its end.
    pub const NONE: Self = Self { start_seconds: 0.0, end_seconds: 0.0, pass_count: 1 };

    /// The part from `start_seconds` to `end_seconds`, `pass_count` times. A part without a length is not repeated.
    pub fn new(start_seconds: f32, end_seconds: f32, pass_count: u32) -> Self {
        if start_seconds >= 0.0 && end_seconds > start_seconds && end_seconds.is_finite() { Self { start_seconds, end_seconds, pass_count: pass_count.max(1) } } else { Self::NONE }
    }

    /// The same part, gone through `pass_count` times.
    pub fn with_pass_count(self, pass_count: u32) -> Self {
        Self::new(self.start_seconds, self.end_seconds, pass_count)
    }

    fn pass_seconds(&self) -> f32 {
        self.end_seconds - self.start_seconds
    }

    /// Seconds the passes after the first add to the motion.
    pub fn added_seconds(&self) -> f32 {
        (self.pass_count - 1) as f32 * self.pass_seconds()
    }

    /// The place in the clip to show `elapsed_seconds` after the motion began.
    pub fn clip_seconds(&self, elapsed_seconds: f32) -> f32 {
        if self.pass_count == 1 || elapsed_seconds <= self.end_seconds {
            return elapsed_seconds;
        }
        let passes_done = ((elapsed_seconds - self.start_seconds) / self.pass_seconds()).floor().min((self.pass_count - 1) as f32);
        elapsed_seconds - passes_done * self.pass_seconds()
    }

    /// When, after the motion began, it comes to the place `clip_seconds` of the clip: once per pass for a place in
    /// the repeated part, once for every other.
    pub fn moments_of(&self, clip_seconds: f32) -> impl Iterator<Item = f32> + use<> {
        let is_repeated = (self.start_seconds..=self.end_seconds).contains(&clip_seconds);
        let (first_pass, pass_count) = match clip_seconds {
            _ if is_repeated => (0, self.pass_count),
            seconds if seconds < self.start_seconds => (0, 1),
            _ => (self.pass_count - 1, 1),
        };
        let pass_seconds = self.pass_seconds();
        (first_pass..first_pass + pass_count).map(move |pass| clip_seconds + pass as f32 * pass_seconds)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/motion_loop.rs"]
mod tests;
