mod media;
mod net_watchdog;
mod ocr;

use std::env;
use std::ffi::{CStr, c_void};
use std::process::ExitCode;

#[repr(C)]
struct NvmlUtilization {
    gpu: u32,
    memory: u32,
}

/// Reads `(gpu_usage_pct, gpu_temp_c)` for all NVIDIA GPUs via `libnvidia-ml.so.1`
/// and prints a JSON array of `[usage, temp]` pairs. Exits immediately so `libcuda.so`
/// never stays mapped in `wiredos-daemon`.
fn run_nvml_stats() -> ExitCode {
    type InitFn = unsafe extern "C" fn() -> i32;
    type ShutdownFn = unsafe extern "C" fn() -> i32;
    type CountFn = unsafe extern "C" fn(*mut u32) -> i32;
    type HandleFn = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
    type UtilFn = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> i32;
    type TempFn = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;

    let mut out: Vec<(f64, i32)> = Vec::new();
    unsafe {
        let lib = libc::dlopen(c"libnvidia-ml.so.1".as_ptr(), libc::RTLD_LAZY);
        if !lib.is_null() {
            let sym = |name: &CStr| -> Option<*mut c_void> {
                let ptr = libc::dlsym(lib, name.as_ptr());
                (!ptr.is_null()).then_some(ptr)
            };
            let init_opt =
                sym(c"nvmlInit_v2").map(|p| std::mem::transmute::<*mut c_void, InitFn>(p));
            let shutdown_opt =
                sym(c"nvmlShutdown").map(|p| std::mem::transmute::<*mut c_void, ShutdownFn>(p));
            let count_opt = sym(c"nvmlDeviceGetCount_v2")
                .map(|p| std::mem::transmute::<*mut c_void, CountFn>(p));
            let handle_opt = sym(c"nvmlDeviceGetHandleByIndex_v2")
                .map(|p| std::mem::transmute::<*mut c_void, HandleFn>(p));
            let util_opt = sym(c"nvmlDeviceGetUtilizationRates")
                .map(|p| std::mem::transmute::<*mut c_void, UtilFn>(p));
            let temp_opt = sym(c"nvmlDeviceGetTemperature")
                .map(|p| std::mem::transmute::<*mut c_void, TempFn>(p));

            if let (Some(init), Some(get_count), Some(get_handle), Some(get_util), Some(get_temp)) =
                (init_opt, count_opt, handle_opt, util_opt, temp_opt)
                && init() == 0
            {
                let mut count: u32 = 0;
                if get_count(&mut count) == 0 && count > 0 {
                    out.reserve(count as usize);
                    for i in 0..count {
                        let mut dev: *mut c_void = std::ptr::null_mut();
                        if get_handle(i, &mut dev) != 0 || dev.is_null() {
                            out.push((-1.0, -1));
                            continue;
                        }
                        let mut util = NvmlUtilization { gpu: 0, memory: 0 };
                        let usage = if get_util(dev, &mut util) == 0 {
                            f64::from(util.gpu).clamp(0.0, 100.0)
                        } else {
                            -1.0
                        };
                        let mut temp: u32 = 0;
                        let temp_c = if get_temp(dev, 0, &mut temp) == 0 {
                            temp as i32
                        } else {
                            -1
                        };
                        out.push((usage, temp_c));
                    }
                }
                if let Some(shutdown) = shutdown_opt {
                    let _ = shutdown();
                }
            }
        }
    }

    match serde_json::to_string(&out) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(_) => ExitCode::FAILURE,
    }
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("nvml-stats") => run_nvml_stats(),
        Some("ocr") => {
            let mut path: Option<String> = None;
            let mut languages =
                std::env::var("WIREDOS_OCR_LANG").unwrap_or_else(|_| "auto".to_owned());
            while let Some(arg) = args.next() {
                if arg == "--lang" {
                    if let Some(lang_val) = args.next() {
                        languages = lang_val;
                    } else {
                        eprintln!("usage: wiredos-helper ocr <path> [--lang auto|latin|jp]");
                        return ExitCode::FAILURE;
                    }
                } else if let Some(val) = arg.strip_prefix("--lang=") {
                    languages = val.to_owned();
                } else if path.is_none() {
                    path = Some(arg);
                } else {
                    languages = arg;
                }
            }
            let Some(path) = path else {
                eprintln!("usage: wiredos-helper ocr <path> [--lang auto|latin|jp]");
                return ExitCode::FAILURE;
            };
            ocr::run_ocr(&path, &languages)
        }
        Some("video-thumb") => {
            let (Some(src), Some(dest)) = (args.next(), args.next()) else {
                eprintln!("usage: wiredos-helper video-thumb <src> <dest> [max_dim]");
                return ExitCode::FAILURE;
            };
            let max_dim = args.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            media::run_video_thumb(&src, &dest, max_dim)
        }
        Some("net-watchdog") => net_watchdog::run(args.next()),
        Some("camera-feed") => media::run_camera_feed(),
        Some("video-stream") => {
            let Some(path) = args.next() else {
                eprintln!("usage: wiredos-helper video-stream <path>");
                return ExitCode::FAILURE;
            };
            media::run_video_stream(&path)
        }
        Some("record-pipe") => {
            let (Some(w), Some(h), Some(fps), Some(path), Some(ao), Some(ai)) = (
                args.next().and_then(|s| s.parse::<u32>().ok()),
                args.next().and_then(|s| s.parse::<u32>().ok()),
                args.next().and_then(|s| s.parse::<u32>().ok()),
                args.next(),
                args.next().map(|s| s == "1" || s == "true"),
                args.next().map(|s| s == "1" || s == "true"),
            ) else {
                eprintln!(
                    "usage: wiredos-helper record-pipe <w> <h> <fps> <path> <audio_out> <audio_in>"
                );
                return ExitCode::FAILURE;
            };
            media::run_record_pipe(w, h, fps, &path, ao, ai)
        }
        Some("record-portal") => {
            let (Some(fd), Some(node), Some(path), Some(ao), Some(ai)) = (
                args.next().and_then(|s| s.parse::<i32>().ok()),
                args.next().and_then(|s| s.parse::<u32>().ok()),
                args.next(),
                args.next().map(|s| s == "1" || s == "true"),
                args.next().map(|s| s == "1" || s == "true"),
            ) else {
                eprintln!(
                    "usage: wiredos-helper record-portal <fd> <node_id> <path> <audio_out> <audio_in>"
                );
                return ExitCode::FAILURE;
            };
            media::run_record_portal(fd, node, &path, ao, ai)
        }
        _ => {
            eprintln!(
                "usage: wiredos-helper <nvml-stats|ocr|video-thumb|camera-feed|video-stream|record-pipe|record-portal|net-watchdog>"
            );
            ExitCode::FAILURE
        }
    }
}
