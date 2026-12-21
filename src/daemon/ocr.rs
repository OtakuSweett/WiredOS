use image::{DynamicImage, ImageFormat};
use std::io::Cursor;
use std::path::PathBuf;
use std::process::Command;

pub(crate) fn helper_binary_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("wiredos-helper");
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from("wiredos-helper")
}

pub fn extract(image: &DynamicImage, languages: &str) -> String {
    let mut png = Cursor::new(Vec::new());
    if image.write_to(&mut png, ImageFormat::Png).is_err() {
        return String::new();
    }

    let tmp_path = std::env::temp_dir().join(format!(
        "wiredos_ocr_{}_{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    if std::fs::write(&tmp_path, png.get_ref()).is_err() {
        return String::new();
    }
    drop(png);

    let output = Command::new(helper_binary_path())
        .arg("ocr")
        .arg(&tmp_path)
        .arg(languages)
        .output();
    let _ = std::fs::remove_file(&tmp_path);

    // Return freed PNG buffer pages to the OS immediately.
    unsafe {
        libc::malloc_trim(0);
    }

    match output {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
#[path = "../../test/ocr/tests.rs"]
mod tests;
