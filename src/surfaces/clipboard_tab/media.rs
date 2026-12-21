//! Media — caché de link preview + loaders asíncronos GIF/imagen con guarda
//! de generación + scroll-into-view.

use super::*;

pub(super) const LINK_CACHE_CAP: usize = 32;

pub(super) fn cache_put_link(st: &mut Inner, url: String, entry: CachedLinkPreview) {
    if let std::collections::hash_map::Entry::Occupied(mut e) = st.link_cache.entry(url.clone()) {
        e.insert(entry);
        return;
    }
    while st.link_cache_order.len() >= LINK_CACHE_CAP {
        if let Some(old) = st.link_cache_order.pop_front() {
            st.link_cache.remove(&old);
        }
    }
    st.link_cache_order.push_back(url.clone());
    st.link_cache.insert(url, entry);
}

pub(super) fn apply_cached_link(st: &Inner, cached: &CachedLinkPreview) {
    st.preview_link_site.set_text(&cached.site);
    st.preview_link_site.set_visible(!cached.site.is_empty());
    st.preview_link_title.set_text(&cached.title);
    st.preview_link_title.set_visible(!cached.title.is_empty());
    st.preview_link_desc.set_text(&cached.desc);
    st.preview_link_desc.set_visible(!cached.desc.is_empty());
    st.preview_link_url.set_text(&cached.url);
    st.preview_link_url.set_visible(!cached.url.is_empty());
    if let Some(ref tex) = cached.thumb {
        st.preview_link_thumb.set_paintable(Some(tex));
        st.preview_link_thumb.set_visible(true);
    } else {
        st.preview_link_thumb.set_visible(false);
    }
    st.preview_link_box.set_visible(true);
    st.preview_text.set_visible(false);
}

pub(super) fn fetch_link_preview(inner: &Rc<RefCell<Inner>>, url: &str, r#gen: u64) {
    if let Some(cached) = inner.borrow().link_cache.get(url).cloned() {
        let st = inner.borrow();
        if st.preview_gen == r#gen {
            apply_cached_link(&st, &cached);
        }
        return;
    }

    let url_owned = url.to_string();
    let weak = Rc::downgrade(inner);
    crate::shell::backend::async_call(
        "linkpreview.fetch",
        serde_json::json!({ "url": url, "timeout": 2 }),
        move |res| {
            let Ok(meta) = res else {
                return;
            };
            if meta.get("error").is_some() {
                return;
            }
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let site = meta
                .get("site_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let title = meta
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let desc = meta
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let image_url = meta
                .get("image")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if title.is_empty() && desc.is_empty() && image_url.is_empty() {
                return;
            }
            let entry = CachedLinkPreview {
                url: url_owned.clone(),
                site,
                title,
                desc,
                thumb: None,
            };
            {
                let mut st = inner.borrow_mut();
                cache_put_link(&mut st, url_owned.clone(), entry.clone());
                if st.preview_gen != r#gen {
                    return;
                }
                apply_cached_link(&st, &entry);
            }

            if !image_url.is_empty() {
                let weak_img = Rc::downgrade(&inner);
                let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
                std::thread::spawn(move || {
                    let config = ureq::Agent::config_builder()
                        .timeout_global(Some(std::time::Duration::from_secs(2)))
                        .build();
                    let agent: ureq::Agent = config.into();
                    if let Ok(mut resp) = agent.get(&image_url).call()
                        && let Ok(bytes) = resp.body_mut().read_to_vec()
                    {
                        let _ = tx.send(bytes);
                    }
                });
                glib::timeout_add_local(std::time::Duration::from_millis(25), move || {
                    match rx.try_recv() {
                        Ok(bytes) => {
                            if let Some(inner) = weak_img.upgrade() {
                                let glib_bytes = glib::Bytes::from_owned(bytes);
                                if let Ok(tex) = gdk::Texture::from_bytes(&glib_bytes) {
                                    let mut st = inner.borrow_mut();
                                    if let Some(cached) = st.link_cache.get_mut(&url_owned) {
                                        cached.thumb = Some(tex.clone());
                                    }
                                    if st.preview_gen == r#gen {
                                        st.preview_link_thumb.set_paintable(Some(&tex));
                                        st.preview_link_thumb.set_visible(true);
                                    }
                                }
                            }
                            glib::ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            glib::ControlFlow::Break
                        }
                    }
                });
            }
        },
    );
}

pub(super) fn spawn_load_gif(inner: &Rc<RefCell<Inner>>, path: String, r#gen: u64) {
    let Ok(anim) = gtk4::gdk_pixbuf::PixbufAnimation::from_file(&path) else {
        spawn_load_image(inner, path, r#gen);
        return;
    };
    if anim.is_static_image() {
        spawn_load_image(inner, path, r#gen);
        return;
    }
    let iter = anim.iter(None);
    let weak = Rc::downgrade(inner);
    let show_frame = move || -> bool {
        let Some(inner) = weak.upgrade() else {
            return false;
        };
        let st = inner.borrow();
        if st.preview_gen != r#gen {
            return false;
        }
        iter.advance(std::time::SystemTime::now());
        let pb = iter.pixbuf();
        let tex = gdk::MemoryTexture::new(
            pb.width(),
            pb.height(),
            if pb.has_alpha() {
                gdk::MemoryFormat::R8g8b8a8
            } else {
                gdk::MemoryFormat::R8g8b8
            },
            &pb.read_pixel_bytes(),
            pb.rowstride() as usize,
        );
        st.preview_image.set_paintable(Some(&tex));
        st.preview_image.set_visible(true);
        st.preview_image_wrap.set_visible(true);
        st.preview_img_placeholder.set_visible(false);
        true
    };
    if show_frame() {
        let weak2 = Rc::downgrade(inner);
        let iter2 = anim.iter(None);
        glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
            let Some(inner) = weak2.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let st = inner.borrow();
            if st.preview_gen != r#gen {
                return glib::ControlFlow::Break;
            }
            iter2.advance(std::time::SystemTime::now());
            let pb = iter2.pixbuf();
            let tex = gdk::MemoryTexture::new(
                pb.width(),
                pb.height(),
                if pb.has_alpha() {
                    gdk::MemoryFormat::R8g8b8a8
                } else {
                    gdk::MemoryFormat::R8g8b8
                },
                &pb.read_pixel_bytes(),
                pb.rowstride() as usize,
            );
            st.preview_image.set_paintable(Some(&tex));
            glib::ControlFlow::Continue
        });
    }
}

pub(super) fn load_or_fallback(inner: &Rc<RefCell<Inner>>, path: String) {
    if !path.is_empty() && std::path::Path::new(&path).exists() {
        let r#gen = inner.borrow().preview_gen;
        spawn_load_image(inner, path, r#gen);
        return;
    }
    // Fallback: daemon data URL (base64) → temp file → load.
    let id = inner.borrow().preview_id.clone();
    let r#gen = inner.borrow().preview_gen;
    let weak = Rc::downgrade(inner);
    crate::shell::backend::async_call(
        "clipboard.dataUrl",
        serde_json::json!({ "id": id }),
        move |res| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if inner.borrow().preview_gen != r#gen {
                return;
            }
            let data_url = res
                .ok()
                .and_then(|v| {
                    v.get("data_url")
                        .and_then(|d| d.as_str())
                        .map(|s| s.to_string())
                })
                .unwrap_or_default();
            let Some(b64) = data_url.split_once(",base64,") else {
                return;
            };
            use base64::Engine as _;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64.1)
                .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(b64.1));
            let Ok(bytes) = bytes else {
                return;
            };
            let tmp = format!("/tmp/opencode/wired-clip-preview-{}", id);
            if std::fs::write(&tmp, &bytes).is_ok() {
                spawn_load_image(&inner, tmp, r#gen);
            }
        },
    );
}

pub(super) fn spawn_load_image(inner: &Rc<RefCell<Inner>>, path: String, r#gen: u64) {
    let item_id = inner.borrow().preview_id.clone();
    let weak = Rc::downgrade(inner);
    glib::MainContext::default().spawn_local(async move {
        let file = gtk4::gio::File::for_path(&path);
        let pb = async {
            let stream = file.read_future(glib::Priority::DEFAULT).await.ok()?;
            // Decode directly at preview scale (max 960x560) to cut RAM by ~10x
            // and avoid slow full-resolution 4K/1440p texture uploads.
            gtk4::gdk_pixbuf::Pixbuf::from_stream_at_scale_future(&stream, 960, 560, true)
                .await
                .ok()
        }
        .await;
        let Some(pb) = pb else {
            return;
        };
        let Some(inner) = weak.upgrade() else {
            return;
        };
        let tex: gdk::Texture = gdk::MemoryTexture::new(
            pb.width(),
            pb.height(),
            if pb.has_alpha() {
                gdk::MemoryFormat::R8g8b8a8
            } else {
                gdk::MemoryFormat::R8g8b8
            },
            &pb.read_pixel_bytes(),
            pb.rowstride() as usize,
        )
        .upcast();
        let mut st = inner.borrow_mut();
        cache_put_texture(&mut st, item_id, tex.clone());
        if st.preview_gen != r#gen {
            return;
        }
        st.preview_image.set_paintable(Some(&tex));
        st.preview_image.set_visible(true);
        st.preview_image_wrap.set_visible(true);
        st.preview_img_placeholder.set_visible(false);
    });
}

pub(super) fn scroll_row_into_view(inner: &Rc<RefCell<Inner>>, idx: usize) {
    let st = inner.borrow();
    let adj = st.list_scrolled.vadjustment();
    let mut y = 0.0f64;
    for i in 0..idx.min(st.items.len()) {
        y += row_height(st.expanded == i as i32) as f64;
    }
    let h = row_height(st.expanded == idx as i32) as f64;
    let v = adj.value();
    let page = adj.page_size();
    if y < v {
        adj.set_value(y);
    } else if y + h > v + page {
        let nv = (y + h - page).max(0.0).min((adj.upper() - page).max(0.0));
        adj.set_value(nv);
    }
}
