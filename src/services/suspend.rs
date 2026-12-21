//! WakingUp con listeners débiles y generaciones de timer para wake_ready.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuspendEvent {
    PreparingForSleep,
    WakingUp,
}

type SuspendListener = std::rc::Rc<dyn Fn(SuspendEvent)>;
type WeakSuspendListener = std::rc::Weak<dyn Fn(SuspendEvent)>;

pub struct SuspendManagerState {
    pub(super) is_suspending: bool,
    pub(super) wake_ready: bool,
    wake_generation: u64,
    listeners: Vec<WeakSuspendListener>,
}

impl Default for SuspendManagerState {
    fn default() -> Self {
        Self {
            is_suspending: false,
            wake_ready: true,
            wake_generation: 0,
            listeners: Vec::new(),
        }
    }
}

impl SuspendManagerState {
    pub fn subscribe(&mut self, listener: &SuspendListener) {
        self.listeners.retain(|w| w.strong_count() > 0);
        self.listeners.push(std::rc::Rc::downgrade(listener));
    }

    fn live_listeners(&mut self) -> Vec<SuspendListener> {
        let mut live = Vec::with_capacity(self.listeners.len());
        self.listeners.retain(|weak| {
            if let Some(rc) = weak.upgrade() {
                live.push(rc);
                true
            } else {
                false
            }
        });
        live
    }

    pub fn prepare_for_sleep(&mut self) -> Vec<SuspendListener> {
        self.is_suspending = true;
        self.wake_ready = false;
        self.wake_generation = self.wake_generation.wrapping_add(1);
        self.live_listeners()
    }

    pub fn waking_up(&mut self) -> (u64, Vec<SuspendListener>) {
        self.is_suspending = false;
        self.wake_generation = self.wake_generation.wrapping_add(1);
        (self.wake_generation, self.live_listeners())
    }

    pub fn complete_wake_ready(&mut self, generation: u64) -> bool {
        if generation == self.wake_generation && !self.is_suspending {
            self.wake_ready = true;
            true
        } else {
            false
        }
    }
}

std::thread_local! {
    static SUSPEND_MANAGER: std::cell::RefCell<SuspendManagerState> =
        std::cell::RefCell::new(SuspendManagerState::default());
}

pub fn is_suspending() -> bool {
    SUSPEND_MANAGER.with(|m| m.borrow().is_suspending)
}

pub fn subscribe_suspend_events(listener: &std::rc::Rc<dyn Fn(SuspendEvent)>) {
    SUSPEND_MANAGER.with(|m| m.borrow_mut().subscribe(listener));
}

pub fn suspend_prepare() {
    let listeners = SUSPEND_MANAGER.with(|m| m.borrow_mut().prepare_for_sleep());
    for cb in listeners {
        cb(SuspendEvent::PreparingForSleep);
    }
}

pub fn suspend_wake() {
    let (generation, listeners) = SUSPEND_MANAGER.with(|m| m.borrow_mut().waking_up());
    for cb in listeners {
        cb(SuspendEvent::WakingUp);
    }
    gtk4::glib::timeout_add_local_once(Duration::from_millis(3000), move || {
        SUSPEND_MANAGER.with(|m| {
            m.borrow_mut().complete_wake_ready(generation);
        });
    });
}
