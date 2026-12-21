//! pila LIFO de grabs click-outside con cleanup por Drop y API de consulta/limpieza.
//!
//! 868-993 + 1379-1446.

static NEXT_FOCUS_GRAB_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Default)]
pub struct FocusGrabManagerState {
    grabs: std::collections::HashMap<String, std::rc::Rc<dyn Fn()>>,
    grab_order: Vec<String>,
}

impl FocusGrabManagerState {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn active_count(&self) -> usize {
        self.grab_order.len()
    }

    pub fn has_active_grab(&self) -> bool {
        !self.grab_order.is_empty()
    }

    pub fn request_grab(&mut self, grab_id: String, clear_callback: std::rc::Rc<dyn Fn()>) {
        if !self.grabs.contains_key(&grab_id) {
            self.grab_order.push(grab_id.clone());
        }
        self.grabs.insert(grab_id, clear_callback);
    }

    pub fn release_grab(&mut self, grab_id: &str) {
        if self.grabs.remove(grab_id).is_some() {
            self.grab_order.retain(|id| id != grab_id);
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn pop_top_grab(&mut self) -> Option<std::rc::Rc<dyn Fn()>> {
        let top_id = self.grab_order.pop()?;
        self.grabs.remove(&top_id)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn drain_all(&mut self) -> Vec<std::rc::Rc<dyn Fn()>> {
        let mut callbacks = Vec::with_capacity(self.grab_order.len());
        while let Some(id) = self.grab_order.pop() {
            if let Some(cb) = self.grabs.remove(&id) {
                callbacks.push(cb);
            }
        }
        callbacks
    }
}

std::thread_local! {
    static FOCUS_GRAB_MANAGER: std::cell::RefCell<FocusGrabManagerState> =
        std::cell::RefCell::new(FocusGrabManagerState::default());
}

fn next_focus_grab_id() -> String {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = NEXT_FOCUS_GRAB_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("grab_{ts}_{seq}")
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn focus_grab_count() -> usize {
    FOCUS_GRAB_MANAGER.with(|m| m.borrow().active_count())
}

pub fn has_active_focus_grab() -> bool {
    FOCUS_GRAB_MANAGER.with(|m| m.borrow().has_active_grab())
}

pub fn request_focus_grab(grab_id: String, clear_callback: std::rc::Rc<dyn Fn()>) {
    FOCUS_GRAB_MANAGER.with(|m| m.borrow_mut().request_grab(grab_id, clear_callback));
}

pub fn release_focus_grab(grab_id: &str) {
    FOCUS_GRAB_MANAGER.with(|m| m.borrow_mut().release_grab(grab_id));
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn clear_top_focus_grab() -> bool {
    let cb = FOCUS_GRAB_MANAGER.with(|m| m.borrow_mut().pop_top_grab());
    if let Some(callback) = cb {
        callback();
        true
    } else {
        false
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn clear_all_focus_grabs() {
    let callbacks = FOCUS_GRAB_MANAGER.with(|m| m.borrow_mut().drain_all());
    for cb in callbacks {
        cb();
    }
}
pub struct FocusGrab {
    grab_id: String,
    active: std::rc::Rc<std::cell::Cell<bool>>,
    windows: Vec<gtk4::glib::WeakRef<gtk4::ApplicationWindow>>,
    on_cleared: std::rc::Rc<dyn Fn()>,
}

impl FocusGrab {
    pub fn new(on_cleared: impl Fn() + 'static) -> Self {
        Self {
            grab_id: next_focus_grab_id(),
            active: std::rc::Rc::new(std::cell::Cell::new(false)),
            windows: Vec::new(),
            on_cleared: std::rc::Rc::new(on_cleared),
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn grab_id(&self) -> &str {
        &self.grab_id
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn is_active(&self) -> bool {
        self.active.get()
    }

    pub fn set_windows(&mut self, windows: &[&gtk4::ApplicationWindow]) {
        use gtk4::glib::object::ObjectExt;
        self.windows = windows.iter().map(|w| w.downgrade()).collect();
    }

    #[allow(dead_code)]
    pub fn windows(&self) -> Vec<gtk4::ApplicationWindow> {
        self.windows.iter().filter_map(|w| w.upgrade()).collect()
    }

    pub fn set_active(&mut self, active: bool) {
        if self.active.get() == active {
            return;
        }
        self.active.set(active);
        if active {
            let active_w = std::rc::Rc::downgrade(&self.active);
            let cleared_w = std::rc::Rc::downgrade(&self.on_cleared);
            let cb: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || {
                if let Some(flag) = active_w.upgrade() {
                    flag.set(false);
                }
                if let Some(cleared) = cleared_w.upgrade() {
                    cleared();
                }
            });
            request_focus_grab(self.grab_id.clone(), cb);
        } else {
            release_focus_grab(&self.grab_id);
        }
    }
}

impl Drop for FocusGrab {
    fn drop(&mut self) {
        if self.active.get() {
            release_focus_grab(&self.grab_id);
            self.active.set(false);
        }
    }
}
