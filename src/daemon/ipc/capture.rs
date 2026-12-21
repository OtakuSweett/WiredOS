//! Brazos IPC del dominio capture: brazos `screenshot.*`, `ocr.*`, `color.pick`, `tools.trigger`, `lens.upload` y `linkpreview.fetch`.
//! `daemon_main.rs`; el bucle de lectura y el control de flujo viven allí.

use std::os::unix::net::UnixStream;

use super::ArmOutcome;
use crate::*;

pub(super) fn dispatch(
    stream: &mut UnixStream,
    id: i64,
    method: &str,
    params: &serde_json::Value,
    context: &ClientContext,
) -> Option<ArmOutcome> {
    let _ = context;
    match method {
        "linkpreview.fetch" => {
            let url = params
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let timeout_secs = params.get("timeout").and_then(|v| v.as_u64()).unwrap_or(5);
            if let Ok(mut stream_clone) = stream.try_clone() {
                thread::spawn(move || {
                    let meta = fetch_link_preview_meta(&url, timeout_secs);
                    let resp = serde_json::json!({
                        "id": id,
                        "result": meta
                    });
                    let _ = stream_clone.write_all(format!("{}\n", resp).as_bytes());
                });
            }
            Some(ArmOutcome::Done)
        }
        "tools.trigger" => {
            let action = params
                .get("action")
                .and_then(|value| value.as_str())
                .and_then(parse_tool_action);
            let resp = if let Some(action) = action {
                run_tool_action(action);
                serde_json::json!({ "id": id, "result": { "started": true } })
            } else {
                serde_json::json!({ "id": id, "error": "Unsupported tools action" })
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "lens.upload" => {
            let x = params
                .get("x")
                .and_then(|value| value.as_i64())
                .unwrap_or(0);
            let y = params
                .get("y")
                .and_then(|value| value.as_i64())
                .unwrap_or(0);
            let width = params
                .get("width")
                .and_then(|value| value.as_i64())
                .unwrap_or(0);
            let height = params
                .get("height")
                .and_then(|value| value.as_i64())
                .unwrap_or(0);
            let started = start_lens_upload_region(x, y, width, height);
            let resp = if started {
                serde_json::json!({ "id": id, "result": { "started": true } })
            } else {
                serde_json::json!({ "id": id, "error": "Invalid screenshot region" })
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "screenshot.release" => {
            let released =
                wayland_screenshot::release_frames(&std::env::temp_dir(), std::process::id());
            // SAFETY: libc::malloc_trim is safe and returns unused heap pages to the OS.
            unsafe {
                libc::malloc_trim(0);
            }
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": true, "released": released }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "screenshot.frame" => {
            let output = params.get("output").and_then(|v| v.as_str()).unwrap_or("");
            let safe_output: String = output
                .chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-') {
                        ch
                    } else {
                        '_'
                    }
                })
                .collect();
            let out_path = std::env::temp_dir().join(format!(
                "wiredos_frame_{}_{}.png",
                std::process::id(),
                safe_output
            ));
            let resp =
                match wayland_screenshot::capture_frame_raw((!output.is_empty()).then_some(output))
                    .and_then(|frame| {
                        let (width, height) = (frame.width(), frame.height());
                        frame.save(&out_path)?;
                        Ok((width, height))
                    }) {
                    Ok((width, height)) => serde_json::json!({
                        "id": id,
                        "result": { "path": out_path, "width": width, "height": height }
                    }),
                    Err(error) => serde_json::json!({
                        "id": id,
                        "error": format!("Failed to capture frame: {error}")
                    }),
                };
            // SAFETY: frame buffer is dropped above; reclaim freed heap pages.
            unsafe {
                libc::malloc_trim(0);
            }
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "screenshot.finalize" => {
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let clipboard = params
                .get("clipboard")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let resp = match finalize_shell_capture(path, clipboard) {
                Ok(result) => serde_json::json!({ "id": id, "result": result }),
                Err(error) => serde_json::json!({ "id": id, "error": error }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "screenshot.capture" => {
            let mode = params
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("region");
            let output = params.get("output").and_then(|v| v.as_str()).unwrap_or("");
            let x = params.get("x").and_then(|v| v.as_i64()).unwrap_or(0);
            let y = params.get("y").and_then(|v| v.as_i64()).unwrap_or(0);
            let w = params.get("width").and_then(|v| v.as_i64()).unwrap_or(0);
            let h = params.get("height").and_then(|v| v.as_i64()).unwrap_or(0);
            let radius = params.get("radius").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            if mode == "region"
                && w == 0
                && h == 0
                && output.is_empty()
                && params.get("outPath").is_none()
            {
                let resp = if request_shell_region_selection("screenshot").is_ok() {
                    serde_json::json!({ "id": id, "result": { "ok": true } })
                } else {
                    serde_json::json!({
                        "id": id,
                        "error": "Native region selector is unavailable"
                    })
                };
                let _ = stream.write_all(format!("{}\n", resp).as_bytes());
                return Some(ArmOutcome::Continue);
            }
            let clipboard = params
                .get("clipboard")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let out_path = if let Some(p) = params.get("outPath").and_then(|v| v.as_str()) {
                p.to_string()
            } else {
                let dir = crate::shared::paths::home_dir().join("Pictures/Screenshots");
                let _ = fs::create_dir_all(&dir);
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                dir.join(format!("screenshot_{}.png", now))
                    .to_string_lossy()
                    .into_owned()
            };

            let region_result = match mode {
                "region" => wayland_screenshot::checked_region(x, y, w, h)
                    .map(Some)
                    .ok_or_else(|| "Invalid screenshot region".to_string()),
                "window" => active_window_screenshot_region()
                    .map(Some)
                    .map_err(|error| error.to_string()),
                _ => Ok(None),
            };
            let region = match region_result {
                Ok(region) => region,
                Err(error) => {
                    let resp = serde_json::json!({ "id": id, "error": error });
                    let _ = stream.write_all(format!("{}\n", resp).as_bytes());
                    return Some(ArmOutcome::Continue);
                }
            };
            let output_name = if region.is_none() && !output.is_empty() {
                Some(output)
            } else {
                None
            };
            let ok = wayland_screenshot::capture(output_name, region)
                .is_ok_and(|image| image.save(&out_path).is_ok());

            if ok
                && radius > 0
                && let Ok(img) = image::open(&out_path)
            {
                let mut rgba = img.to_rgba8();
                // Tanda 1: shared ported algorithm
                // (wayland_screenshot::apply_corner_radius) so the
                // daemon live path and the shell frozen-crop worker
                // produce identical pixels (DRY).
                wayland_screenshot::apply_corner_radius(&mut rgba, radius);
                let _ = rgba.save(&out_path);
            }

            let clipboard_result = if ok && clipboard {
                fs::read(&out_path)
                    .map_err(|error| error.to_string())
                    .and_then(|bytes| copy_clipboard(bytes, "image/png"))
            } else {
                Ok(())
            };
            let clipboard_copied = ok && clipboard && clipboard_result.is_ok();
            let clipboard_error = clipboard_result.err();
            if let Some(error) = clipboard_error.as_deref() {
                eprintln!("[Screenshot] Saved {out_path} but clipboard copy failed: {error}");
            }
            // SAFETY: capture and clipboard buffers are dropped above; return pages to OS.
            unsafe {
                libc::malloc_trim(0);
            }

            let resp = if ok {
                serde_json::json!({
                    "id": id,
                    "result": {
                        "path": out_path,
                        "clipboard_copied": clipboard_copied,
                        "clipboard_error": clipboard_error
                    }
                })
            } else {
                serde_json::json!({
                    "id": id,
                    "error": "Failed to capture screenshot"
                })
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "screenshot.rotate" => {
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let mut ok = false;
            if !path.is_empty()
                && let Ok(img) = image::open(path)
            {
                let rotated = image::imageops::rotate90(&img);
                if rotated.save(path).is_ok() {
                    ok = true;
                    if let Ok(bytes) = fs::read(path) {
                        let _ = copy_clipboard(bytes, "image/png");
                    }
                }
            }
            let resp = serde_json::json!({ "id": id, "result": { "success": ok } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "screenshot.delete" => {
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let root = crate::shared::paths::home_dir().join("Pictures/Screenshots");
            let success = !path.is_empty() && delete_screenshot_under(&root, Path::new(path));
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": success }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "screenshot.crop" => {
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let x = params.get("x").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as u32;
            let y = params.get("y").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as u32;
            let w = params
                .get("width")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                .max(0) as u32;
            let h = params
                .get("height")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                .max(0) as u32;
            let mut ok = false;
            if !path.is_empty()
                && w > 0
                && h > 0
                && let Ok(mut img) = image::open(path)
            {
                let (iw, ih) = (img.width(), img.height());
                let cx = x.min(iw.saturating_sub(1));
                let cy = y.min(ih.saturating_sub(1));
                let cw = w.min(iw.saturating_sub(cx));
                let ch = h.min(ih.saturating_sub(cy));
                if cw > 0 && ch > 0 {
                    let cropped = image::imageops::crop(&mut img, cx, cy, cw, ch).to_image();
                    if cropped.save(path).is_ok() {
                        ok = true;
                        if let Ok(bytes) = fs::read(path) {
                            let _ = copy_clipboard(bytes, "image/png");
                        }
                    }
                }
            }
            let resp = serde_json::json!({ "id": id, "result": { "success": ok } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "screenshot.save_annotated" => {
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let data = params.get("data").and_then(|v| v.as_str()).unwrap_or("");
            let mut ok = false;
            if !path.is_empty()
                && !data.is_empty()
                && let (Some(decoded), Ok(base_img)) =
                    (decode_annotation_png(data), image::open(path))
                && let Ok(overlay_img) = image::load_from_memory(&decoded)
            {
                let mut base_rgba = base_img.to_rgba8();
                let (bw, bh) = base_rgba.dimensions();
                let overlay_resized = image::imageops::resize(
                    &overlay_img.to_rgba8(),
                    bw,
                    bh,
                    image::imageops::FilterType::Triangle,
                );
                image::imageops::overlay(&mut base_rgba, &overlay_resized, 0, 0);
                if base_rgba.save(path).is_ok() {
                    ok = true;
                    if let Ok(bytes) = fs::read(path) {
                        let _ = copy_clipboard(bytes, "image/png");
                    }
                }
            }
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": ok }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "ocr.text" => {
            let x = params.get("x").and_then(|v| v.as_i64()).unwrap_or(0);
            let y = params.get("y").and_then(|v| v.as_i64()).unwrap_or(0);
            let w = params.get("width").and_then(|v| v.as_i64()).unwrap_or(0);
            let h = params.get("height").and_then(|v| v.as_i64()).unwrap_or(0);
            let langs_arr: Vec<String> = params
                .get("langs")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.as_str().map(|x| x.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let lang_arg = if langs_arr.is_empty() {
                "auto".to_string()
            } else {
                langs_arr.join("+")
            };

            let region = wayland_screenshot::checked_region(x, y, w, h);
            let extracted = wayland_screenshot::capture(None, region)
                .map(|image| ocr::extract(&image, &lang_arg))
                .unwrap_or_default();

            if !extracted.is_empty() {
                let _ = copy_clipboard_text(&extracted);
                send_notification("WiredOS OCR", "", "Text Copied", &extracted, 1);
            }

            let resp = serde_json::json!({
                "id": id,
                "result": { "text": extracted }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "ocr.barcode" => {
            let x = params.get("x").and_then(|v| v.as_i64()).unwrap_or(0);
            let y = params.get("y").and_then(|v| v.as_i64()).unwrap_or(0);
            let w = params.get("width").and_then(|v| v.as_i64()).unwrap_or(0);
            let h = params.get("height").and_then(|v| v.as_i64()).unwrap_or(0);

            let region = wayland_screenshot::checked_region(x, y, w, h);
            let decoded = wayland_screenshot::capture(None, region)
                .map(|image| barcode::decode(&image))
                .unwrap_or_default();

            if !decoded.is_empty() {
                let _ = copy_clipboard_text(&decoded);
                if let Some(url) = barcode::extract_openable_url(&decoded) {
                    match barcode::open_url_in_browser(url) {
                        Ok(()) => {
                            let _ =
                                send_notification("WiredOS QR", "", "URL Copied & Opened", url, 1);
                        }
                        Err(err) => {
                            let _ = send_notification(
                                "WiredOS QR",
                                "",
                                "URL Copied (open failed)",
                                &format!("{url}\n{err}"),
                                1,
                            );
                        }
                    }
                } else {
                    send_notification("WiredOS QR", "", "Barcode/QR Copied", &decoded, 1);
                }
            }

            let resp = serde_json::json!({
                "id": id,
                "result": { "text": decoded }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "color.pick" => {
            let x = params.get("x").and_then(|v| v.as_i64()).unwrap_or(0);
            let y = params.get("y").and_then(|v| v.as_i64()).unwrap_or(0);
            let resp = match pick_color(x, y) {
                Ok(hex) => serde_json::json!({ "id": id, "result": { "color": hex } }),
                Err(error) => serde_json::json!({ "id": id, "error": error }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
