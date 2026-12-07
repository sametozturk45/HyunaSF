//! A value that is produced on a background thread: the pages show a skeleton while it loads, the value when it is
//! ready, or a readable message when it failed.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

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
