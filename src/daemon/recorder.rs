//! Native screen recorder owned by the daemon.
//!
//! Frames come from wlr-screencopy (`libwayshot`) or the XDG Desktop Portal
//! (`pipewiresrc`), while GStreamer H.264/MP4 encoding is isolated inside the
//! ephemeral `wiredos-helper` binary so `wiredos-daemon` links zero GStreamer
//! libraries.

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub type Publisher = Arc<dyn Fn(Value) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartParams {
    pub mode: String,
    pub output: String,
    pub region: Option<(i32, i32, u32, u32)>,
    pub audio_out: bool,
    pub audio_in: bool,
    pub framerate: u32,
}

impl StartParams {
    pub fn from_json(params: &Value) -> Result<Self, String> {
        let mode = params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("screen")
            .to_string();
        let region = match params.get("region").and_then(Value::as_str) {
            Some(text) if mode == "region" => Some(parse_region(text)?),
            _ => None,
        };
        if mode == "region" && region.is_none() {
            return Err("recorder.start region mode requires a region".into());
        }
        Ok(Self {
            mode,
            output: params
                .get("output")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            region,
            audio_out: params.get("audioOut").and_then(Value::as_bool) == Some(true),
            audio_in: params.get("audioIn").and_then(Value::as_bool) == Some(true),
            framerate: params
                .get("framerate")
                .and_then(Value::as_u64)
                .map_or(60, |fps| fps.clamp(1, 240) as u32),
        })
    }
}

pub fn parse_region(text: &str) -> Result<(i32, i32, u32, u32), String> {
    let bad = || format!("invalid region: {text}");
    let (size, _) = text.split_once(['+', '-']).ok_or_else(bad)?;
    let offset = &text[size.len()..];
    let (w, h) = size.split_once('x').ok_or_else(bad)?;
    let (width, height) = (
        w.parse::<u32>().map_err(|_| bad())?,
        h.parse::<u32>().map_err(|_| bad())?,
    );
    if width == 0 || height == 0 {
        return Err(bad());
    }
    let split = offset[1..].find(['+', '-']).ok_or_else(bad)? + 1;
    let x = offset[..split].parse::<i32>().map_err(|_| bad())?;
    let y = offset[split..].parse::<i32>().map_err(|_| bad())?;
    Ok((x, y, width, height))
}

/// H.264 4:2:0 needs even dimensions.
pub fn even(value: u32) -> u32 {
    (value & !1).max(2)
}

pub fn recordings_dir() -> PathBuf {
    crate::shared::paths::home_dir().join("Videos/Recordings")
}

fn output_path() -> PathBuf {
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    recordings_dir().join(format!("recording_{stamp}.mp4"))
}

#[cfg(test)]
fn encoders_for(width: u32, height: u32) -> Vec<&'static str> {
    let mut list = Vec::with_capacity(5);
    // nvh264enc enforces width in [160, 4096] and height in [64, 4096].
    if (160..=4096).contains(&width) && (64..=4096).contains(&height) {
        list.push("nvh264enc preset=p4 tune=low-latency");
    }
    // vah264enc imports system-memory frames into VA surfaces; keep the older
    // vaapih264enc factory as a fallback for installations with GStreamer VAAPI.
    list.push("vah264enc");
    list.push("vaapih264enc");
    list.push("x264enc speed-preset=veryfast tune=zerolatency");
    list.push("openh264enc");
    list
}

#[cfg(test)]
fn audio_branch(audio_out: bool, audio_in: bool) -> String {
    const CAPS: &str = "audio/x-raw,rate=48000,channels=2";
    const TAIL: &str = "audioconvert ! avenc_aac bitrate=192000 ! aacparse ! queue ! mux.";
    match (audio_out, audio_in) {
        (false, false) => String::new(),
        (true, false) => {
            format!(
                " pulsesrc device=@DEFAULT_MONITOR@ ! audioconvert ! audioresample ! {CAPS} ! {TAIL}"
            )
        }
        (false, true) => {
            format!(
                " pulsesrc device=@DEFAULT_SOURCE@ ! audioconvert ! audioresample ! {CAPS} ! {TAIL}"
            )
        }
        (true, true) => format!(
            " audiomixer name=amix ! {TAIL} \
             pulsesrc device=@DEFAULT_MONITOR@ ! audioconvert ! audioresample ! {CAPS} ! queue ! amix. \
             pulsesrc device=@DEFAULT_SOURCE@ ! audioconvert ! audioresample ! {CAPS} ! queue ! amix."
        ),
    }
}

#[cfg(test)]
pub fn pipeline_description(
    encoder: &str,
    width: u32,
    height: u32,
    fps: u32,
    path: &str,
    audio_out: bool,
    audio_in: bool,
) -> String {
    format!(
        "appsrc name=src is-live=true do-timestamp=true format=time block=false max-buffers=1 leaky-type=downstream \
         caps=video/x-raw,format=RGBA,width={width},height={height},framerate={fps}/1 \
         ! queue max-size-buffers=1 max-size-bytes=0 max-size-time=0 leaky=downstream \
         ! videoconvert ! {encoder} ! h264parse ! queue ! mux. \
         mp4mux name=mux faststart=true ! filesink location=\"{path}\"{}",
        audio_branch(audio_out, audio_in)
    )
}

#[cfg(test)]
pub fn portal_pipeline_description(
    encoder: &str,
    fd: i32,
    node_id: u32,
    path: &str,
    audio_out: bool,
    audio_in: bool,
) -> String {
    format!(
        "pipewiresrc name=pwsrc fd={fd} path={node_id} do-timestamp=true \
         ! queue max-size-buffers=1 max-size-bytes=0 max-size-time=0 leaky=downstream \
         ! videoconvert ! {encoder} ! h264parse ! queue ! mux. \
         mp4mux name=mux faststart=true ! filesink location=\"{path}\"{}",
        audio_branch(audio_out, audio_in)
    )
}

fn sanitize_dbus_sender(unique: &str) -> String {
    unique.trim_start_matches(':').replace('.', "_")
}

struct Session {
    stop: StopSignal,
    finished: FinishedSignal,
    path: String,
    started: Instant,
}

type StopSignal = Arc<AtomicBool>;
type FinishedSignal = Arc<(Mutex<bool>, Condvar)>;

#[derive(Default)]
struct Shared {
    session: Option<Session>,
    last_path: String,
    error: String,
}

fn shared() -> &'static Mutex<Shared> {
    static SHARED: std::sync::OnceLock<Mutex<Shared>> = std::sync::OnceLock::new();
    SHARED.get_or_init(|| Mutex::new(Shared::default()))
}

pub fn status() -> Value {
    let shared = shared().lock().unwrap_or_else(|e| e.into_inner());
    match &shared.session {
        Some(session) => json!({
            "recording": true,
            "path": session.path,
            "elapsedMs": session.started.elapsed().as_millis() as u64,
            "error": "",
        }),
        None => json!({
            "recording": false,
            "lastPath": shared.last_path,
            "error": shared.error,
        }),
    }
}

pub fn dir() -> Value {
    json!({ "dir": recordings_dir().to_string_lossy() })
}

pub fn stop() -> Result<Value, String> {
    let shared = shared().lock().unwrap_or_else(|e| e.into_inner());
    let session = shared.session.as_ref().ok_or("not recording")?;
    session.stop.store(true, Ordering::SeqCst);
    Ok(json!({ "ok": true }))
}

/// Signals any active recording to stop and waits up to `timeout` for MP4 EOS/moov flush.
pub fn stop_and_wait(timeout: Duration) -> bool {
    let finished = {
        let shared = shared().lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = shared.session.as_ref() else {
            return true;
        };
        session.stop.store(true, Ordering::SeqCst);
        Arc::clone(&session.finished)
    };
    let (lock, cvar) = &*finished;
    let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
    let deadline = Instant::now() + timeout;
    while !*done {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return false;
        };
        let (next, wait_res) = cvar
            .wait_timeout(done, remaining)
            .unwrap_or_else(|e| e.into_inner());
        done = next;
        if wait_res.timed_out() && !*done {
            return false;
        }
    }
    true
}

pub fn start(params: &StartParams, publish: Publisher) -> Result<Value, String> {
    let path = output_path().to_string_lossy().into_owned();
    let (stop, finished) = register_session(&path, &publish)?;
    let params = params.clone();
    let response_path = path.clone();
    let worker_path = path.clone();
    std::thread::spawn(move || {
        let result = if params.mode == "portal" {
            record_portal(&params, &worker_path, &stop)
        } else {
            record_direct(&params, &worker_path, &stop)
        };
        finish_session(path, result.err().unwrap_or_default(), &finished, &publish);
    });
    Ok(json!({ "path": response_path }))
}

fn record_direct(params: &StartParams, path: &str, stop: &AtomicBool) -> Result<(), String> {
    std::fs::create_dir_all(recordings_dir()).map_err(|e| e.to_string())?;
    let connection = libwayshot::WayshotConnection::new().map_err(|e| e.to_string())?;
    let output: Option<String> = (!params.output.is_empty()).then(|| params.output.clone());
    let region = if params.mode == "window" || params.mode == "region" {
        params.region
    } else {
        None
    };
    let first =
        crate::shared::wayland_screenshot::capture_with(&connection, output.as_deref(), region)
            .map_err(|e| e.to_string())?;
    let (width, height) = (even(first.width()), even(first.height()));

    let mut child = Command::new(crate::shared::paths::helper_binary())
        .arg("record-pipe")
        .arg(width.to_string())
        .arg(height.to_string())
        .arg(params.framerate.to_string())
        .arg(path)
        .arg(if params.audio_out { "1" } else { "0" })
        .arg(if params.audio_in { "1" } else { "0" })
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn wiredos-helper record-pipe: {e}"))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "wiredos-helper stdin missing".to_owned())?;
    let stderr = child.stderr.take();

    let interval = Duration::from_secs_f64(1.0 / f64::from(params.framerate));
    let mut next = Some(first);
    let mut failure = String::new();
    while !stop.load(Ordering::SeqCst) {
        let began = Instant::now();
        let frame = match next.take() {
            Some(frame) => frame,
            None => match crate::shared::wayland_screenshot::capture_with(
                &connection,
                output.as_deref(),
                region,
            ) {
                Ok(f) => f,
                Err(e) => {
                    failure = e.to_string();
                    break;
                }
            },
        };
        let rgba = frame.crop_imm(0, 0, width, height).to_rgba8();
        if let Err(e) = stdin.write_all(rgba.as_raw()) {
            failure = e.to_string();
            break;
        }
        if let Some(rest) = interval.checked_sub(began.elapsed()) {
            std::thread::sleep(rest);
        }
    }

    // Dropping stdin signals EOF to `wiredos-helper`, triggering EOS + MP4 moov flush.
    drop(stdin);
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        let mut msg = String::new();
        if let Some(mut se) = stderr {
            let _ = se.read_to_string(&mut msg);
        }
        let msg = msg.trim();
        return Err(if !msg.is_empty() {
            msg.to_owned()
        } else if !failure.is_empty() {
            failure
        } else {
            format!("wiredos-helper record-pipe exited with {status}")
        });
    }
    if failure.is_empty() {
        Ok(())
    } else {
        Err(failure)
    }
}

fn register_session(
    path: &str,
    publish: &Publisher,
) -> Result<(StopSignal, FinishedSignal), String> {
    let stop = Arc::new(AtomicBool::new(false));
    let finished = Arc::new((Mutex::new(false), Condvar::new()));
    {
        let mut shared = shared().lock().unwrap_or_else(|e| e.into_inner());
        if shared.session.is_some() {
            return Err("already recording".into());
        }
        shared.error.clear();
        shared.session = Some(Session {
            stop: Arc::clone(&stop),
            finished: Arc::clone(&finished),
            path: path.to_owned(),
            started: Instant::now(),
        });
    }
    publish(json!({ "service": "recorder.state", "data": status() }));
    Ok((stop, finished))
}

fn finish_session(path: String, failure: String, finished: &FinishedSignal, publish: &Publisher) {
    let mut shared = shared().lock().unwrap_or_else(|e| e.into_inner());
    shared.session = None;
    shared.last_path = if failure.is_empty() {
        path
    } else {
        String::new()
    };
    shared.error = failure;
    drop(shared);
    {
        let (lock, cvar) = &**finished;
        let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
        *done = true;
        cvar.notify_all();
    }
    publish(json!({ "service": "recorder.state", "data": status() }));
}

fn portal_request(
    connection: &zbus::blocking::Connection,
    screencast: &zbus::blocking::Proxy<'_>,
    token: &str,
    call: impl FnOnce(&zbus::blocking::Proxy<'_>) -> zbus::Result<zbus::Message>,
) -> Result<std::collections::HashMap<String, zbus::zvariant::OwnedValue>, String> {
    let unique = connection
        .unique_name()
        .ok_or("missing D-Bus unique name")?;
    let req_path = format!(
        "/org/freedesktop/portal/desktop/request/{}/{}",
        sanitize_dbus_sender(unique.as_str()),
        token
    );
    let req_proxy = zbus::blocking::Proxy::new(
        connection,
        "org.freedesktop.portal.Desktop",
        req_path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .map_err(|e| e.to_string())?;
    let mut signals = req_proxy
        .receive_signal("Response")
        .map_err(|e| e.to_string())?;
    call(screencast).map_err(|e| e.to_string())?;
    let msg = signals.next().ok_or("ScreenCast response closed")?;
    let (code, results) = msg
        .body()
        .deserialize::<(
            u32,
            std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
        )>()
        .map_err(|e| e.to_string())?;
    if code != 0 {
        return Err(format!("ScreenCast cancelled or failed (code {code})"));
    }
    Ok(results)
}

fn open_portal_stream() -> Result<
    (
        zbus::blocking::Connection,
        String,
        zbus::zvariant::OwnedFd,
        u32,
    ),
    String,
> {
    use std::collections::HashMap;
    use zbus::zvariant::{ObjectPath, OwnedFd, Value as ZVal};

    let connection = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    let sc = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.ScreenCast",
    )
    .map_err(|e| e.to_string())?;

    let pid = std::process::id();
    let tok1 = format!("wiredos_cs_{pid}");
    let sess_tok = format!("wiredos_sess_{pid}");
    let cs = portal_request(&connection, &sc, &tok1, |p| {
        let mut opts: HashMap<&str, ZVal<'_>> = HashMap::new();
        opts.insert("handle_token", ZVal::from(tok1.as_str()));
        opts.insert("session_handle_token", ZVal::from(sess_tok.as_str()));
        p.call_method("CreateSession", &(opts,))
    })?;
    let session_handle = cs
        .get("session_handle")
        .and_then(|v| String::try_from(v.clone()).ok())
        .ok_or("missing session_handle from ScreenCast")?;

    let tok2 = format!("wiredos_ss_{pid}");
    let session_obj = ObjectPath::try_from(session_handle.as_str()).map_err(|e| e.to_string())?;
    portal_request(&connection, &sc, &tok2, |p| {
        let mut opts: HashMap<&str, ZVal<'_>> = HashMap::new();
        opts.insert("handle_token", ZVal::from(tok2.as_str()));
        opts.insert("types", ZVal::from(3u32));
        opts.insert("cursor_mode", ZVal::from(2u32));
        p.call_method("SelectSources", &(&session_obj, opts))
    })?;

    let tok3 = format!("wiredos_st_{pid}");
    let started = portal_request(&connection, &sc, &tok3, |p| {
        let mut opts: HashMap<&str, ZVal<'_>> = HashMap::new();
        opts.insert("handle_token", ZVal::from(tok3.as_str()));
        p.call_method("Start", &(&session_obj, "", opts))
    })?;
    let streams = started
        .get("streams")
        .and_then(|v| {
            Vec::<(u32, HashMap<String, zbus::zvariant::OwnedValue>)>::try_from(v.clone()).ok()
        })
        .ok_or("missing streams from ScreenCast Start")?;
    let node_id = streams
        .first()
        .map(|s| s.0)
        .ok_or("no ScreenCast stream chosen")?;

    let reply = sc
        .call_method(
            "OpenPipeWireRemote",
            &(&session_obj, HashMap::<&str, ZVal<'_>>::new()),
        )
        .map_err(|e| e.to_string())?;
    let fd: OwnedFd = reply.body().deserialize().map_err(|e| e.to_string())?;
    Ok((connection, session_handle, fd, node_id))
}

fn close_portal_session(connection: &zbus::blocking::Connection, session: &str) {
    if let Ok(object) = zbus::zvariant::ObjectPath::try_from(session)
        && let Ok(proxy) = zbus::blocking::Proxy::new(
            connection,
            "org.freedesktop.portal.Desktop",
            object,
            "org.freedesktop.portal.Session",
        )
    {
        let _ = proxy.call_method("Close", &());
    }
}

fn record_portal(params: &StartParams, path: &str, stop: &AtomicBool) -> Result<(), String> {
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;

    std::fs::create_dir_all(recordings_dir()).map_err(|e| e.to_string())?;
    let (connection, session, fd, node_id) = open_portal_stream()?;
    let raw_fd = fd.as_raw_fd();

    let mut cmd = Command::new(crate::shared::paths::helper_binary());
    cmd.arg("record-portal")
        .arg(raw_fd.to_string())
        .arg(node_id.to_string())
        .arg(path)
        .arg(if params.audio_out { "1" } else { "0" })
        .arg(if params.audio_in { "1" } else { "0" })
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    // SAFETY: clear FD_CLOEXEC solely on the PipeWire fd inherited by
    // `wiredos-helper record-portal` so `pipewiresrc` can open it.
    unsafe {
        cmd.pre_exec(move || {
            let flags = libc::fcntl(raw_fd, libc::F_GETFD);
            if flags >= 0 {
                let _ = libc::fcntl(raw_fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC);
            }
            Ok(())
        });
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            drop(fd);
            close_portal_session(&connection, &session);
            return Err(format!("failed to spawn wiredos-helper record-portal: {e}"));
        }
    };

    let stdin = child.stdin.take();
    let stderr = child.stderr.take();
    while !stop.load(Ordering::SeqCst) {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    // Dropping stdin signals EOF -> EOS + clean MP4 flush inside `wiredos-helper`.
    drop(stdin);
    let status = child.wait().map_err(|e| e.to_string());
    drop(fd);
    close_portal_session(&connection, &session);
    let status = status?;
    if !status.success() {
        let mut msg = String::new();
        if let Some(mut se) = stderr {
            let _ = se.read_to_string(&mut msg);
        }
        let msg = msg.trim();
        return Err(if !msg.is_empty() {
            msg.to_owned()
        } else {
            format!("wiredos-helper record-portal exited with {status}")
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../test/recorder/tests.rs"]
mod tests;
