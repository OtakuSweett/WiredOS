use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmojiItem {
    pub emoji: String,
    pub name: String,
    pub slug: String,
    pub group: String,
    pub search: String,
    pub skin_tone_support: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct RawEmojiInfo {
    pub name: String,
    pub slug: String,
    pub group: String,
    #[serde(default)]
    pub skin_tone_support: bool,
}

pub struct EmojiEngine {
    emojis: Vec<EmojiItem>,
}

impl EmojiEngine {
    pub fn new<P: AsRef<Path>>(json_path: P) -> Self {
        let mut emojis = Vec::new();
        if let Ok(file) = File::open(json_path) {
            let reader = BufReader::new(file);
            if let Ok(raw_map) = serde_json::from_reader::<_, HashMap<String, RawEmojiInfo>>(reader)
            {
                for (emoji, info) in raw_map {
                    let search = format!("{} {}", info.name, info.slug);
                    emojis.push(EmojiItem {
                        emoji,
                        name: info.name,
                        slug: info.slug,
                        group: info.group,
                        search,
                        skin_tone_support: info.skin_tone_support,
                    });
                }
            }
        }

        // Sort alphabetically by name
        emojis.sort_by(|a, b| a.name.cmp(&b.name));
        Self { emojis }
    }

    pub fn list(&self, offset: usize, limit: usize) -> Vec<EmojiItem> {
        self.emojis
            .iter()
            .skip(offset)
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<EmojiItem> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.list(0, limit);
        }

        let mut matches: Vec<(EmojiItem, i32)> = Vec::new();

        for item in &self.emojis {
            let mut score = 0;
            let name_lower = item.name.to_lowercase();
            let slug_lower = item.slug.to_lowercase();
            let group_lower = item.group.to_lowercase();

            if item.emoji == q {
                score += 100;
            }
            if name_lower.starts_with(&q) {
                score += 50;
            } else if name_lower.contains(&q) {
                score += 30;
            }
            if slug_lower.starts_with(&q) {
                score += 40;
            } else if slug_lower.contains(&q) {
                score += 20;
            }
            if group_lower.contains(&q) {
                score += 10;
            }

            if score > 0 {
                matches.push((item.clone(), score));
            }
        }

        matches.sort_by_key(|item| std::cmp::Reverse(item.1));
        matches
            .into_iter()
            .take(limit)
            .map(|(item, _)| item)
            .collect()
    }
}

#[cfg(test)]
#[path = "../../test/emoji/tests.rs"]
mod tests;
