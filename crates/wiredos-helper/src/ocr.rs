//! Native Rust OCR engine using PaddleOCR ONNX (`PP-OCRv3` mobile det +
//! `latin_PP-OCRv5_mobile_rec` + `japan_PP-OCRv4_rec`) executed via `ort`
//! (ONNX Runtime) on CPU.
//!
//! Defaults to `--lang auto`: detects text once and routes each box between
//! Japanese and Latin recognizers lazily using CJK script checks and mean CTC
//! confidence. Runs inside the ephemeral `wiredos-helper` process so 0 MiB VRAM
//! and 0 MiB RAM remain allocated after returning.

use image::{DynamicImage, Rgb, RgbImage, RgbaImage, imageops::FilterType};
use ndarray::Array4;
use ort::environment::Environment;
use ort::session::{Session, builder::GraphOptimizationLevel};
use ort::value::TensorRef;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

const DET_MODEL_FILE: &str = "det_v3.onnx";
const LATIN_REC_MODEL_FILE: &str = "latin_rec.onnx";
const LATIN_REC_DICT_FILE: &str = "latin_dict.txt";
const JP_REC_MODEL_FILE: &str = "japan_rec.onnx";
const JP_REC_DICT_FILE: &str = "japan_dict.txt";

const BORDER_PAD_PX: u32 = 20;
const DET_MAX_SIDE: u32 = 1280;
const DET_THRESH: f32 = 0.30;
const DET_BOX_THRESH: f32 = 0.50;
const REC_HEIGHT: u32 = 48;
const REC_MAX_WIDTH: u32 = 1280;

// Standard ImageNet normalization used by PP-OCRv3/v4 detection.
const DET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const DET_STD: [f32; 3] = [0.229, 0.224, 0.225];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OcrLang {
    Auto,
    Latin,
    Jp,
}

impl OcrLang {
    fn from_arg(raw: &str) -> Self {
        let lower = raw.trim().to_ascii_lowercase();
        if lower == "jp"
            || lower == "jpn"
            || lower == "ja"
            || lower == "japanese"
            || lower.contains("jpn")
        {
            Self::Jp
        } else if lower == "latin" || lower == "lat" {
            Self::Latin
        } else {
            Self::Auto
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Latin => "latin",
            Self::Jp => "jp",
        }
    }
}

#[derive(Debug, Clone)]
struct RecOutput {
    text: String,
    mean_conf: f32,
}

#[derive(Debug, Clone, Copy)]
struct TextBox {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl TextBox {
    fn height(&self) -> f32 {
        (self.y1 - self.y0).max(1.0)
    }

    fn center_y(&self) -> f32 {
        (self.y0 + self.y1) * 0.5
    }
}

fn is_cjk_char(c: char) -> bool {
    matches!(
        c as u32,
        0x3000..=0x303F // CJK symbols & punctuation
            | 0x3040..=0x309F // Hiragana
            | 0x30A0..=0x30FF // Katakana
            | 0x31F0..=0x31FF // Katakana Phonetic Extensions
            | 0x3400..=0x4DBF // CJK Unified Ideographs Extension A
            | 0x4E00..=0x9FFF // CJK Unified Ideographs
            | 0xF900..=0xFAFF // CJK Compatibility Ideographs
            | 0xFF00..=0xFFEF // Halfwidth and Fullwidth Forms
    )
}

fn cjk_char_count(s: &str) -> usize {
    s.chars().filter(|&c| is_cjk_char(c)).count()
}

fn has_kana(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c as u32, 0x3040..=0x309F | 0x30A0..=0x30FF | 0x31F0..=0x31FF))
}

/// Decides whether a `jp_rec` result is unambiguously CJK/Japanese enough to
/// skip running `latin_rec`.
fn jp_is_confident_cjk(jp: &RecOutput) -> bool {
    let cjk = cjk_char_count(&jp.text);
    if cjk == 0 || jp.mean_conf < 0.72 {
        return false;
    }
    if cjk == 1 && jp.text.contains('一') && !has_kana(&jp.text) {
        return false;
    }
    cjk >= 2 || has_kana(&jp.text) || jp.mean_conf >= 0.85
}

/// Picks the winning result between `jp` and `latin` for a single box in `auto`
/// mode. Returns `(text, used_jp)`.
fn choose_auto_result(jp: &RecOutput, latin: &RecOutput) -> (String, bool) {
    let jp_cjk = cjk_char_count(&jp.text);
    let jp_empty = jp.text.trim().is_empty();
    let latin_empty = latin.text.trim().is_empty();

    if jp_empty && !latin_empty {
        return (latin.text.clone(), false);
    }
    if latin_empty && !jp_empty {
        return (jp.text.clone(), true);
    }
    if jp_cjk == 0 {
        return (latin.text.clone(), false);
    }
    // Single isolated `一` is frequently confused with ASCII `—` or `-`.
    if jp_cjk == 1 && jp.text.trim() == "一" && latin.mean_conf >= 0.50 {
        return (latin.text.clone(), false);
    }
    if (jp_cjk >= 2 || has_kana(&jp.text)) && jp.mean_conf >= 0.65 {
        return (jp.text.clone(), true);
    }
    if latin.mean_conf >= jp.mean_conf {
        (latin.text.clone(), false)
    } else {
        (jp.text.clone(), true)
    }
}

fn join_line_parts(parts: &[String], use_cjk_join: bool) -> String {
    if !use_cjk_join || parts.len() <= 1 {
        return parts.join(" ");
    }
    let mut out = String::new();
    for part in parts {
        if out.is_empty() {
            out.push_str(part);
            continue;
        }
        let prev_cjk = out.chars().last().is_some_and(is_cjk_char);
        let next_cjk = part.chars().next().is_some_and(is_cjk_char);
        if !prev_cjk && !next_cjk {
            out.push(' ');
        }
        out.push_str(part);
    }
    out
}

fn models_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"));
            home.join(".local/share")
        });
    base.join("wiredos/ocr")
}

/// Samples the median border color of an RGBA image (ignoring mostly
/// transparent pixels) to use as a solid background for flattening and padding.
fn sample_border_bg(rgba: &RgbaImage) -> Rgb<u8> {
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return Rgb([255, 255, 255]);
    }
    let mut rs = Vec::new();
    let mut gs = Vec::new();
    let mut bs = Vec::new();

    let step_x = (w / 32).max(1);
    let step_y = (h / 32).max(1);

    let mut push = |x: u32, y: u32| {
        let p = rgba.get_pixel(x, y);
        if p[3] >= 128 {
            rs.push(p[0]);
            gs.push(p[1]);
            bs.push(p[2]);
        }
    };

    for x in (0..w).step_by(step_x as usize) {
        push(x, 0);
        push(x, h - 1);
    }
    for y in (0..h).step_by(step_y as usize) {
        push(0, y);
        push(w - 1, y);
    }

    if rs.is_empty() {
        return Rgb([255, 255, 255]);
    }
    rs.sort_unstable();
    gs.sort_unstable();
    bs.sort_unstable();
    let mid = rs.len() / 2;
    Rgb([rs[mid], gs[mid], bs[mid]])
}

/// Flattens RGBA onto a solid background color (sampled from the borders) so
/// transparent pixels never become black, and adds a padding margin in that
/// same background color so edge glyphs are not clipped.
pub fn preprocess_for_ocr(img: &DynamicImage) -> (RgbImage, Rgb<u8>) {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let bg = sample_border_bg(&rgba);

    let mut flat = RgbImage::new(w, h);
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = f32::from(p[3]) / 255.0;
        let inv = 1.0 - a;
        let r = (f32::from(p[0]) * a + f32::from(bg[0]) * inv).round() as u8;
        let g = (f32::from(p[1]) * a + f32::from(bg[1]) * inv).round() as u8;
        let b = (f32::from(p[2]) * a + f32::from(bg[2]) * inv).round() as u8;
        flat.put_pixel(x, y, Rgb([r, g, b]));
    }

    if h > 0 && h < 36 {
        let scale = 1.5_f32;
        let nw = ((w as f32) * scale).round().max(1.0) as u32;
        let nh = ((h as f32) * scale).round().max(1.0) as u32;
        flat = image::imageops::resize(&flat, nw, nh, FilterType::Triangle);
    }

    let (fw, fh) = flat.dimensions();
    let pw = fw + BORDER_PAD_PX * 2;
    let ph = fh + BORDER_PAD_PX * 2;
    let mut padded = RgbImage::from_pixel(pw, ph, bg);
    image::imageops::overlay(
        &mut padded,
        &flat,
        i64::from(BORDER_PAD_PX),
        i64::from(BORDER_PAD_PX),
    );
    (padded, bg)
}

fn invert_image(src: &RgbImage) -> RgbImage {
    let (w, h) = src.dimensions();
    let mut out = RgbImage::new(w, h);
    for (x, y, p) in src.enumerate_pixels() {
        out.put_pixel(x, y, Rgb([255 - p[0], 255 - p[1], 255 - p[2]]));
    }
    out
}

/// Runs PP-OCR detection and returns axis-aligned text boxes in `rgb` coords.
fn detect_boxes(det_session: &mut Session, rgb: &RgbImage) -> Result<Vec<TextBox>, String> {
    let (orig_w, orig_h) = rgb.dimensions();
    if orig_w == 0 || orig_h == 0 {
        return Ok(Vec::new());
    }

    let max_dim = orig_w.max(orig_h);
    let scale = if max_dim > DET_MAX_SIDE {
        DET_MAX_SIDE as f32 / max_dim as f32
    } else {
        1.0
    };

    let resized_w = ((orig_w as f32 * scale).round() as u32).max(32);
    let resized_h = ((orig_h as f32 * scale).round() as u32).max(32);

    let pad_w = resized_w.div_ceil(32) * 32;
    let pad_h = resized_h.div_ceil(32) * 32;

    let resized = if resized_w != orig_w || resized_h != orig_h {
        image::imageops::resize(rgb, resized_w, resized_h, FilterType::Triangle)
    } else {
        rgb.clone()
    };

    let mut input = Array4::<f32>::zeros((1, 3, pad_h as usize, pad_w as usize));
    for y in 0..resized_h {
        for x in 0..resized_w {
            let p = resized.get_pixel(x, y);
            for c in 0..3 {
                let v = f32::from(p[c]) / 255.0;
                input[[0, c, y as usize, x as usize]] = (v - DET_MEAN[c]) / DET_STD[c];
            }
        }
    }

    let input_tensor = TensorRef::from_array_view(&input).map_err(|e| e.to_string())?;
    let outputs = det_session
        .run(ort::inputs![input_tensor])
        .map_err(|e| e.to_string())?;

    let (_, output) = outputs
        .iter()
        .next()
        .ok_or("det model returned no output")?;
    let (shape, data) = output
        .try_extract_tensor::<f32>()
        .map_err(|e| e.to_string())?;

    if shape.len() < 4 {
        return Err(format!("unexpected det output rank: {}", shape.len()));
    }
    let out_h = shape[2] as usize;
    let out_w = shape[3] as usize;
    if out_h == 0 || out_w == 0 || data.len() < out_h * out_w {
        return Ok(Vec::new());
    }

    let inv_scale_x = (orig_w as f32) / (resized_w as f32);
    let inv_scale_y = (orig_h as f32) / (resized_h as f32);

    let mut visited = vec![false; out_h * out_w];
    let mut stack = Vec::<(usize, usize)>::new();
    let mut boxes = Vec::<TextBox>::new();

    for sy in 0..out_h.min(resized_h as usize) {
        for sx in 0..out_w.min(resized_w as usize) {
            let idx = sy * out_w + sx;
            if visited[idx] || data[idx] <= DET_THRESH {
                continue;
            }
            visited[idx] = true;
            stack.push((sx, sy));

            let mut min_x = sx;
            let mut max_x = sx;
            let mut min_y = sy;
            let mut max_y = sy;
            let mut count: u32 = 0;
            let mut score_sum: f32 = 0.0;

            while let Some((cx, cy)) = stack.pop() {
                let cidx = cy * out_w + cx;
                count += 1;
                score_sum += data[cidx];
                if cx < min_x {
                    min_x = cx;
                }
                if cx > max_x {
                    max_x = cx;
                }
                if cy < min_y {
                    min_y = cy;
                }
                if cy > max_y {
                    max_y = cy;
                }

                if cx > 0 {
                    let ni = cy * out_w + (cx - 1);
                    if !visited[ni] && data[ni] > DET_THRESH {
                        visited[ni] = true;
                        stack.push((cx - 1, cy));
                    }
                }
                if cx + 1 < out_w.min(resized_w as usize) {
                    let ni = cy * out_w + (cx + 1);
                    if !visited[ni] && data[ni] > DET_THRESH {
                        visited[ni] = true;
                        stack.push((cx + 1, cy));
                    }
                }
                if cy > 0 {
                    let ni = (cy - 1) * out_w + cx;
                    if !visited[ni] && data[ni] > DET_THRESH {
                        visited[ni] = true;
                        stack.push((cx, cy - 1));
                    }
                }
                if cy + 1 < out_h.min(resized_h as usize) {
                    let ni = (cy + 1) * out_w + cx;
                    if !visited[ni] && data[ni] > DET_THRESH {
                        visited[ni] = true;
                        stack.push((cx, cy + 1));
                    }
                }
            }

            if count < 12 {
                continue;
            }
            let mean_score = score_sum / (count as f32);
            if mean_score < DET_BOX_THRESH {
                continue;
            }

            let bw = (max_x - min_x + 1) as f32;
            let bh = (max_y - min_y + 1) as f32;
            if bw < 3.0 || bh < 3.0 {
                continue;
            }

            // Unclip slightly wider to recover end-of-line `。`, `?`, dakuten `が`, and accents.
            let pad_x = (bh * 0.65).max(8.0);
            let pad_y = (bh * 0.45).max(5.0);

            let x0 = ((min_x as f32 - pad_x) * inv_scale_x).clamp(0.0, orig_w as f32);
            let y0 = ((min_y as f32 - pad_y) * inv_scale_y).clamp(0.0, orig_h as f32);
            let x1 = (((max_x + 1) as f32 + pad_x) * inv_scale_x).clamp(0.0, orig_w as f32);
            let y1 = (((max_y + 1) as f32 + pad_y) * inv_scale_y).clamp(0.0, orig_h as f32);

            if x1 > x0 + 2.0 && y1 > y0 + 2.0 {
                boxes.push(TextBox { x0, y0, x1, y1 });
            }
        }
    }

    Ok(boxes)
}

/// Groups boxes into lines by vertical overlap / center-Y proximity and sorts
/// each line left-to-right.
fn group_boxes_into_lines(mut boxes: Vec<TextBox>) -> Vec<Vec<TextBox>> {
    if boxes.is_empty() {
        return Vec::new();
    }

    let mut heights: Vec<f32> = boxes.iter().map(TextBox::height).collect();
    heights.sort_by(|a, b| a.total_cmp(b));
    let median_h = heights[heights.len() / 2];
    let y_tol = (median_h * 0.55).max(6.0);

    boxes.sort_by(|a, b| a.center_y().total_cmp(&b.center_y()));

    let mut lines: Vec<Vec<TextBox>> = Vec::new();
    for b in boxes {
        if let Some(last_line) = lines.last_mut() {
            let line_cy: f32 =
                last_line.iter().map(TextBox::center_y).sum::<f32>() / (last_line.len() as f32);
            if (b.center_y() - line_cy).abs() <= y_tol {
                last_line.push(b);
                continue;
            }
        }
        lines.push(vec![b]);
    }

    for line in &mut lines {
        line.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    }
    lines
}

/// Runs PP-OCR CTC recognition on a single cropped line/box image,
/// returning decoded text and mean max-confidence over emitted tokens.
fn recognize_crop(
    rec_session: &mut Session,
    crop: &RgbImage,
    dict: &[String],
) -> Result<RecOutput, String> {
    let (cw, ch) = crop.dimensions();
    if cw == 0 || ch == 0 {
        return Ok(RecOutput {
            text: String::new(),
            mean_conf: 0.0,
        });
    }

    let ratio = (cw as f32) / (ch as f32);
    let target_w = ((REC_HEIGHT as f32 * ratio).ceil() as u32).clamp(16, REC_MAX_WIDTH);
    let resized = image::imageops::resize(crop, target_w, REC_HEIGHT, FilterType::Triangle);

    let mut input = Array4::<f32>::zeros((1, 3, REC_HEIGHT as usize, target_w as usize));
    for y in 0..REC_HEIGHT {
        for x in 0..target_w {
            let p = resized.get_pixel(x, y);
            for c in 0..3 {
                // PP-OCR recognition expects [-1, 1] normalization.
                let v = (f32::from(p[c]) / 255.0 - 0.5) / 0.5;
                input[[0, c, y as usize, x as usize]] = v;
            }
        }
    }

    let input_tensor = TensorRef::from_array_view(&input).map_err(|e| e.to_string())?;
    let outputs = rec_session
        .run(ort::inputs![input_tensor])
        .map_err(|e| e.to_string())?;

    let (_, output) = outputs
        .iter()
        .next()
        .ok_or("rec model returned no output")?;
    let (shape, data) = output
        .try_extract_tensor::<f32>()
        .map_err(|e| e.to_string())?;

    if shape.len() < 3 {
        return Err(format!("unexpected rec output rank: {}", shape.len()));
    }
    let steps = shape[1] as usize;
    let classes = shape[2] as usize;
    if steps == 0 || classes == 0 || data.len() < steps * classes {
        return Ok(RecOutput {
            text: String::new(),
            mean_conf: 0.0,
        });
    }

    let mut text = String::new();
    let mut prev_idx: usize = 0;
    let mut conf_sum: f32 = 0.0;
    let mut conf_count: u32 = 0;

    for t in 0..steps {
        let row = &data[t * classes..(t + 1) * classes];
        let mut best_idx = 0usize;
        let mut best_val = f32::NEG_INFINITY;
        for (i, &v) in row.iter().enumerate() {
            if v > best_val {
                best_val = v;
                best_idx = i;
            }
        }
        if best_idx != 0 && best_idx != prev_idx {
            if best_idx <= dict.len() {
                text.push_str(&dict[best_idx - 1]);
            } else if best_idx == dict.len() + 1 {
                text.push(' ');
            }
            conf_sum += best_val.clamp(0.0, 1.0);
            conf_count += 1;
        }
        prev_idx = best_idx;
    }

    let mean_conf = if conf_count > 0 {
        conf_sum / (conf_count as f32)
    } else {
        0.0
    };

    Ok(RecOutput {
        text: text.trim().to_string(),
        mean_conf,
    })
}

fn load_dict(path: &PathBuf) -> Result<Vec<String>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    Ok(raw.lines().map(|l| l.to_string()).collect())
}

fn build_session(
    env: &Environment,
    model_path: &PathBuf,
    threads: usize,
) -> Result<Session, String> {
    Session::builder(env)
        .map_err(|e| e.to_string())?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| e.to_string())?
        .with_intra_threads(threads)
        .map_err(|e| e.to_string())?
        .commit_from_file(model_path)
        .map_err(|e| e.to_string())
}

struct LazyRec {
    model_path: PathBuf,
    dict_path: PathBuf,
    session: Option<Session>,
    dict: Option<Vec<String>>,
    elapsed_ms: u128,
}

impl LazyRec {
    fn new(model_path: PathBuf, dict_path: PathBuf) -> Self {
        Self {
            model_path,
            dict_path,
            session: None,
            dict: None,
            elapsed_ms: 0,
        }
    }

    fn available(&self) -> bool {
        self.model_path.is_file() && self.dict_path.is_file()
    }

    fn run(
        &mut self,
        env: &Environment,
        threads: usize,
        crop: &RgbImage,
    ) -> Result<RecOutput, String> {
        if self.session.is_none() {
            let d = load_dict(&self.dict_path)?;
            let s = build_session(env, &self.model_path, threads)?;
            self.dict = Some(d);
            self.session = Some(s);
        }
        let t0 = Instant::now();
        let (Some(sess), Some(dict)) = (self.session.as_mut(), self.dict.as_deref()) else {
            return Err("recognizer failed to initialize".to_string());
        };
        let out = recognize_crop(sess, crop, dict);
        self.elapsed_ms += t0.elapsed().as_millis();
        out
    }
}

fn recognize_box(
    lang: OcrLang,
    env: &Environment,
    threads: usize,
    crop: &RgbImage,
    jp: &mut LazyRec,
    latin: &mut LazyRec,
    debug: bool,
) -> (String, bool) {
    match lang {
        OcrLang::Latin => match latin.run(env, threads, crop) {
            Ok(out) => (out.text, false),
            Err(e) => {
                if debug {
                    eprintln!("wiredos-helper ocr: latin rec error: {e}");
                }
                (String::new(), false)
            }
        },
        OcrLang::Jp => match jp.run(env, threads, crop) {
            Ok(out) => (out.text, true),
            Err(e) => {
                if debug {
                    eprintln!("wiredos-helper ocr: jp rec error: {e}");
                }
                (String::new(), true)
            }
        },
        OcrLang::Auto => {
            let jp_out = if jp.available() {
                jp.run(env, threads, crop).ok()
            } else {
                None
            };
            if let Some(ref jo) = jp_out
                && jp_is_confident_cjk(jo)
            {
                return (jo.text.clone(), true);
            }
            let latin_out = if latin.available() {
                latin.run(env, threads, crop).ok()
            } else {
                None
            };
            match (jp_out, latin_out) {
                (Some(jo), Some(lo)) => choose_auto_result(&jo, &lo),
                (Some(jo), None) => (jo.text, true),
                (None, Some(lo)) => (lo.text, false),
                (None, None) => (String::new(), false),
            }
        }
    }
}

/// Runs native PP-OCR ONNX inference on an image file path and prints UTF-8 text.
pub fn run_ocr(path: &str, languages: &str) -> ExitCode {
    let t_total = Instant::now();
    let debug = std::env::var_os("WIREDOS_OCR_DEBUG").is_some();
    let lang = OcrLang::from_arg(languages);

    let dir = models_dir();
    let det_path = dir.join(DET_MODEL_FILE);
    let mut jp = LazyRec::new(dir.join(JP_REC_MODEL_FILE), dir.join(JP_REC_DICT_FILE));
    let mut latin = LazyRec::new(
        dir.join(LATIN_REC_MODEL_FILE),
        dir.join(LATIN_REC_DICT_FILE),
    );

    if !det_path.is_file() {
        eprintln!(
            "wiredos-helper ocr ({}): missing detection model '{}'",
            lang.label(),
            det_path.display()
        );
        return ExitCode::FAILURE;
    }
    match lang {
        OcrLang::Latin if !latin.available() => {
            eprintln!(
                "wiredos-helper ocr (latin): missing models in {} (expected {}, {})",
                dir.display(),
                LATIN_REC_MODEL_FILE,
                LATIN_REC_DICT_FILE
            );
            return ExitCode::FAILURE;
        }
        OcrLang::Jp if !jp.available() => {
            eprintln!(
                "wiredos-helper ocr (jp): missing models in {} (expected {}, {})",
                dir.display(),
                JP_REC_MODEL_FILE,
                JP_REC_DICT_FILE
            );
            return ExitCode::FAILURE;
        }
        OcrLang::Auto => {
            if !jp.available() && !latin.available() {
                eprintln!(
                    "wiredos-helper ocr (auto): no recognition models found in {}",
                    dir.display()
                );
                return ExitCode::FAILURE;
            }
            if !jp.available() {
                eprintln!(
                    "wiredos-helper ocr (auto): warning: Japanese model missing ({}), using latin only",
                    JP_REC_MODEL_FILE
                );
            }
            if !latin.available() {
                eprintln!(
                    "wiredos-helper ocr (auto): warning: Latin model missing ({}), using jp only",
                    LATIN_REC_MODEL_FILE
                );
            }
        }
        _ => {}
    }

    let img = match image::open(path) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("wiredos-helper ocr: failed to open image '{path}': {e}");
            return ExitCode::FAILURE;
        }
    };

    let t_pre = Instant::now();
    let (processed, _bg) = preprocess_for_ocr(&img);
    let pre_ms = t_pre.elapsed().as_millis();

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 8);

    let t_load = Instant::now();
    let env = match ort::init().build() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("wiredos-helper ocr: failed to initialize ONNX Runtime environment: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut det_session = match build_session(&env, &det_path, threads) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("wiredos-helper ocr: failed to load det model: {e}");
            return ExitCode::FAILURE;
        }
    };
    let load_ms = t_load.elapsed().as_millis();

    let t_det = Instant::now();
    let mut boxes = match detect_boxes(&mut det_session, &processed) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("wiredos-helper ocr: detection failed: {e}");
            return ExitCode::FAILURE;
        }
    };

    let mut work_img = processed;
    if boxes.is_empty() {
        let inverted = invert_image(&work_img);
        if let Ok(inv_boxes) = detect_boxes(&mut det_session, &inverted)
            && !inv_boxes.is_empty()
        {
            boxes = inv_boxes;
            work_img = inverted;
        }
    }
    let det_ms = t_det.elapsed().as_millis();

    let mut output_lines: Vec<String> = Vec::new();
    let mut used_jp_any = false;
    let mut used_latin_any = false;

    if boxes.is_empty() {
        let (w, h) = work_img.dimensions();
        if w > 0 && h > 0 && (w as f32) >= (h as f32) * 2.0 {
            let (txt, used_jp) =
                recognize_box(lang, &env, threads, &work_img, &mut jp, &mut latin, debug);
            if !txt.is_empty() {
                if used_jp {
                    used_jp_any = true;
                } else {
                    used_latin_any = true;
                }
                output_lines.push(txt);
            }
        }
    } else {
        let lines = group_boxes_into_lines(boxes);
        let (iw, ih) = work_img.dimensions();
        for line in lines {
            let mut parts: Vec<String> = Vec::new();
            let mut line_has_jp = false;
            for b in line {
                let x = (b.x0.floor().max(0.0) as u32).min(iw.saturating_sub(1));
                let y = (b.y0.floor().max(0.0) as u32).min(ih.saturating_sub(1));
                let cw = (b.x1.ceil() as u32).saturating_sub(x).min(iw - x);
                let ch = (b.y1.ceil() as u32).saturating_sub(y).min(ih - y);
                if cw < 3 || ch < 3 {
                    continue;
                }
                let crop = image::imageops::crop_imm(&work_img, x, y, cw, ch).to_image();
                let (txt, used_jp) =
                    recognize_box(lang, &env, threads, &crop, &mut jp, &mut latin, debug);
                if !txt.is_empty() {
                    if used_jp {
                        used_jp_any = true;
                        line_has_jp = true;
                    } else {
                        used_latin_any = true;
                    }
                    parts.push(txt);
                }
            }
            if !parts.is_empty() {
                output_lines.push(join_line_parts(&parts, line_has_jp));
            }
        }
    }
    let total_ms = t_total.elapsed().as_millis();

    let winner = match (used_jp_any, used_latin_any) {
        (true, true) => "mix",
        (true, false) => "jp",
        (false, true) => "latin",
        (false, false) => lang.label(),
    };

    if debug {
        eprintln!(
            "ocr timing ({winner}): load={load_ms}ms pre={pre_ms}ms det={det_ms}ms rec_jp={}ms rec_latin={}ms total={total_ms}ms threads={threads}",
            jp.elapsed_ms, latin.elapsed_ms
        );
    }

    let result = output_lines.join("\n");
    let trimmed = result.trim();
    if trimmed.is_empty() {
        eprintln!("wiredos-helper ocr: no text detected in '{path}'");
        return ExitCode::FAILURE;
    }

    print!("{trimmed}");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(text: &str, mean_conf: f32) -> RecOutput {
        RecOutput {
            text: text.to_string(),
            mean_conf,
        }
    }

    #[test]
    fn auto_picks_jp_for_clear_japanese() {
        let jp = rec("東京の夜はとても静かです。", 0.94);
        let latin = rec("XXXXXX", 0.55);
        let (txt, used_jp) = choose_auto_result(&jp, &latin);
        assert!(used_jp);
        assert_eq!(txt, jp.text);
    }

    #[test]
    fn auto_picks_latin_for_spanish_accents() {
        let jp = rec("Configuracion rapida", 0.80);
        let latin = rec("Configuración rápida: ¿está bien ñandú?", 0.91);
        let (txt, used_jp) = choose_auto_result(&jp, &latin);
        assert!(!used_jp);
        assert_eq!(txt, latin.text);
    }

    #[test]
    fn auto_disambiguates_isolated_ichi_dash() {
        let jp = rec("一", 0.82);
        let latin = rec("—", 0.78);
        let (txt, used_jp) = choose_auto_result(&jp, &latin);
        assert!(!used_jp);
        assert_eq!(txt, "—");
    }

    #[test]
    fn auto_falls_back_to_latin_on_low_conf_cjk() {
        let jp = rec("漢", 0.40);
        let latin = rec("H", 0.75);
        let (txt, used_jp) = choose_auto_result(&jp, &latin);
        assert!(!used_jp);
        assert_eq!(txt, "H");
    }

    #[test]
    fn join_line_parts_respects_cjk_and_ascii_spacing() {
        let mixed = vec![
            "設定完了：".to_string(),
            "CPU".to_string(),
            "モード".to_string(),
        ];
        assert_eq!(join_line_parts(&mixed, true), "設定完了：CPUモード");

        let ascii = vec!["hello".to_string(), "world".to_string()];
        assert_eq!(join_line_parts(&ascii, true), "hello world");
    }
}
