//! Panel de preview — `render_preview` + cachés LRU de texturas/contenido +
//! fetch/apply asíncrono con guarda de generación.

use super::*;

pub(super) fn render_preview(inner: &Rc<RefCell<Inner>>) {
    let (has_sel, kind) = {
        let st = inner.borrow();
        let sel = st.selected;
        match st.items.get(sel as usize) {
            Some(item) => {
                if item.is_image {
                    (true, "image")
                } else if item.is_file {
                    (true, "file")
                } else {
                    (true, "text")
                }
            }
            None => (false, ""),
        }
    };

    if !has_sel {
        let mut st = inner.borrow_mut();
        st.preview_id.clear();
        st.preview_content.set_visible(false);
        st.preview_placeholder.set_visible(true);
        return;
    }

    let (id, mime, size, hash, created) = {
        let st = inner.borrow();
        let item = &st.items[st.selected as usize];
        (
            item.id.clone(),
            item.mime.clone(),
            item.size,
            item.hash.clone(),
            item.created_at,
        )
    };

    let cached_tex = if kind == "image" {
        inner.borrow().image_cache.get(&id).cloned()
    } else {
        None
    };

    {
        let mut st = inner.borrow_mut();
        st.preview_id = id.clone();
        st.preview_gen += 1;
        st.preview_content.set_visible(true);
        st.preview_placeholder.set_visible(false);
        st.preview_video.set_media_stream(gtk4::MediaStream::NONE);
        st.preview_video_wrap.set_visible(false);
        st.preview_file_box.set_visible(false);
        st.preview_link_box.set_visible(false);
        st.preview_link_thumb.set_visible(false);
        st.preview_text_scroll.set_visible(false);
        st.meta_mime.set_text(&mime);
        st.meta_size.set_text(&format_size(size));
        st.meta_date.set_text(&format_date(created));
        st.meta_checksum.set_text(&hash);

        if let Some(ref tex) = cached_tex {
            st.preview_image.set_paintable(Some(tex));
            st.preview_image.set_visible(true);
            st.preview_image_wrap.set_visible(true);
            st.preview_img_placeholder.set_visible(false);
            return;
        } else if kind == "image" {
            // Keep previous image visible while decoding the next one to avoid flicker.
            let had_image =
                st.preview_image_wrap.is_visible() && st.preview_image.paintable().is_some();
            st.preview_img_placeholder.set_visible(!had_image);
        } else {
            st.preview_image.set_visible(false);
            st.preview_image_wrap.set_visible(false);
            st.preview_img_placeholder.set_visible(false);
        }
    }

    let r#gen = inner.borrow().preview_gen;
    fetch_preview_content(inner, r#gen);
}

pub(super) const IMAGE_CACHE_CAP: usize = 24;
pub(super) const CONTENT_CACHE_CAP: usize = 64;

pub(super) fn cache_put_texture(st: &mut Inner, id: String, tex: gdk::Texture) {
    if let std::collections::hash_map::Entry::Occupied(mut e) = st.image_cache.entry(id.clone()) {
        e.insert(tex);
        return;
    }
    while st.image_cache_order.len() >= IMAGE_CACHE_CAP {
        if let Some(old) = st.image_cache_order.pop_front() {
            st.image_cache.remove(&old);
        }
    }
    st.image_cache_order.push_back(id.clone());
    st.image_cache.insert(id, tex);
}

pub(super) fn cache_put_content(st: &mut Inner, id: String, content: String) {
    if content.len() > 65_536 {
        return;
    }
    if let std::collections::hash_map::Entry::Occupied(mut e) = st.content_cache.entry(id.clone()) {
        e.insert(content);
        return;
    }
    while st.content_cache_order.len() >= CONTENT_CACHE_CAP {
        if let Some(old) = st.content_cache_order.pop_front() {
            st.content_cache.remove(&old);
        }
    }
    st.content_cache_order.push_back(id.clone());
    st.content_cache.insert(id, content);
}

/// Fetch the real content (text or image/file path) and render the preview.
pub(super) fn fetch_preview_content(inner: &Rc<RefCell<Inner>>, r#gen: u64) {
    let id = inner.borrow().preview_id.clone();
    if let Some(cached) = inner.borrow().content_cache.get(&id).cloned() {
        apply_preview_content(inner, cached);
        return;
    }
    let weak = Rc::downgrade(inner);
    crate::shell::backend::async_call(
        "clipboard.getContent",
        serde_json::json!({ "id": id }),
        move |res| {
            let content = res
                .ok()
                .and_then(|v| {
                    v.get("content")
                        .and_then(|c| c.as_str())
                        .map(|s| s.to_string())
                })
                .unwrap_or_default();
            let Some(inner) = weak.upgrade() else {
                return;
            };
            {
                let mut st = inner.borrow_mut();
                cache_put_content(&mut st, id, content.clone());
                if st.preview_gen != r#gen {
                    return;
                }
            }
            apply_preview_content(&inner, content);
        },
    );
}

pub(super) fn apply_preview_content(inner: &Rc<RefCell<Inner>>, content: String) {
    use super::preview_data::{
        PreviewKind, classify_path, classify_text, highlight_code_pango, read_file_preview,
        truncate_preview,
    };

    let (is_image, is_file, mime, r#gen) = {
        let st = inner.borrow();
        match st.items.get(st.selected as usize) {
            Some(item) => (
                item.is_image,
                item.is_file,
                item.mime.clone(),
                st.preview_gen,
            ),
            None => return,
        }
    };
    let path = file_path_from_uri(&content);
    let path_kind = if !path.is_empty() {
        classify_path(&path)
    } else {
        None
    };

    if mime.eq_ignore_ascii_case("image/gif") || matches!(path_kind, Some(PreviewKind::Gif)) {
        if !path.is_empty() && std::path::Path::new(&path).exists() {
            spawn_load_gif(inner, path, r#gen);
        } else {
            load_or_fallback(inner, path);
        }
        return;
    }

    if is_image
        || matches!(path_kind, Some(PreviewKind::Image))
        || (is_file && is_image_path(&path))
    {
        load_or_fallback(inner, path);
        return;
    }

    if matches!(path_kind, Some(PreviewKind::Video | PreviewKind::Audio)) && !path.is_empty() {
        let weak_v = Rc::downgrade(inner);
        glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
            let Some(inner) = weak_v.upgrade() else {
                return;
            };
            let st = inner.borrow();
            if st.preview_gen != r#gen {
                return;
            }
            let mf = gtk4::MediaFile::for_filename(&path);
            mf.set_muted(true);
            mf.set_loop(true);
            mf.play();
            st.preview_video.set_media_stream(Some(&mf));
            st.preview_video_wrap.set_visible(true);
        });
        return;
    }

    if is_file && !path.is_empty() {
        match read_file_preview(&path) {
            Ok(text) => {
                let st = inner.borrow();
                let is_html = matches!(path_kind, Some(PreviewKind::Html));
                let is_code = is_html || matches!(path_kind, Some(PreviewKind::Code(_)));
                if is_code {
                    st.preview_text.add_css_class("clip-preview-code");
                    st.preview_text
                        .set_markup(&highlight_code_pango(&text, is_html));
                } else {
                    st.preview_text.remove_css_class("clip-preview-code");
                    st.preview_text.set_text(&truncate_preview(&text));
                }
                st.preview_text.set_visible(true);
                st.preview_text_scroll.set_visible(true);
            }
            Err(hex_dump) => {
                let st = inner.borrow();
                st.preview_file_box.set_visible(true);
                let name = std::path::Path::new(&path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.clone());
                st.preview_file_name.set_text(&name);
                st.preview_text.add_css_class("clip-preview-code");
                st.preview_text.set_text(&hex_dump);
                st.preview_text.set_visible(true);
                st.preview_text_scroll.set_visible(true);
            }
        }
        return;
    }

    let trimmed_url = content.trim();
    let kind = classify_text(
        &content,
        trimmed_url.starts_with("http://") || trimmed_url.starts_with("https://"),
    );
    let st = inner.borrow();
    match kind {
        PreviewKind::Html => {
            st.preview_text.add_css_class("clip-preview-code");
            st.preview_text
                .set_markup(&highlight_code_pango(&content, true));
            st.preview_text.set_visible(true);
            st.preview_text_scroll.set_visible(true);
        }
        PreviewKind::Code(_) => {
            st.preview_text.add_css_class("clip-preview-code");
            st.preview_text
                .set_markup(&highlight_code_pango(&content, false));
            st.preview_text.set_visible(true);
            st.preview_text_scroll.set_visible(true);
        }
        PreviewKind::Link => {
            st.preview_text.remove_css_class("clip-preview-code");
            st.preview_text.set_text(&truncate_preview(&content));
            st.preview_text.set_visible(true);
            st.preview_text_scroll.set_visible(true);
            let url = content.trim().to_string();
            drop(st);
            fetch_link_preview(inner, &url, r#gen);
        }
        _ => {
            st.preview_text.remove_css_class("clip-preview-code");
            st.preview_text.set_text(&truncate_preview(&content));
            st.preview_text.set_visible(true);
            st.preview_text_scroll.set_visible(true);
        }
    }
}
