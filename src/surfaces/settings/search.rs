//! `fuzzyScore` y `filteredSections` (:267-288, icono de sección + orden
//! por score estable).

use super::model::{IndexItem, SectionMeta};

pub fn fuzzy_match(query: &str, target: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    if target.is_empty() {
        return false;
    }
    let lq: Vec<char> = query.to_lowercase().chars().collect();
    let lt: Vec<char> = target.to_lowercase().chars().collect();
    let mut query_index = 0usize;
    for c in lt.iter() {
        if query_index >= lq.len() {
            break;
        }
        if *c == lq[query_index] {
            query_index += 1;
        }
    }
    query_index == lq.len()
}

/// +10 per match on a word boundary (start or after space/`-`/`_`),
/// +5 × longest consecutive run. `-1` when the query is not a subsequence.
pub fn fuzzy_score(query: &str, target: &str) -> i32 {
    if query.is_empty() {
        return 0;
    }
    if target.is_empty() {
        return -1;
    }
    let lq = query.to_lowercase();
    let lt = target.to_lowercase();
    if lt.contains(&lq) {
        return 1000 + (100 - target.chars().count() as i32);
    }
    let lq: Vec<char> = lq.chars().collect();
    let lt: Vec<char> = lt.chars().collect();
    let mut query_index = 0usize;
    let mut score = 0i32;
    let mut consecutive = 0i32;
    let mut max_consecutive = 0i32;
    for i in 0..lt.len() {
        if query_index >= lq.len() {
            break;
        }
        if lt[i] == lq[query_index] {
            query_index += 1;
            consecutive += 1;
            max_consecutive = max_consecutive.max(consecutive);
            if i == 0 || matches!(lt[i - 1], ' ' | '-' | '_') {
                score += 10;
            }
        } else {
            consecutive = 0;
        }
    }
    if query_index == lq.len() {
        score + max_consecutive * 5
    } else {
        -1
    }
}

#[derive(Clone)]
pub struct FilteredItem {
    pub label: String,
    pub section: u8,
    pub sub_section: String,
    pub sub_label: String,
    pub icon: String,
    pub is_icon: bool,
    pub score: i32,
}

/// keywords (substring), take the SECTION icon (not the item icon), sort by
/// score descending (stable, like JS `Array.sort`).
pub fn filtered_sections(
    query: &str,
    items: &[IndexItem],
    model: &[SectionMeta],
) -> Vec<FilteredItem> {
    let q = query.to_lowercase();
    let mut out: Vec<FilteredItem> = items
        .iter()
        .filter(|item| fuzzy_match(&q, &item.label) || item.keywords.contains(q.as_str()))
        .map(|item| {
            let meta = model.iter().find(|m| m.section == item.section);
            FilteredItem {
                label: item.label.clone(),
                section: item.section,
                sub_section: item.sub_section.to_owned(),
                sub_label: item.sub_label.clone(),
                icon: meta
                    .map(|m| m.icon.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| item.icon.to_owned()),
                is_icon: meta.map(|m| m.is_icon).unwrap_or(item.is_icon),
                score: fuzzy_score(&q, &item.label),
            }
        })
        .collect();
    out.sort_by_key(|item| std::cmp::Reverse(item.score));
    out
}
