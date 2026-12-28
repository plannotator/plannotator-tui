//! The threads diagrams are drawn on: a few for the whole process, started when there is
//! something to draw and gone when there is not, however many diagrams a document has.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use super::worker_panic::quietly;
use crate::mermaid::{self, Stop, Undrawn};

/// Most diagrams drawn at once.
const WORKERS: usize = 4;
/// A drawing not done in this long is given up. Time spent waiting for a thread is not
/// counted.
const GIVE_UP: Duration = Duration::from_secs(2);
/// Room for a renderer that recurses over a deeply nested diagram: running out of stack
/// ends the process, which no `catch_unwind` stops. Only touched pages cost memory.
const STACK: usize = 64 << 20;

pub(super) type Drawing = Result<Vec<String>, Undrawn>;

struct Job {
    source: String,
    width: usize,
    stop: Stop,
    answer: Sender<Drawing>,
}

struct Drawer {
    /// First come, first drawn: a document asks from its top.
    jobs: VecDeque<Job>,
    workers: usize,
}

static DRAWER: Mutex<Drawer> = Mutex::new(Drawer { jobs: VecDeque::new(), workers: 0 });

/// Nothing that can panic runs under the lock, so a poisoned one is still whole.
fn drawer() -> MutexGuard<'static, Drawer> {
    DRAWER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Have `source` drawn `width` columns wide. The answer arrives on the receiver; a receiver
/// left without one means the drawing failed. `stop` drops the job or ends the drawing.
pub(super) fn draw(source: String, width: usize, stop: Stop) -> Receiver<Drawing> {
    let (answer, drawing) = channel();
    let mut drawer = drawer();
    drawer.jobs.push_back(Job { source, width, stop, answer });
    if drawer.workers < WORKERS {
        let thread = thread::Builder::new().name("mermaid".to_owned()).stack_size(STACK).spawn(work);
        if thread.is_ok() {
            drawer.workers += 1;
        } else if drawer.workers == 0 {
            // Nobody is left to draw them.
            drawer.jobs.clear();
        }
    }
    drawing
}

fn work() {
    while let Some(job) = next_job() {
        if job.stop.is_stopped() {
            continue;
        }
        let drawing = quietly(|| mermaid::draw(&job.source, job.width, &job.stop, GIVE_UP))
            .unwrap_or(Err(Undrawn::Failed));
        // Nobody listens any more once the document closed or its width changed.
        let _ = job.answer.send(drawing);
    }
}

/// The next job; without one the worker is counted out, under the same lock, so a job
/// pushed right after starts a new one.
fn next_job() -> Option<Job> {
    let mut drawer = drawer();
    let job = drawer.jobs.pop_front();
    if job.is_none() {
        drawer.workers -= 1;
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hundred_diagrams_are_all_drawn_on_a_few_threads() {
        let source = "flowchart LR\n  A --> B";
        let drawings: Vec<_> = (0..100).map(|_| draw(source.to_owned(), 78, Stop::new())).collect();
        for drawing in drawings {
            assert!(drawer().workers <= WORKERS, "more threads than allowed");
            let drawn = drawing.recv_timeout(Duration::from_secs(60));
            assert!(matches!(drawn, Ok(Ok(_))), "not drawn: {drawn:?}");
        }
    }

    #[test]
    fn a_stopped_drawing_is_dropped_without_an_answer() {
        let stop = Stop::new();
        stop.stop();
        let drawing = draw("flowchart LR\n  A --> B".to_owned(), 78, stop);
        let answer = drawing.recv_timeout(Duration::from_secs(60));
        assert_eq!(answer, Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
    }

    /// A panic in the renderer stays on its thread and reads as a failed drawing.
    #[test]
    #[allow(clippy::panic, reason = "the test is about a panicking renderer")]
    fn a_panicking_renderer_draws_nothing() {
        let outcome = thread::spawn(|| quietly(|| -> usize { panic!("renderer bug") })).join();
        assert!(matches!(outcome, Ok(None)), "the panic left the thread: {outcome:?}");
    }
}
