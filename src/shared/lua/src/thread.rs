//! Lua threads (coroutines). A thread is a boxed future that the host or `coroutine.resume` polls by hand; a yield
//! is a future that stays pending once, which unwinds the whole Rust call stack of the script back to the resumer.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use crate::error::LuaError;
use crate::interpreter::Lua;
use crate::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadStatus {
    /// Not started yet, or yielded.
    Suspended,
    Running,
    /// Resumed another thread and waits for it.
    Normal,
    Dead,
}

impl ThreadStatus {
    pub fn name(self) -> &'static str {
        match self {
            ThreadStatus::Suspended => "suspended",
            ThreadStatus::Running => "running",
            ThreadStatus::Normal => "normal",
            ThreadStatus::Dead => "dead",
        }
    }
}

pub type ThreadFuture = Pin<Box<dyn Future<Output = Result<Vec<Value>, LuaError>>>>;

pub struct LuaThread {
    pub(crate) status: Cell<ThreadStatus>,
    /// Values travelling between the thread and its resumer (arguments in, yielded or returned values out).
    pub(crate) transfer: RefCell<Vec<Value>>,
    pub(crate) future: RefCell<Option<ThreadFuture>>,
    /// Nesting of script calls inside this thread, against runaway recursion.
    pub(crate) call_depth: Cell<usize>,
}

/// What a resume came back with.
#[derive(Debug)]
pub enum ResumeOutcome {
    /// The thread called `yield` with these values and can be resumed again.
    Yielded(Vec<Value>),
    /// The thread's function returned; the thread is dead now.
    Finished(Vec<Value>),
}

impl LuaThread {
    pub(crate) fn new(future: ThreadFuture) -> Rc<LuaThread> {
        Rc::new(LuaThread { status: Cell::new(ThreadStatus::Suspended), transfer: RefCell::new(Vec::new()), future: RefCell::new(Some(future)), call_depth: Cell::new(0) })
    }

    pub fn status(&self) -> ThreadStatus {
        self.status.get()
    }
}

impl Lua {
    /// Runs a suspended thread until it yields, finishes or fails. `arguments` become the result of the `yield` call
    /// the thread waits in (or the arguments of its function on the first resume).
    pub fn resume(&self, thread: &Rc<LuaThread>, arguments: Vec<Value>) -> Result<ResumeOutcome, LuaError> {
        if thread.status.get() != ThreadStatus::Suspended {
            return Err(LuaError::runtime(format!("cannot resume {} coroutine", thread.status.get().name())));
        }
        // The thread that resumes goes to "normal" while this one runs.
        if let Some(parent) = self.current_thread() {
            parent.status.set(ThreadStatus::Normal);
        }
        *thread.transfer.borrow_mut() = arguments;
        thread.status.set(ThreadStatus::Running);
        self.push_thread(Rc::clone(thread));

        let mut future = thread.future.borrow_mut().take().expect("a suspended thread keeps its future");
        let mut context = Context::from_waker(Waker::noop());
        let polled = future.as_mut().poll(&mut context);

        self.pop_thread();
        if let Some(parent) = self.current_thread() {
            parent.status.set(ThreadStatus::Running);
        }
        match polled {
            Poll::Pending => {
                *thread.future.borrow_mut() = Some(future);
                thread.status.set(ThreadStatus::Suspended);
                Ok(ResumeOutcome::Yielded(std::mem::take(&mut *thread.transfer.borrow_mut())))
            }
            Poll::Ready(result) => {
                thread.status.set(ThreadStatus::Dead);
                result.map(ResumeOutcome::Finished)
            }
        }
    }

    /// Suspends the running thread. Completes with the values the resumer passes to the next `resume`.
    pub(crate) async fn yield_values(&self, values: Vec<Value>) -> Result<Vec<Value>, LuaError> {
        let Some(thread) = self.current_thread() else { return Err(LuaError::runtime("attempt to yield from outside a coroutine")) };
        YieldFuture { thread, values: Some(values) }.await;
        let thread = self.current_thread().expect("a resumed thread is current");
        let resumed_with = std::mem::take(&mut *thread.transfer.borrow_mut());
        Ok(resumed_with)
    }
}

/// Pending exactly once: the first poll hands the values to the resumer, the second poll means we were resumed.
struct YieldFuture {
    thread: Rc<LuaThread>,
    values: Option<Vec<Value>>,
}

impl Future for YieldFuture {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<()> {
        match self.values.take() {
            Some(values) => {
                *self.thread.transfer.borrow_mut() = values;
                Poll::Pending
            }
            None => Poll::Ready(()),
        }
    }
}
