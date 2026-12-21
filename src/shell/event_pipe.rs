//! Event-driven wakes for the GLib main loop — self-pipe + fd watch.
//!
//! The old pumps (`glib::timeout_add_local(16..32ms)`) woke the main loop
//! dozens of times per second even when idle, burning CPU to poll empty mpsc
//! channels. This module replaces that pattern:
//!
//! - `EventPipe::new(callback)` registers `callback` on the calling thread's
//!   default GLib main context via an fd watch over a `pipe2` read end.
//! - Any thread calls [`EventPipe::notify`], which writes a single byte
//!   (`O_NONBLOCK`: never blocks, never panics).
//! - While idle the main loop sleeps in `poll()` (0% CPU); on a wake the
//!   callback drains every pending byte, then runs `callback`, which should
//!   drain its own queue (`try_recv` loop) until empty.
//!
//! Why FFI instead of `glib::idle_add_once`: pump callbacks capture non-`Send`
//! UI state (`Rc`/`RefCell`) and `idle_add_once` requires `Send`. The fd watch
//! passes user data as an opaque pointer — no `Send`/`Sync` bounds — and the
//! callback is always dispatched by the main context thread, so `&mut` access
//! to the captured state stays single-threaded.
//!
//! Lifetime: the watch and its callback box live for the process lifetime (the
//! pumps they serve are process-lifetime by design); the leak is intentional
//! and bounded (one small box per pump). The read fd is owned by the GIOChannel
//! (`close_on_unref` closes it when the source is destroyed); the write fd is
//! intentionally leaked inside `EventPipe` (a process-lifetime pipe).

use gtk4::glib::ffi as glib_sys;
use std::cell::RefCell;
use std::rc::Rc;

/// Late-bound pump body slot. The feeder (thread or subscription callback) is
/// created before the pump body — and the UI state the body captures — exist,
/// so the watch dispatches through this slot and the real body is installed
/// (`Some(...)`) once all its state is built. Main-thread only: `Rc`/`RefCell`.
pub type PumpSlot = Rc<RefCell<Option<Box<dyn FnMut()>>>>;

/// A wake handle for the GLib main loop.
///
/// The struct holds only a raw fd number, so it is `Send`/`Sync` (auto traits)
/// and shareable across threads via `Arc`. Feeders call [`EventPipe::notify`];
/// they never touch the callback.
pub struct EventPipe {
    /// Write end of the self-pipe, leaked for the process lifetime; `-1` when
    /// `pipe2` failed (degraded: `notify` becomes a no-op, wakes are lost but
    /// the process keeps running).
    write_fd: libc::c_int,
}

impl EventPipe {
    /// Registers `callback` on the calling thread's default GLib main context.
    /// In the shell this is the main thread (`build_ui` runs during app
    /// construction), which is where all pump state lives.
    pub fn new<F>(callback: F) -> Self
    where
        F: FnMut() + 'static,
    {
        let mut fds = [0 as libc::c_int; 2];
        // SAFETY: `fds` is a valid 2-element array; `pipe2` fills it.
        // O_NONBLOCK: `notify` never blocks even when the main loop is busy.
        // O_CLOEXEC: child processes never inherit the wake fds.
        let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) };
        if rc != 0 {
            eprintln!("[WiredOS] event_pipe: pipe2 failed ({rc}); wake disabled");
            return Self { write_fd: -1 };
        }
        let (read_fd, write_fd) = (fds[0], fds[1]);

        // SAFETY: fresh, valid pointers/values throughout this block.
        unsafe {
            let channel = glib_sys::g_io_channel_unix_new(read_fd);
            if channel.is_null() {
                eprintln!("[WiredOS] event_pipe: channel creation failed; wake disabled");
                // `read_fd` leaks (never watched nor closed): bounded, OOM-only.
                return Self { write_fd: -1 };
            }
            // The channel owns the read fd: when the watch source is destroyed
            // (context shutdown) the fd is closed for us.
            glib_sys::g_io_channel_set_close_on_unref(channel, glib_sys::GTRUE);
            // Box the callback: the watch keeps the box for the process lifetime
            // (module docs). The raw pointer crosses the FFI boundary because
            // pump callbacks capture non-`Send` UI state. `dispatch::<F>` is
            // monomorphized with the concrete closure type, so the pointer is
            // cast thin→thin (no trait-object cast, which Rust forbids).
            let data = Box::into_raw(Box::new(callback)) as glib_sys::gpointer;
            glib_sys::g_io_add_watch(channel, glib_sys::G_IO_IN, Some(dispatch::<F>), data);
            glib_sys::g_io_channel_unref(channel);
        }

        Self { write_fd }
    }

    /// Wakes the main loop. Callable from any thread: one `write(2)` syscall,
    /// never blocks (`O_NONBLOCK`). Multiple concurrent wakes coalesce — the
    /// callback drains its queue once per dispatch regardless of byte count.
    pub fn notify(&self) {
        if self.write_fd < 0 {
            return;
        }
        let byte = [1u8];
        // SAFETY: `write_fd` is a valid pipe write end for the process lifetime;
        // 1-byte pipe writes are atomic; EAGAIN (pipe full) is ignored — the
        // pending bytes already guarantee a wake.
        let _ = unsafe { libc::write(self.write_fd, byte.as_ptr().cast::<libc::c_void>(), 1) };
    }
}

/// GIOChannel fd-watch callback: coalesce pending wake bytes, then run the
/// user callback. Returns `G_SOURCE_REMOVE` only on a dead fd (cannot happen
/// while the write end is held — defensive, so a dead fd never hot-loops).
/// Generic over the callback type so `user_data` (a thin `*mut F` boxed in
/// [`EventPipe::new`]) can be cast back without trait-object pointers.
unsafe extern "C" fn dispatch<F>(
    channel: *mut glib_sys::GIOChannel,
    condition: glib_sys::GIOCondition,
    user_data: glib_sys::gpointer,
) -> glib_sys::gboolean
where
    F: FnMut(),
{
    if condition & (glib_sys::G_IO_HUP | glib_sys::G_IO_ERR | glib_sys::G_IO_NVAL) != 0 {
        return glib_sys::G_SOURCE_REMOVE;
    }
    // SAFETY: `channel` is owned by the watch source and valid for the whole
    // callback; the fd is the self-pipe read end.
    let fd = unsafe { glib_sys::g_io_channel_unix_get_fd(channel) };
    // Drain every pending wake byte so G_IO_IN goes quiet again (otherwise the
    // watch would re-fire on every loop iteration = busy loop).
    let mut buf = [0u8; 64];
    loop {
        // SAFETY: `fd` is valid; `buf` is initialized. `read <= 0` means drained
        // (EAGAIN on a non-blocking pipe) or a dead fd (handled above).
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast::<libc::c_void>(), buf.len()) };
        if n <= 0 {
            break;
        }
    }
    // SAFETY: `user_data` is the `*mut F` boxed in `EventPipe::new`.
    // The watch is dispatched exclusively by the main context thread and the
    // box is never removed, so this `&mut` alias is single-threaded and lives
    // as long as the callback can fire.
    let callback = unsafe { &mut *(user_data as *mut F) };
    callback();
    glib_sys::G_SOURCE_CONTINUE
}

#[cfg(test)]
#[path = "../../test/event_pipe/tests.rs"]
mod tests;
