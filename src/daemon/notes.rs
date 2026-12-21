use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: String,
    pub title: String,
    pub preview: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteDetail {
    pub id: String,
    pub title: String,
    pub content: String,
    pub updated_at: u64,
}

pub struct NotesManager {
    base_dir: PathBuf,
    notes_dir: PathBuf,
}

impl NotesManager {
    pub fn new() -> Self {
        let home = crate::shared::paths::home_dir()
            .to_string_lossy()
            .into_owned();
        let xdg_data =
            std::env::var("XDG_DATA_HOME").unwrap_or_else(|_| format!("{}/.local/share", home));
        let base_dir = PathBuf::from(xdg_data).join("wiredos-notes");
        let notes_dir = base_dir.join("notes");

        let _ = fs::create_dir_all(&notes_dir);

        Self {
            base_dir,
            notes_dir,
        }
    }

    pub fn list(&self) -> Vec<NoteItem> {
        let mut list = Vec::new();
        let index_path = self.base_dir.join("index.json");

        if let Ok(file) = File::open(&index_path) {
            let reader = BufReader::new(file);
            if let Ok(mut items) = serde_json::from_reader::<_, Vec<NoteItem>>(reader) {
                for item in &mut items {
                    item.title = extract_note_title(&item.title, &item.preview);
                }
                return items;
            }
        }

        // Fallback: scan notes directory directly
        if let Ok(entries) = fs::read_dir(&self.notes_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let id = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if !id.is_empty() {
                        let content = fs::read_to_string(&p).unwrap_or_default();
                        let title = extract_note_title("", &content);
                        let stripped = strip_html_tags(&content);
                        let preview: String = stripped.chars().take(80).collect();
                        let updated_at = entry
                            .metadata()
                            .and_then(|m| m.modified())
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs())
                            .unwrap_or(0);

                        list.push(NoteItem {
                            id,
                            title,
                            preview,
                            updated_at,
                        });
                    }
                }
            }
        }

        list.sort_by_key(|note| std::cmp::Reverse(note.updated_at));
        list
    }

    pub fn get(&self, id: &str) -> Option<NoteDetail> {
        let p_html = self.notes_dir.join(format!("{}.html", id));
        let p_md = self.notes_dir.join(format!("{}.md", id));
        let p_txt = self.notes_dir.join(id);

        let path = if p_html.exists() {
            p_html
        } else if p_md.exists() {
            p_md
        } else if p_txt.exists() {
            p_txt
        } else {
            return None;
        };

        let content = fs::read_to_string(&path).ok()?;
        let updated_at = fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let title = extract_note_title("", &content);

        Some(NoteDetail {
            id: id.to_string(),
            title,
            content,
            updated_at,
        })
    }

    pub fn save(&self, id: &str, title: &str, content: &str) -> std::io::Result<()> {
        let target_id = if id.is_empty() {
            format!(
                "note_{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis()
            )
        } else {
            id.to_string()
        };

        let path = self.notes_dir.join(format!("{}.html", target_id));
        let temp_path = self.notes_dir.join(format!("{}.tmp", target_id));

        {
            let mut f = File::create(&temp_path)?;
            f.write_all(content.as_bytes())?;
            f.flush()?;
        }

        fs::rename(&temp_path, &path)?;
        let updated_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let resolved_title = extract_note_title(title, content);
        let stripped = strip_html_tags(content);
        let preview: String = stripped.chars().take(80).collect();

        let mut list = self.list();
        if let Some(existing) = list.iter_mut().find(|n| n.id == target_id) {
            existing.title = resolved_title;
            existing.preview = preview;
            existing.updated_at = updated_at;
        } else {
            list.insert(
                0,
                NoteItem {
                    id: target_id,
                    title: resolved_title,
                    preview,
                    updated_at,
                },
            );
        }
        list.sort_by_key(|note| std::cmp::Reverse(note.updated_at));
        self.write_index(&list);
        Ok(())
    }

    pub fn delete(&self, id: &str) -> std::io::Result<()> {
        let p_html = self.notes_dir.join(format!("{}.html", id));
        let p_md = self.notes_dir.join(format!("{}.md", id));
        let _ = fs::remove_file(p_html);
        let _ = fs::remove_file(p_md);
        let mut list = self.list();
        list.retain(|n| n.id != id);
        self.write_index(&list);
        Ok(())
    }

    fn write_index(&self, list: &[NoteItem]) {
        let index_path = self.base_dir.join("index.json");
        if let Ok(mut f) = File::create(&index_path) {
            let _ = serde_json::to_writer_pretty(&mut f, list);
        }
    }
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                if !out.ends_with(' ') && !out.is_empty() {
                    out.push(' ');
                }
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

pub(crate) fn extract_note_title(explicit_title: &str, content: &str) -> String {
    let clean_explicit = strip_html_tags(explicit_title);
    if !clean_explicit.is_empty() {
        return clean_explicit;
    }
    for line in content.lines() {
        let candidate = strip_html_tags(line.trim_start_matches('#').trim());
        if !candidate.is_empty() {
            return candidate;
        }
    }
    "Untitled".to_string()
}

#[cfg(test)]
#[path = "../../test/notes/tests.rs"]
mod tests;
