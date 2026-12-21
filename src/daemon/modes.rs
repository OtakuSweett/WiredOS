//! Estados globales y modos: caffeine, gamemode, nightlight, ai-mode, comandos de sleep/idle, notificaciones del recorder, brillo software y estado de red/escritorios.
//!
//! comportamiento); la raíz del binario conserva `main()`, el CLI, el
//! bucle IPC y el supervisor.

use crate::*;

pub static CAFFEINE_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub static CAFFEINE_UPDATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub static GAMEMODE_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// sin persistencia); los brazos `ai-mode.*` la conmutan y emiten el
/// broadcast `ai-mode.state` a los subscribers.
pub static AI_MODE_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub static NIGHTLIGHT_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub static NIGHTLIGHT_TEMP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(4500);
pub static PREVIOUS_KEYBINDS: std::sync::Mutex<Option<keybinds::PreviousKeybindsSnapshot>> =
    std::sync::Mutex::new(None);
pub static SLEEP_COMMANDS: std::sync::Mutex<Option<idle::SleepCommands>> =
    std::sync::Mutex::new(None);
pub static SAVED_IDLE_BRIGHTNESS: std::sync::Mutex<Option<f64>> = std::sync::Mutex::new(None);
pub static WIFI_ENABLED_BEFORE_SLEEP: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn current_sleep_commands() -> idle::SleepCommands {
    SLEEP_COMMANDS
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| idle::load_idle_config_from_disk().0)
}

pub fn execute_native_idle_command(cmd: &str) {
    let Some(action) = idle::parse_native_idle_action(cmd) else {
        return;
    };
    match action {
        idle::NativeIdleAction::Lock => {
            notify_shell_ipc("lock");
        }
        idle::NativeIdleAction::ScreenOff => {
            if let Some(ipc) = HyprIpc::new()
                && let Err(e) = ipc.set_dpms(false)
            {
                eprintln!("[idle] screen-off DPMS dispatch failed: {e}");
            }
        }
        idle::NativeIdleAction::ScreenOn => {
            if let Some(ipc) = HyprIpc::new()
                && let Err(e) = ipc.set_dpms(true)
            {
                eprintln!("[idle] screen-on DPMS dispatch failed: {e}");
            }
        }
        idle::NativeIdleAction::Suspend => {
            let _ = PowerManager::execute("suspend");
        }
        idle::NativeIdleAction::BrightnessSave(target) => {
            if let Ok(mut guard) = SAVED_IDLE_BRIGHTNESS.lock()
                && guard.is_none()
            {
                let (_, _, cur_pct) = HardwareManager::get_brightness();
                *guard = Some(cur_pct);
            }
            let _ = HardwareManager::set_brightness_synced(&target, sync_brightness_enabled());
        }
        idle::NativeIdleAction::BrightnessRestore => {
            let restored = SAVED_IDLE_BRIGHTNESS.lock().ok().and_then(|mut g| g.take());
            if let Some(pct) = restored {
                let arg = format!("{}", pct.round().clamp(1.0, 100.0) as i64);
                let _ = HardwareManager::set_brightness_synced(&arg, sync_brightness_enabled());
            }
        }
        idle::NativeIdleAction::CustomCommand(raw) => {
            let _ = app_launch::launch_exec(&raw, "Idle Action", false);
        }
    }
}

pub fn set_caffeine_enabled(enabled: bool) -> bool {
    let Ok(_guard) = CAFFEINE_UPDATE.lock() else {
        return CAFFEINE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
    };
    apply_caffeine_enabled(enabled)
}

pub fn toggle_caffeine_enabled() -> bool {
    let Ok(_guard) = CAFFEINE_UPDATE.lock() else {
        return CAFFEINE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
    };
    let enabled = !CAFFEINE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
    apply_caffeine_enabled(enabled)
}

pub fn recorder_notif_actions() -> &'static Mutex<std::collections::HashMap<u32, (String, String)>>
{
    static MAP: std::sync::OnceLock<Mutex<std::collections::HashMap<u32, (String, String)>>> =
        std::sync::OnceLock::new();
    MAP.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

pub fn ensure_notification_action_listener() {
    static STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    STARTED.get_or_init(|| {
        thread::spawn(|| {
            let Ok(connection) = zbus::blocking::Connection::session() else {
                return;
            };
            let Ok(proxy) = zbus::blocking::Proxy::new(
                &connection,
                "org.freedesktop.Notifications",
                "/org/freedesktop/Notifications",
                "org.freedesktop.Notifications",
            ) else {
                return;
            };
            let Ok(signals) = proxy.receive_signal("ActionInvoked") else {
                return;
            };
            for msg in signals {
                let Ok((id, key)) = msg.body().deserialize::<(u32, String)>() else {
                    continue;
                };
                let target = recorder_notif_actions()
                    .lock()
                    .ok()
                    .and_then(|mut map| map.remove(&id));
                if let Some((path, folder)) = target {
                    let chosen = match key.as_str() {
                        "open" => Some(path),
                        "open-folder" => Some(folder),
                        _ => None,
                    };
                    if let Some(target_path) = chosen {
                        let uri = crate::shared::app_launch::file_uri(&target_path);
                        let _ = crate::shared::app_launch::open_uri(&uri);
                    }
                }
            }
        });
    });
}

pub fn notify_recorder_state(event: &serde_json::Value) {
    let data = &event["data"];
    if data["recording"].as_bool() != Some(false) {
        return;
    }
    if data["error"].as_str().is_some_and(|e| !e.is_empty()) {
        send_notification(
            "ScreenRecorder",
            "",
            "Screen Recorder Error",
            "Failed to record. Check logs.",
            2,
        );
    } else if let Some(path) = data["lastPath"].as_str().filter(|p| !p.is_empty()) {
        ensure_notification_action_listener();
        let name = path.rsplit('/').next().unwrap_or(path);
        let folder = Path::new(path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| recorder::recordings_dir().to_string_lossy().into_owned());
        if let Some(id) = send_notification_ext(
            "ScreenRecorder",
            "",
            "Screen Recorder",
            &format!("Recording saved: {name}"),
            1,
            &["open", "Open", "open-folder", "Open Folder"],
            5000,
        ) && let Ok(mut map) = recorder_notif_actions().lock()
        {
            if map.len() > 32 {
                map.clear();
            }
            map.insert(id, (path.to_owned(), folder));
        }
    }
}

/// Reads one unscaled physical pixel via wlr-screencopy and copies `#rrggbb`
/// to the Wayland clipboard (native replacement for `hyprpicker -a`).
pub fn pick_color(x: i64, y: i64) -> Result<String, String> {
    let (r, g, b) = wayland_screenshot::pick_pixel(x, y).map_err(|e| e.to_string())?;
    let hex = format!("#{r:02x}{g:02x}{b:02x}");
    copy_clipboard_text(&hex)?;
    Ok(hex)
}

pub fn send_notification_ext(
    app: &str,
    icon: &str,
    summary: &str,
    body: &str,
    urgency: u8,
    actions: &[&str],
    timeout_ms: i32,
) -> Option<u32> {
    let connection = zbus::blocking::Connection::session().ok()?;
    let proxy = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )
    .ok()?;
    let mut hints = std::collections::HashMap::<String, zbus::zvariant::OwnedValue>::new();
    hints.insert("urgency".to_owned(), urgency.into());
    let args = (
        app,
        0u32,
        icon,
        summary,
        body,
        actions.to_vec(),
        hints,
        timeout_ms,
    );
    let reply = proxy.call_method("Notify", &args).ok()?;
    reply.body().deserialize::<u32>().ok()
}

pub fn send_notification(app: &str, icon: &str, summary: &str, body: &str, urgency: u8) -> bool {
    send_notification_ext(app, icon, summary, body, urgency, &[], 5000).is_some()
}

pub fn apply_caffeine_enabled(enabled: bool) -> bool {
    if PowerManager::set_inhibit(enabled).is_err() {
        return CAFFEINE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
    }
    let prev = CAFFEINE_ACTIVE.swap(enabled, std::sync::atomic::Ordering::Relaxed);
    if prev != enabled {
        let body = if enabled {
            "Sleep and idle inhibition enabled"
        } else {
            "Sleep and idle inhibition disabled"
        };
        send_notification("WiredOS", "", "Caffeine", body, 1);
    }
    enabled
}

pub fn current_compositor_layout(hypr: Option<&HyprIpc>) -> Option<String> {
    let from_ipc = hypr
        .and_then(|h| h.query_json("getoption general:layout").ok())
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.get("str").and_then(|s| s.as_str()).map(str::to_owned));
    from_ipc.or_else(|| {
        state::get().ok().and_then(|doc| {
            doc.get("compositorLayout")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        })
    })
}

/// Snapshot pristine (pre-activación) de las opciones del compositor que los
/// modos pisan, capturado por vía IPC nativo (`j/getoption`) al activar el
/// primer modo.
///
/// reconstrucción "desde disco" no restauraba el estado live previo y, con
/// IA+Gaming activos a la vez, desactivar un modo borraba los overrides del
/// otro mientras su bandera seguía activa. El modelo snapshot/mask captura el
/// estado al activar el primer modo y, al desactivar, restaura el snapshot y
/// reaplica los modos que siguen activos → determinista en cualquier orden.
pub static MODE_PRISTINE: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);

/// Unión de opciones que `build_gamemode_lua` (completo) y `build_ai_mode_lua`
/// (ligero) pisan; el snapshot cubre ambas con una sola captura.
const MODE_SNAPSHOT_OPTIONS: &[&str] = &[
    "animations:enabled",
    "decoration:shadow:enabled",
    "decoration:blur:enabled",
    "decoration:active_opacity",
    "decoration:inactive_opacity",
    "decoration:fullscreen_opacity",
    "decoration:rounding",
    "general:gaps_in",
    "general:gaps_out",
    "general:border_size",
];

/// Extrae el valor tipado de una respuesta `j/getoption <path>`:
/// `bool`/`int`/`float`/`str` directos; `css` (gaps en Hyprland ≥0.57, p.ej.
/// `"2 2 2 2"`) → int uniforme cuando los 4 lados coinciden, si no se conserva
/// el string crudo.
fn extract_option_value(v: &serde_json::Value) -> Option<serde_json::Value> {
    if let Some(b) = v.get("bool").and_then(|x| x.as_bool()) {
        return Some(serde_json::json!(b));
    }
    if let Some(i) = v.get("int").and_then(|x| x.as_i64()) {
        return Some(serde_json::json!(i));
    }
    if let Some(f) = v.get("float").and_then(|x| x.as_f64()) {
        return Some(serde_json::json!(f));
    }
    if let Some(s) = v.get("str").and_then(|x| x.as_str()) {
        return Some(serde_json::json!(s));
    }
    let css = v.get("css").and_then(|x| x.as_str())?;
    let parts: Vec<&str> = css.split_whitespace().collect();
    let nums: Option<Vec<i64>> = parts.iter().map(|p| p.parse::<i64>().ok()).collect();
    if let Some(nums) = nums
        && !nums.is_empty()
        && nums.iter().all(|n| *n == nums[0])
    {
        return Some(serde_json::json!(nums[0]));
    }
    Some(serde_json::json!(css))
}

/// Inserta `path` (segmentos separados por `:`) con `value` en el árbol anidado.
fn insert_option_path(
    root: &mut serde_json::Map<String, serde_json::Value>,
    path: &str,
    value: serde_json::Value,
) {
    let mut segs = path.split(':');
    let Some(first) = segs.next() else {
        return;
    };
    let rest: Vec<&str> = segs.collect();
    if rest.is_empty() {
        root.insert(first.to_string(), value);
        return;
    }
    let entry = root
        .entry(first.to_string())
        .or_insert_with(|| serde_json::json!({}));
    if let Some(obj) = entry.as_object_mut() {
        insert_option_path(obj, &rest.join(":"), value);
    }
}

/// Captura el árbol snapshot de `options` vía IPC nativo de Hyprland.
fn snapshot_compositor_options(ipc: &HyprIpc, options: &[&str]) -> Option<serde_json::Value> {
    let mut root = serde_json::Map::new();
    for opt in options {
        let raw = ipc.query_json(&format!("getoption {opt}")).ok()?;
        let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
        let value = extract_option_value(&v)?;
        insert_option_path(&mut root, opt, value);
    }
    Some(serde_json::Value::Object(root))
}

/// Lua de restauración `hl.config(<árbol snapshot>)`.
fn build_snapshot_restore_lua(tree: &serde_json::Value) -> String {
    format!("hl.config({})", hypr_ipc::lua_literal(tree))
}

/// Plan puro de expresiones Lua a evaluar al desactivar un modo:
/// restauración del snapshot pristine (si existe) + re-aplicación de los
/// modos que siguen activos tras el cambio (orden fijo: IA → Gaming).
/// Vacío = sin snapshot ni modos activos (el llamador decide el fallback).
fn mode_restore_plan(
    pristine: Option<&serde_json::Value>,
    ai_active: bool,
    gaming_active: bool,
) -> Vec<String> {
    let mut plan = Vec::new();
    if let Some(tree) = pristine {
        plan.push(build_snapshot_restore_lua(tree));
    }
    if ai_active {
        plan.push(hypr_ipc::build_ai_mode_lua());
    }
    if gaming_active {
        plan.push(hypr_ipc::build_gamemode_lua());
    }
    plan
}

/// Captura el snapshot pristine sólo si aún no existe (lo toma el primer modo
/// que se activa; re-activaciones no lo pisan).
fn ensure_mode_pristine(ipc: Option<&HyprIpc>) {
    let mut guard = lock_recover(&MODE_PRISTINE);
    if guard.is_some() {
        return;
    }
    let Some(hypr) = ipc else {
        return;
    };
    *guard = snapshot_compositor_options(hypr, MODE_SNAPSHOT_OPTIONS);
}

/// Conciliación tras desactivar un modo (las banderas ya reflejan el nuevo
/// estado): restaura el snapshot pristine y reaplica los modos que siguen
/// activos. Sin snapshot (p.ej. daemon reiniciado con un modo activo) conserva
/// el fallback histórico: reconstrucción completa desde disco.
fn reconcile_modes_after_disable(ipc: Option<&HyprIpc>) {
    let gaming = GAMEMODE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
    let ai = AI_MODE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
    let pristine = lock_recover(&MODE_PRISTINE).clone();
    let Some(hypr) = ipc else {
        if !gaming
            && !ai
            && let Ok(mut guard) = MODE_PRISTINE.lock()
        {
            *guard = None;
        }
        return;
    };
    let plan = mode_restore_plan(pristine.as_ref(), ai, gaming);
    if plan.is_empty() {
        let layout = current_compositor_layout(Some(hypr));
        let _ = hypr.eval(&hypr_ipc::build_compositor_config_lua_from_disk(
            layout.as_deref(),
        ));
    } else {
        for lua in &plan {
            let _ = hypr.eval(lua);
        }
    }
    if !gaming
        && !ai
        && let Ok(mut guard) = MODE_PRISTINE.lock()
    {
        *guard = None;
    }
}

pub fn apply_gamemode(enabled: bool) {
    let ipc = HyprIpc::new();
    let layout = if !enabled {
        current_compositor_layout(ipc.as_ref())
    } else {
        None
    };
    if enabled {
        ensure_mode_pristine(ipc.as_ref());
        if let Some(hypr) = ipc {
            let _ = hypr.eval(&hypr_ipc::build_gamemode_lua());
        }
    } else {
        reconcile_modes_after_disable(ipc.as_ref());
    }
    if compositor_toml::has_user_compositor_or_keybind_config() {
        let input = compositor_toml::gather_input_from_disk(layout.as_deref(), enabled);
        let toml = compositor_toml::render_axctl_toml(&input);
        let _ =
            compositor_toml::write_axctl_toml_atomic(&compositor_toml::axctl_toml_path(), &toml);
    }
}

/// Al activar aplica un override más ligero que gamemode (animaciones,
/// sombras y blur off para liberar GPU ante inferencia local; conserva
/// gaps/bordes/rounding); al desactivar pasa por la misma conciliación
/// snapshot que `apply_gamemode`: restaura el pristine capturado al activar el
/// reconstrucción "desde disco" no restauraba el estado live previo y rompía
/// con IA+Gaming simultáneos).
pub fn apply_ai_mode(enabled: bool) {
    let ipc = HyprIpc::new();
    if enabled {
        ensure_mode_pristine(ipc.as_ref());
        if let Some(hypr) = ipc {
            let _ = hypr.eval(&hypr_ipc::build_ai_mode_lua());
        }
    } else {
        reconcile_modes_after_disable(ipc.as_ref());
    }
    let body = if enabled {
        "AI performance mode enabled: animations, shadows and blur off"
    } else {
        "AI performance mode disabled"
    };
    send_notification("WiredOS", "", "AI Mode", body, 1);
}

#[allow(dead_code)]
pub fn hyprsunset_socket_path() -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })));
    let mut path = runtime.join("hypr");
    if let Some(instance) = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE") {
        path.push(instance);
    }
    path.join(".hyprsunset.sock")
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn send_hyprsunset_command_at(path: &Path, command: &str) -> std::io::Result<()> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(command.as_bytes())?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    if response.trim() == "ok" {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "Hyprsunset rejected command: {}",
            response.trim()
        )))
    }
}

pub fn nightlight_command(active: bool, temp: u32) -> std::io::Result<String> {
    if !(1_000..=20_000).contains(&temp) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "temperature must be between 1000 and 20000 K",
        ));
    }
    Ok(if active {
        format!("temperature {temp}")
    } else {
        "identity".to_owned()
    })
}

pub fn apply_nightlight(active: bool, temp: u32) -> std::io::Result<()> {
    let _ = nightlight_command(active, temp)?;
    crate::daemon::nightlight::set_temperature(active, temp)
}

pub fn get_network_status() -> serde_json::Value {
    network::status()
}

pub fn scan_wallpapers_dir(dir: &str) -> serde_json::Value {
    let mut wallpapers = Vec::new();
    let mut subfolders = Vec::new();
    let expanded = if dir.starts_with('~') {
        if let Ok(home) = std::env::var("HOME") {
            dir.replacen('~', &home, 1)
        } else {
            dir.to_string()
        }
    } else {
        dir.to_string()
    };
    let path = std::path::Path::new(&expanded);
    if path.exists()
        && path.is_dir()
        && let Ok(entries) = std::fs::read_dir(path)
    {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Some(file_name) = p.file_name().and_then(|f| f.to_str()) {
                if file_name.starts_with('.') {
                    continue;
                }
                if p.is_dir() {
                    subfolders.push(file_name.to_string());
                    if let Ok(sub_entries) = std::fs::read_dir(&p) {
                        for sub_entry in sub_entries.flatten() {
                            let sp = sub_entry.path();
                            if let Some(sub_name) = sp.file_name().and_then(|f| f.to_str())
                                && !sub_name.starts_with('.')
                                && is_wallpaper_ext(&sp)
                                && let Some(s) = sp.to_str()
                            {
                                wallpapers.push(s.to_string());
                            }
                        }
                    }
                } else if is_wallpaper_ext(&p)
                    && let Some(s) = p.to_str()
                {
                    wallpapers.push(s.to_string());
                }
            }
        }
    }
    wallpapers.sort();
    subfolders.sort();
    serde_json::json!({
        "wallpapers": wallpapers,
        "subfolders": subfolders
    })
}

pub fn is_wallpaper_ext(path: &std::path::Path) -> bool {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let e = ext.to_lowercase();
        matches!(
            e.as_str(),
            "jpg"
                | "jpeg"
                | "png"
                | "webp"
                | "tif"
                | "tiff"
                | "gif"
                | "mp4"
                | "webm"
                | "mov"
                | "avi"
                | "mkv"
        )
    } else {
        false
    }
}

pub fn get_wifi_networks() -> serde_json::Value {
    network::networks()
}

#[cfg(test)]
#[path = "../../test/daemon/modes/tests.rs"]
mod tests;
