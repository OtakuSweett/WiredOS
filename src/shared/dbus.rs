//! Shared lightweight Tokio runtime and multiplexed `zbus` connections.
//!
//! Avoids spawning one Tokio runtime + one `zbus::Connection` driver thread
//! per watcher/module inside `wiredos-daemon`.

use std::future::Future;
use std::sync::OnceLock;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::OnceCell;

static SHARED_RUNTIME: OnceLock<Option<Runtime>> = OnceLock::new();
static SYSTEM_BUS: OnceCell<zbus::Connection> = OnceCell::const_new();
static SESSION_BUS: OnceCell<zbus::Connection> = OnceCell::const_new();

/// Single lightweight Tokio runtime shared by all daemon D-Bus watchers and
/// async one-shot queries (`worker_threads = 1`, `max_blocking_threads = 2`).
pub fn shared_runtime() -> Option<&'static Runtime> {
    SHARED_RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(1)
                .max_blocking_threads(2)
                .thread_name("wiredos-async")
                .enable_all()
                .build()
                .ok()
        })
        .as_ref()
}

/// Spawns a background async task onto the shared daemon runtime instead of
/// dedicating a separate OS thread and Tokio runtime per watcher.
pub fn spawn_watcher<F>(fut: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    if let Some(rt) = shared_runtime() {
        rt.spawn(fut);
    }
}

/// Shared multiplexed system D-Bus connection (`1` driver thread process-wide).
pub async fn system_connection() -> zbus::Result<zbus::Connection> {
    SYSTEM_BUS
        .get_or_try_init(zbus::Connection::system)
        .await
        .cloned()
}

/// Shared multiplexed session D-Bus connection (`1` driver thread process-wide).
pub async fn session_connection() -> zbus::Result<zbus::Connection> {
    SESSION_BUS
        .get_or_try_init(zbus::Connection::session)
        .await
        .cloned()
}
