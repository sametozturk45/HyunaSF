//! A value that is produced on a background thread: the pages show a skeleton while it loads, the value when it is
//! ready, or a readable message when it failed.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use eframe::egui;

pub enum Loadable<Value> {
    Loading(Receiver<Result<Value, String>>),
    Ready(Value),
    Failed(String),
}

impl<Value: Send + 'static> Loadable<Value> {
    /// Runs `work` on a new thread and asks for a repaint when it ends.
    pub fn spawn(ctx: &egui::Context, work: impl FnOnce() -> anyhow::Result<Value> + Send + 'static) -> Self {
        let (sender, receiver) = channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            // The receiver is gone only when the application is closing.
            let _ = sender.send(work().map_err(|error| format!("{error:#}")));
            repaint.request_repaint();
        });
        Self::Loading(receiver)
    }

    /// Moves from loading to ready / failed when the thread has finished; call once per frame.
    pub fn poll(&mut self) {
        if let Self::Loading(receiver) = self {
            match receiver.try_recv() {
                Ok(Ok(value)) => *self = Self::Ready(value),
                Ok(Err(message)) => *self = Self::Failed(message),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => *self = Self::Failed("Arka plandaki işlem beklenmedik biçimde sonlandı.".to_string()),
            }
        }
    }
}

impl<Value> Loadable<Value> {
    pub fn ready(&self) -> Option<&Value> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading(_))
    }

    pub fn failure(&self) -> Option<&str> {
        match self {
            Self::Failed(message) => Some(message),
            _ => None,
        }
    }
}

/// A value that is loaded again and again: the last good one stays on screen while the next one is on its way.
pub struct Refreshed<Value> {
    value: Option<Value>,
    pending: Option<Loadable<Value>>,
    problem: Option<String>,
    finished_at: Option<Instant>,
}

impl<Value> Default for Refreshed<Value> {
    fn default() -> Self {
        Self { value: None, pending: None, problem: None, finished_at: None }
    }
}

impl<Value: Send + 'static> Refreshed<Value> {
    /// Starts loading; an older attempt that is still running is forgotten.
    pub fn start(&mut self, ctx: &egui::Context, work: impl FnOnce() -> anyhow::Result<Value> + Send + 'static) {
        self.pending = Some(Loadable::spawn(ctx, work));
    }

    /// Takes a finished attempt; true when something new arrived.
    pub fn poll(&mut self) -> bool {
        let Some(pending) = &mut self.pending else { return false };
        pending.poll();
        match self.pending.take() {
            Some(Loadable::Ready(value)) => {
                self.value = Some(value);
                self.problem = None;
            }
            Some(Loadable::Failed(message)) => self.problem = Some(message),
            still_loading => {
                self.pending = still_loading;
                return false;
            }
        }
        self.finished_at = Some(Instant::now());
        true
    }
}

impl<Value> Refreshed<Value> {
    /// Nothing is on its way and the last attempt is at least `period` old (or there was none).
    pub fn is_due(&self, period: Duration) -> bool {
        self.pending.is_none() && self.finished_at.is_none_or(|finished| finished.elapsed() >= period)
    }

    pub fn value(&self) -> Option<&Value> {
        self.value.as_ref()
    }

    /// Why the last attempt failed; the value shown then is an older one.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    pub fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    /// Forgets everything (another subject was chosen).
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for(refreshed: &mut Refreshed<u32>) {
        while !refreshed.poll() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_failed_refresh_keeps_the_last_value() {
        let ctx = egui::Context::default();
        let mut refreshed = Refreshed::default();
        assert!(refreshed.is_due(Duration::from_secs(60)) && !refreshed.poll());
        refreshed.start(&ctx, || Ok(1));
        assert!(!refreshed.is_due(Duration::ZERO), "already on its way");
        wait_for(&mut refreshed);
        assert_eq!((refreshed.value(), refreshed.problem()), (Some(&1), None));
        assert!(!refreshed.is_due(Duration::from_secs(60)) && refreshed.is_due(Duration::ZERO));
        refreshed.start(&ctx, || anyhow::bail!("kapalı"));
        wait_for(&mut refreshed);
        assert_eq!((refreshed.value(), refreshed.problem()), (Some(&1), Some("kapalı")));
        refreshed.clear();
        assert!(refreshed.value().is_none() && refreshed.problem().is_none());
    }
}
