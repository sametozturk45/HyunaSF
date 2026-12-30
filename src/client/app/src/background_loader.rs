//! Loads things on a thread of its own, so that the frames go on meanwhile. Pure: what is loaded and how is the
//! caller's business; this is the bookkeeping of what was asked for and what has arrived.

use std::collections::HashSet;
use std::hash::Hash;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

/// One thread that answers requests in the order they were made. Dropping the loader ends the thread after what it
/// is loading at that moment; requests still waiting are forgotten.
pub struct BackgroundLoader<Key, Loaded> {
    /// `None` only while the loader is being dropped.
    requests: Option<Sender<Key>>,
    finished: Receiver<(Key, Loaded)>,
    /// Asked for and not handed out yet.
    pending: HashSet<Key>,
    is_stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl<Key: Copy + Eq + Hash + Send + 'static, Loaded: Send + 'static> BackgroundLoader<Key, Loaded> {
    /// Starts the thread, called `name`; `load` runs on it.
    pub fn start(name: &str, load: impl Fn(Key) -> Loaded + Send + 'static) -> std::io::Result<Self> {
        let (request_sender, request_receiver) = channel::<Key>();
        let (finished_sender, finished) = channel();
        let is_stopping = Arc::new(AtomicBool::new(false));
        let must_stop = is_stopping.clone();
        let thread = std::thread::Builder::new().name(name.to_owned()).spawn(move || {
            for key in request_receiver {
                // The other end of the finished ones goes away only with the loader.
                if must_stop.load(Ordering::Relaxed) || finished_sender.send((key, load(key))).is_err() {
                    return;
                }
            }
        })?;
        Ok(Self { requests: Some(request_sender), finished, pending: HashSet::new(), is_stopping, thread: Some(thread) })
    }

    /// Asks for `key`, unless it is on its way already. `false` when nobody is there to load it: the thread ended
    /// because `load` panicked.
    pub fn request(&mut self, key: Key) -> bool {
        if self.is_broken() {
            return false;
        }
        if self.pending.contains(&key) {
            return true;
        }
        let is_sent = self.requests.as_ref().is_some_and(|requests| requests.send(key).is_ok());
        if is_sent {
            self.pending.insert(key);
        }
        is_sent
    }

    /// Whether nobody is there to load anything any more: the thread ended because `load` panicked.
    pub fn is_broken(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// What has been loaded since the last call, in the order it was asked for. Never waits.
    pub fn take_finished(&mut self) -> Vec<(Key, Loaded)> {
        let finished: Vec<_> = self.finished.try_iter().collect();
        for (key, _) in &finished {
            self.pending.remove(key);
        }
        finished
    }
}

impl<Key, Loaded> Drop for BackgroundLoader<Key, Loaded> {
    fn drop(&mut self) {
        self.is_stopping.store(true, Ordering::Relaxed);
        self.requests = None;
        // Waited for: the thread uses the graphics card, which must outlive it when the program ends.
        if let Some(thread) = self.thread.take() {
            // A panic of `load` was reported when it happened.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/background_loader.rs"]
mod tests;
