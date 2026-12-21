//! Columna de notificaciones (NotificationHistory) con rebuild,
//! 1:1 de `new()` en `dashboard/mod.rs`.
use super::*;

// Tuple de retorno 4: el wiring de `new()` y `DashboardSurface` consumen
// cada parte por separado (scroll, rebuild, clear-all, destructores).
#[allow(clippy::type_complexity)]
pub(super) fn build_notif_column(
    root: &Box,
    stack: &Stack,
    widgets_tab: &Box,
    notifications: &Rc<crate::surfaces::notifications::NotificationsSurface>,
) -> (ScrolledWindow, Rc<dyn Fn()>, Rc<dyn Fn()>, GroupDestroyBag) {
    let notif_overlay = gtk4::Overlay::new();
    notif_overlay.set_hexpand(false);
    notif_overlay.set_vexpand(true);
    notif_overlay.set_size_request(NOTIF_PANEL_WIDTH, -1);

    let notif_pane = Box::new(Orientation::Vertical, 4);
    notif_pane.add_css_class("notif-history-pane");
    notif_pane.set_hexpand(false);
    notif_pane.set_vexpand(true);
    notif_pane.set_size_request(NOTIF_PANEL_WIDTH, -1);
    notif_pane.set_overflow(gtk4::Overflow::Hidden);

    let nhdr = Box::new(Orientation::Horizontal, 4);
    let ntitle_wrap = Box::new(Orientation::Horizontal, 0);
    ntitle_wrap.add_css_class("notif-history-title");
    ntitle_wrap.set_hexpand(true);
    let ntitle = Label::new(Some(&crate::shell::i18n::t("notifications.panel_title")));
    ntitle.add_css_class("notif-history-title-label");
    ntitle.set_halign(gtk4::Align::Center);
    ntitle.set_valign(gtk4::Align::Center);
    ntitle.set_hexpand(true);
    ntitle_wrap.append(&ntitle);

    let nbell = Button::with_label(if crate::surfaces::notifications::is_silent() {
        icons::BELL_Z
    } else {
        icons::BELL
    });
    nbell.add_css_class("notif-history-dnd");
    nbell.set_cursor_from_name(Some("pointer"));
    if crate::surfaces::notifications::is_silent() {
        nbell.add_css_class("silent");
    }
    nbell.connect_clicked(|button| {
        let silent = !crate::surfaces::notifications::is_silent();
        crate::surfaces::notifications::set_silent(silent);
        button.set_label(if silent { icons::BELL_Z } else { icons::BELL });
        if silent {
            button.add_css_class("silent");
        } else {
            button.remove_css_class("silent");
        }
    });

    let nclear = Button::with_label(icons::BROOM);
    nclear.add_css_class("notif-history-clear");
    nclear.set_cursor_from_name(Some("pointer"));

    nhdr.append(&ntitle_wrap);
    nhdr.append(&nbell);
    nhdr.append(&nclear);
    notif_pane.append(&nhdr);

    let n_scroll = ScrolledWindow::new();
    n_scroll.add_css_class("notif-history-clip");
    n_scroll.set_hexpand(false);
    n_scroll.set_vexpand(true);
    n_scroll.set_overflow(gtk4::Overflow::Hidden);
    n_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
    n_scroll.set_propagate_natural_width(false);
    n_scroll.set_min_content_width(NOTIF_PANEL_WIDTH - 8);
    n_scroll.set_max_content_width(NOTIF_PANEL_WIDTH - 8);
    let n_list = Box::new(Orientation::Vertical, 4);
    n_list.set_hexpand(false);
    n_scroll.set_child(Some(&n_list));
    notif_pane.append(&n_scroll);
    notif_overlay.set_child(Some(&notif_pane));

    let empty_logo_img = gtk4::Image::new();
    empty_logo_img.set_pixel_size(NOTIF_EMPTY_LOGO_W);
    empty_logo_img.set_size_request(NOTIF_EMPTY_LOGO_W, NOTIF_EMPTY_LOGO_H);
    empty_logo_img.set_opacity(0.25);
    empty_logo_img.set_halign(gtk4::Align::Center);
    empty_logo_img.set_valign(gtk4::Align::Center);
    empty_logo_img.set_can_target(false);
    notif_overlay.add_overlay(&empty_logo_img);

    type GroupDestroyFn = Rc<dyn Fn(bool)>;
    let active_group_destroys: Rc<RefCell<Vec<GroupDestroyFn>>> = Rc::new(RefCell::new(Vec::new()));
    let cascading = Rc::new(Cell::new(false));
    let rebuild_history: Rc<dyn Fn()> = {
        let n_list_w = n_list.downgrade();
        let empty_w = empty_logo_img.downgrade();
        let nbell_w = nbell.downgrade();
        let notif_w = Rc::downgrade(notifications);
        let destroys_w = Rc::downgrade(&active_group_destroys);
        let casc_w = Rc::downgrade(&cascading);
        Rc::new(move || {
            if let Some(btn) = nbell_w.upgrade() {
                let silent = crate::surfaces::notifications::is_silent();
                btn.set_label(if silent { icons::BELL_Z } else { icons::BELL });
                if silent {
                    btn.add_css_class("silent");
                } else {
                    btn.remove_css_class("silent");
                }
            }
            if casc_w.upgrade().is_some_and(|c| c.get()) {
                return;
            }
            let (Some(list), Some(surface), Some(destroys)) =
                (n_list_w.upgrade(), notif_w.upgrade(), destroys_w.upgrade())
            else {
                return;
            };
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            destroys.borrow_mut().clear();

            let groups = crate::surfaces::notifications::notification_history_groups(
                &surface.history_list(),
            );
            let is_empty = groups.is_empty();
            if let Some(logo) = empty_w.upgrade() {
                logo.set_visible(is_empty);
                if is_empty {
                    let custom =
                        crate::shell::config::WiredConfig::qml_theme_string("wiredosLogo", "");
                    let path = if custom.trim().is_empty() {
                        crate::theme::resolve_ui_asset("assets/wiredos/wiredos-logo.svg")
                    } else {
                        PathBuf::from(custom.trim())
                    };
                    if let Ok(pb) = Pixbuf::from_file_at_scale(
                        &path,
                        NOTIF_EMPTY_LOGO_W,
                        NOTIF_EMPTY_LOGO_H,
                        true,
                    ) {
                        let pane_tint = ThemePalette::load().sr_item("pane");
                        let tinted = crate::components::tint_pixbuf_with_color(&pb, &pane_tint);
                        let tex = gdk::MemoryTexture::new(
                            tinted.width(),
                            tinted.height(),
                            if tinted.has_alpha() {
                                gdk::MemoryFormat::R8g8b8a8
                            } else {
                                gdk::MemoryFormat::R8g8b8
                            },
                            &tinted.read_pixel_bytes(),
                            tinted.rowstride() as usize,
                        );
                        logo.set_paintable(Some(&tex));
                    }
                }
            }
            if !is_empty {
                let drag_ctx = crate::surfaces::notifications::NotificationGroupDragContext::new();
                for (idx, grp) in groups.iter().enumerate() {
                    let gw = crate::surfaces::notifications::build_notification_group_widget(
                        grp,
                        &surface,
                        None,
                        false,
                        Some((&drag_ctx, idx as i32)),
                        idx as i32,
                    );
                    destroys.borrow_mut().push(gw.destroy_fn);
                    list.append(&gw.root);
                }
            }
        })
    };

    let discard_all_with_animation: Rc<dyn Fn()> = {
        let notif_w = Rc::downgrade(notifications);
        let destroys_w = Rc::downgrade(&active_group_destroys);
        let casc_strong = Rc::clone(&cascading);
        let rebuild_w = Rc::downgrade(&rebuild_history);
        let list_w = n_list.downgrade();
        Rc::new(move || {
            let Some(surface) = notif_w.upgrade() else {
                return;
            };
            let items: Vec<Rc<dyn Fn(bool)>> = destroys_w
                .upgrade()
                .map(|d| d.borrow().clone())
                .unwrap_or_default();
            let duration_ms = crate::shell::animation::Motion::load().duration(1.0);
            if items.is_empty()
                || duration_ms == 0
                || list_w.upgrade().is_none_or(|l| !l.is_mapped())
            {
                surface.clear_all();
                casc_strong.set(false);
                if let Some(rb) = rebuild_w.upgrade() {
                    rb();
                }
                return;
            }
            casc_strong.set(true);
            surface.clear_all();
            let Some(list) = list_w.upgrade() else {
                casc_strong.set(false);
                return;
            };
            let queue = RefCell::new(items);
            let stagger_us: i64 = 70_000;
            let settle_us: i64 = i64::from(duration_ms) * 1000;
            let start_us = glib::monotonic_time();
            let next_idx = Cell::new(0usize);
            let drained_at_us = Cell::new(None::<i64>);
            let casc_t = Rc::downgrade(&casc_strong);
            let reb_t = rebuild_w.clone();
            list.add_tick_callback(move |_, _| {
                let now_us = glib::monotonic_time();
                let elapsed = now_us - start_us;
                loop {
                    let idx = next_idx.get();
                    if elapsed < (idx as i64) * stagger_us {
                        break;
                    }
                    let next_item = queue.borrow_mut().pop();
                    let Some(destroy_fn) = next_item else {
                        break;
                    };
                    destroy_fn(true);
                    next_idx.set(idx + 1);
                }
                if queue.borrow().is_empty() {
                    let done_at = match drained_at_us.get() {
                        Some(t) => t,
                        None => {
                            drained_at_us.set(Some(now_us));
                            now_us
                        }
                    };
                    if now_us - done_at >= settle_us {
                        if let Some(c) = casc_t.upgrade() {
                            c.set(false);
                        }
                        if let Some(rb) = reb_t.upgrade() {
                            rb();
                        }
                        return glib::ControlFlow::Break;
                    }
                }
                glib::ControlFlow::Continue
            });
        })
    };

    {
        let disc_w = Rc::downgrade(&discard_all_with_animation);
        nclear.connect_clicked(move |_| {
            if let Some(cb) = disc_w.upgrade() {
                cb();
            }
        });
    }
    {
        let key_ctrl = gtk4::EventControllerKey::new();
        let disc_k = Rc::downgrade(&discard_all_with_animation);
        let stack_k = stack.downgrade();
        key_ctrl.connect_key_pressed(move |_, keyval, _, mods| {
            if mods.contains(gdk::ModifierType::CONTROL_MASK)
                && keyval.to_lower() == gdk::Key::l
                && stack_k
                    .upgrade()
                    .and_then(|s| s.visible_child_name())
                    .as_deref()
                    == Some("widgets")
            {
                if let Some(cb) = disc_k.upgrade() {
                    cb();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        root.add_controller(key_ctrl);
    }
    widgets_tab.append(&notif_overlay);
    (
        n_scroll,
        rebuild_history,
        discard_all_with_animation,
        active_group_destroys,
    )
}
