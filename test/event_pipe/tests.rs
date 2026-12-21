use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Iterates the current thread's default main context until `done` flips,
/// bounded so a failure cannot hang the test runner.
fn spin_context<F: Fn() -> bool>(done: F, max_iterations: u32) -> bool {
    let ctx = gtk4::glib::MainContext::default();
    for _ in 0..max_iterations {
        if done() {
            return true;
        }
        ctx.iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
    done()
}

#[test]
fn notify_from_other_thread_runs_callback_on_context_thread() {
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_cb = Arc::clone(&hits);
    let pipe = EventPipe::new(move || {
        hits_cb.fetch_add(1, Ordering::SeqCst);
    });
    std::thread::spawn(move || pipe.notify());
    assert!(spin_context(|| hits.load(Ordering::SeqCst) > 0, 2000));
}

#[test]
fn batched_notifies_drain_every_item_exactly_once() {
    // 5 sends + 5 notifies before the context runs: the callback may fire
    // 1..5 times, but the shared drain must observe all 5 items once.
    let (tx, rx) = std::sync::mpsc::channel::<u32>();
    let drained = Arc::new(AtomicUsize::new(0));
    let drained_cb = Arc::clone(&drained);
    let pipe = EventPipe::new(move || {
        while let Ok(item) = rx.try_recv() {
            let _ = item;
            drained_cb.fetch_add(1, Ordering::SeqCst);
        }
    });
    for _ in 0..5 {
        tx.send(1).ok();
        pipe.notify();
    }
    assert!(spin_context(|| drained.load(Ordering::SeqCst) >= 5, 2000));
    assert_eq!(drained.load(Ordering::SeqCst), 5);
}
