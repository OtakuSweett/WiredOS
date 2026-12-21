use super::*;

impl NotificationsSurface {
    pub fn new(app: &gtk4::Application) -> Rc<Self> {
        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("wiredos-notifications"));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(0);
        window.add_css_class("notif-popup-surface");

        // Kept hidden on push because active popups render in `NotchNotificationView`.
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_margin(Edge::Top, NOTIFICATION_POPUP_MARGIN_TOP);
        window.set_margin(Edge::Right, NOTIFICATION_POPUP_MARGIN_RIGHT);
        window.set_default_size(NOTIFICATION_POPUP_IMPLICIT_WIDTH, -1);

        let container = GtkBox::new(Orientation::Vertical, NOTIFICATION_LIST_VIEW_SPACING);
        container.set_size_request(NOTIFICATION_POPUP_CONTENT_WIDTH, -1);
        container.set_valign(Align::Start);

        window.set_child(Some(&container));
        window.set_visible(false);

        Rc::new(Self {
            window,
            container,
            cards: Rc::new(RefCell::new(HashMap::new())),
            order: Rc::new(RefCell::new(Vec::new())),
            popups: Rc::new(RefCell::new(Vec::new())),
            history: Rc::new(RefCell::new(load_notification_history())),
            popup_observers: Rc::new(RefCell::new(Vec::new())),
            timeout_observers: Rc::new(RefCell::new(Vec::new())),
            timers_paused: Rc::new(Cell::new(false)),
            history_dirty: Rc::new(Cell::new(false)),
            history_flush_source: Rc::new(RefCell::new(None)),
            observer_coalesce_source: Rc::new(RefCell::new(None)),
        })
    }

    /// Marks notification history dirty and schedules a single debounced disk
    /// flush (`4 s`) so notification bursts never serialize/write JSON per message.
    pub(super) fn schedule_history_flush(&self) {
        self.history_dirty.set(true);
        if self.history_flush_source.borrow().is_some() {
            return;
        }
        let dirty = Rc::clone(&self.history_dirty);
        let history = Rc::clone(&self.history);
        let slot = Rc::clone(&self.history_flush_source);
        let id = glib::timeout_add_local_once(
            Duration::from_millis(NOTIFICATION_HISTORY_FLUSH_DEBOUNCE_MS),
            move || {
                *slot.borrow_mut() = None;
                if dirty.replace(false) {
                    save_notification_history(&history.borrow());
                }
            },
        );
        *self.history_flush_source.borrow_mut() = Some(id);
    }

    fn flush_history_now(&self) {
        if let Some(id) = self.history_flush_source.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
        if self.history_dirty.replace(false) {
            save_notification_history(&self.history.borrow());
        }
    }

    pub fn popup_list(&self) -> Vec<NotificationPopupItem> {
        self.popups.borrow().clone()
    }

    pub fn history_list(&self) -> Vec<NotificationPopupItem> {
        self.history.borrow().clone()
    }

    pub fn subscribe_popup_list(&self, cb: &Rc<dyn Fn()>) {
        self.popup_observers.borrow_mut().push(Rc::downgrade(cb));
    }

    fn notify_popup_observers_now(observers: &Rc<RefCell<Vec<PopupObserver>>>) {
        let mut live = Vec::new();
        let mut expired = false;
        for w in observers.borrow().iter() {
            if let Some(cb) = w.upgrade() {
                live.push(cb);
            } else {
                expired = true;
            }
        }
        if expired {
            observers.borrow_mut().retain(|w| w.strong_count() > 0);
        }
        for cb in live {
            cb();
        }
    }

    /// Coalesces rapid bursts (`< 100 ms`) into a single observer relayout pass.
    fn notify_popup_observers(&self) {
        if self.observer_coalesce_source.borrow().is_some() {
            return;
        }
        let observers = Rc::clone(&self.popup_observers);
        let slot = Rc::clone(&self.observer_coalesce_source);
        let id = glib::timeout_add_local_once(
            Duration::from_millis(NOTIFICATION_OBSERVER_COALESCE_MS),
            move || {
                *slot.borrow_mut() = None;
                Self::notify_popup_observers_now(&observers);
            },
        );
        *self.observer_coalesce_source.borrow_mut() = Some(id);
    }

    pub fn subscribe_timeout_with_animation(&self, cb: &Rc<dyn Fn(u32)>) {
        self.timeout_observers.borrow_mut().push(Rc::downgrade(cb));
    }

    fn notify_timeout_observers(&self, id: u32) {
        let mut live = Vec::new();
        let mut expired = false;
        for w in self.timeout_observers.borrow().iter() {
            if let Some(cb) = w.upgrade() {
                live.push(cb);
            } else {
                expired = true;
            }
        }
        if expired {
            self.timeout_observers
                .borrow_mut()
                .retain(|w| w.strong_count() > 0);
        }
        for cb in live {
            cb(id);
        }
    }

    pub fn pause_all_timers(&self) {
        self.timers_paused.set(true);
        for card in self.cards.borrow().values() {
            card.dismiss_ticket
                .set(card.dismiss_ticket.get().wrapping_add(1));
        }
    }

    pub fn resume_all_timers(self: &Rc<Self>) {
        self.timers_paused.set(false);
        let schedule: Vec<(u32, u64, u64)> = self
            .cards
            .borrow()
            .iter()
            .map(|(&id, card)| {
                let ms = timeout_ms_for(card.expire_timeout);
                let next = card.dismiss_ticket.get().wrapping_add(1);
                card.dismiss_ticket.set(next);
                (id, next, ms)
            })
            .collect();
        for (id, ticket_val, ms) in schedule {
            self.arm_expiration_timer(id, ticket_val, ms);
        }
    }

    pub fn pause_group_timers(&self, app_name: &str) {
        if app_name.is_empty() {
            return;
        }
        for card in self.cards.borrow().values() {
            if card.app_name == app_name {
                card.dismiss_ticket
                    .set(card.dismiss_ticket.get().wrapping_add(1));
            }
        }
    }

    pub fn resume_group_timers(self: &Rc<Self>, app_name: &str) {
        if app_name.is_empty() || self.timers_paused.get() {
            return;
        }
        let schedule: Vec<(u32, u64, u64)> = self
            .cards
            .borrow()
            .iter()
            .filter_map(|(&id, card)| {
                if card.app_name != app_name {
                    return None;
                }
                let ms = timeout_ms_for(card.expire_timeout);
                let next = card.dismiss_ticket.get().wrapping_add(1);
                card.dismiss_ticket.set(next);
                Some((id, next, ms))
            })
            .collect();
        for (id, ticket_val, ms) in schedule {
            self.arm_expiration_timer(id, ticket_val, ms);
        }
    }

    pub fn discard_notifications(self: &Rc<Self>, ids: &[u32]) {
        for &id in ids {
            self.dismiss_with_reason(id, 2);
        }
    }

    pub fn attempt_invoke_action(self: &Rc<Self>, id: u32, key: &str) {
        emit_action_invoked(id, key);
        self.dismiss_with_reason(id, 2);
    }

    fn arm_expiration_timer(self: &Rc<Self>, target_id: u32, my_ticket: u64, ms: u64) {
        let self_w = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(ms), move || {
            let Some(s) = self_w.upgrade() else {
                return;
            };
            if s.timers_paused.get() {
                return;
            }
            let still_valid = s
                .cards
                .borrow()
                .get(&target_id)
                .map(|c| c.dismiss_ticket.get() == my_ticket)
                .unwrap_or(false);
            if still_valid {
                s.dismiss_with_reason(target_id, 1);
            }
        });
    }

    /// Attaches an `mpsc::Receiver<NotificationEvent>` to the GLib main loop
    /// using the shared kernel self-pipe (`EventPipe`, 0 Hz when idle).
    pub fn attach_receiver(self: &Rc<Self>, rx: Receiver<NotificationEvent>) {
        let surface_w = Rc::downgrade(self);
        let (event_tx, event_rx) = std::sync::mpsc::channel::<NotificationEvent>();
        let rx_rc = Rc::new(RefCell::new(event_rx));
        let wake_pipe = std::sync::Arc::new(crate::shell::event_pipe::EventPipe::new(move || {
            let Some(surface) = surface_w.upgrade() else {
                return;
            };
            let rx = rx_rc.borrow();
            while let Ok(event) = rx.try_recv() {
                match event {
                    NotificationEvent::Notify(payload) => surface.push(payload),
                    NotificationEvent::Close(id, reason) => surface.dismiss_with_reason(id, reason),
                }
            }
        }));
        let _ = std::thread::Builder::new()
            .name("wiredos-notif-wake".to_string())
            .spawn(move || {
                while let Ok(ev) = rx.recv() {
                    if event_tx.send(ev).is_err() {
                        break;
                    }
                    wake_pipe.notify();
                }
            });
    }

    pub fn push(self: &Rc<Self>, payload: NotificationPayload) {
        if payload.summary.is_empty() && payload.body.is_empty() {
            return;
        }
        let target_id =
            if payload.replaces_id != 0 && self.cards.borrow().contains_key(&payload.replaces_id) {
                payload.replaces_id
            } else {
                payload.id
            };

        // Capture the existing card's root at check time so the replacement
        // branch below never re-looks-up the map (no expect() needed). Nothing
        // between here and the use site removes cards (single-threaded GTK,
        // no event processing in between).
        let replacement_root = self
            .cards
            .borrow()
            .get(&target_id)
            .map(|card| card.root.clone());
        let is_replacement = replacement_root.is_some();
        let action_pairs = parse_action_pairs(&payload.actions);
        let ts_ms = now_epoch_ms();
        // service keeps an empty app name verbatim (the delegate then renders
        // the bare "• " bullet per its `text !== ""` visibility rule).
        let app_name = payload.app_name.clone();
        let popup_item = NotificationPopupItem {
            id: target_id,
            app_name,
            app_icon: payload.app_icon.clone(),
            image: payload.image.clone(),
            summary: payload.summary.clone(),
            body: payload.body.clone(),
            actions: action_pairs.clone(),
            urgency: payload.urgency,
            history_priority: payload.history_priority,
            timestamp_ms: ts_ms,
            expire_timeout: payload.expire_timeout,
            is_cached: false,
        };
        {
            let mut hist = self.history.borrow_mut();
            if let Some(slot) = hist.iter_mut().find(|h| h.id == target_id) {
                *slot = popup_item.clone();
            } else {
                hist.insert(0, popup_item.clone());
            }
            let limited = limit_notifications_per_summary(&hist);
            *hist = limited;
        }
        self.schedule_history_flush();
        if is_silent() {
            self.notify_popup_observers();
            return;
        }
        let in_place_updated = if is_replacement
            && let Some(root) = replacement_root.as_ref()
            && self
                .popups
                .borrow()
                .iter()
                .find(|p| p.id == target_id)
                .is_some_and(|prev| {
                    prev.urgency == popup_item.urgency
                        && prev.image == popup_item.image
                        && prev.app_icon == popup_item.app_icon
                        && prev.actions == popup_item.actions
                }) {
            let prev_summary = self
                .popups
                .borrow()
                .iter()
                .find(|p| p.id == target_id)
                .map(|p| p.summary.clone())
                .unwrap_or_default();
            let prev_body = self
                .popups
                .borrow()
                .iter()
                .find(|p| p.id == target_id)
                .map(|p| p.body.clone())
                .unwrap_or_default();
            update_card_labels_in_place(
                root.upcast_ref::<gtk4::Widget>(),
                &prev_summary,
                &popup_item.summary,
                &prev_body,
                &popup_item.body,
            )
        } else {
            false
        };
        let card_box = if let Some(root) = replacement_root {
            root
        } else {
            // Enforce max visible notifications by evicting the oldest
            loop {
                let oldest_id = {
                    let order = self.order.borrow();
                    if order.len() >= MAX_VISIBLE_NOTIFICATIONS {
                        order.first().copied()
                    } else {
                        None
                    }
                };
                match oldest_id {
                    Some(id) => self.dismiss_with_reason(id, 4),
                    None => break,
                }
            }
            let b = GtkBox::new(Orientation::Vertical, 0);
            b.add_css_class("popup-card");
            b.set_size_request(NOTIFICATION_POPUP_CONTENT_WIDTH, -1);
            b
        };

        if !in_place_updated {
            if payload.urgency >= 2 {
                card_box.add_css_class("critical-notification");
            } else {
                card_box.remove_css_class("critical-notification");
            }
            while let Some(child) = card_box.first_child() {
                card_box.remove(&child);
            }

            let single_items = [popup_item.clone()];
            let delegate_w = build_notification_delegate(
                &NotificationDelegateSpec {
                    notification_object: Some(&single_items[0]),
                    notifications: &[],
                    summary_override: "",
                    expanded: false,
                    only_notification: true,
                    app_name_already_shown: false,
                },
                self,
                {
                    let surface_d = Rc::downgrade(self);
                    move || {
                        if let Some(s) = surface_d.upgrade() {
                            s.dismiss_with_reason(target_id, 2);
                        }
                    }
                },
            );
            card_box.append(&delegate_w);
        }

        let dismiss_ticket = if is_replacement {
            let mut cards = self.cards.borrow_mut();
            // Unreachable on this single-threaded path (`is_replacement` was
            // derived from this card's presence); documented fallback keeps
            // the lookup infallible instead of panicking.
            if let Some(card) = cards.get_mut(&target_id) {
                card.app_name = payload.app_name.clone();
                card.expire_timeout = payload.expire_timeout;

                let next = card.dismiss_ticket.get().wrapping_add(1);
                card.dismiss_ticket.set(next);
                let mut pops = self.popups.borrow_mut();
                if let Some(slot) = pops.iter_mut().find(|p| p.id == target_id) {
                    *slot = popup_item;
                }
                Rc::clone(&card.dismiss_ticket)
            } else {
                Rc::new(Cell::new(1))
            }
        } else {
            let ticket = Rc::new(Cell::new(1));
            let hover = gtk4::EventControllerMotion::new();
            let ticket_in = Rc::downgrade(&ticket);
            hover.connect_enter(move |_, _, _| {
                if let Some(t) = ticket_in.upgrade() {
                    t.set(t.get() + 1);
                }
            });
            let surface_out_w = Rc::downgrade(self);
            let ticket_out_w = Rc::downgrade(&ticket);
            hover.connect_leave(move |_| {
                let Some(t_rc) = ticket_out_w.upgrade() else {
                    return;
                };
                let my_t = t_rc.get();
                let s_w = surface_out_w.clone();
                let t_w = ticket_out_w.clone();
                glib::timeout_add_local_once(
                    Duration::from_millis(DEFAULT_TIMEOUT_MS),
                    move || {
                        if let (Some(s), Some(t)) = (s_w.upgrade(), t_w.upgrade())
                            && t.get() == my_t
                            && !s.timers_paused.get()
                        {
                            s.dismiss_with_reason(target_id, 1);
                        }
                    },
                );
            });
            card_box.add_controller(hover);

            self.container.prepend(&card_box);
            self.cards.borrow_mut().insert(
                target_id,
                NotificationCard {
                    root: card_box,
                    app_name: payload.app_name.clone(),
                    dismiss_ticket: Rc::clone(&ticket),
                    expire_timeout: payload.expire_timeout,
                },
            );
            self.order.borrow_mut().push(target_id);
            self.popups.borrow_mut().push(popup_item);
            ticket
        };

        self.notify_popup_observers();
        if !self.timers_paused.get() {
            self.arm_expiration_timer(
                target_id,
                dismiss_ticket.get(),
                timeout_ms_for(payload.expire_timeout),
            );
        }
    }

    pub(super) fn dismiss_with_reason(self: &Rc<Self>, id: u32, reason: u32) {
        if reason == 1 {
            self.notify_timeout_observers(id);
        }
        let removed_card = self.cards.borrow_mut().remove(&id);
        if let Some(map) = INTERNAL_ACTION_HANDLERS.get()
            && let Ok(mut m) = map.lock()
        {
            m.remove(&id);
        }
        if id < 1_000_000 {
            send_notification_command(NotificationCommand::Closed(id, reason));
        }
        self.order.borrow_mut().retain(|&x| x != id);
        let prev_len = self.popups.borrow().len();
        self.popups.borrow_mut().retain(|p| p.id != id);
        // Release raw avatar bytes for evicted (4), timed-out (1), and dismissed (2) notifications.
        release_mem_avatar(id);
        let mut hist_changed = false;
        let mut hist_removed = false;
        {
            let mut hist = self.history.borrow_mut();
            if reason == 2 {
                let before = hist.len();
                hist.retain(|h| h.id != id);
                hist_changed = hist.len() != before;
                hist_removed = hist_changed;
            } else if let Some(item) = hist.iter_mut().find(|h| h.id == id)
                && !item.is_cached
            {
                item.is_cached = true;
                hist_changed = true;
            }
        }
        if hist_removed {
            self.schedule_history_flush();
        }
        if self.popups.borrow().len() != prev_len || hist_changed {
            self.notify_popup_observers();
        }

        if let Some(card) = removed_card {
            let duration_ms = crate::shell::animation::Motion::load().duration(1.0);
            if card.root.is_mapped() && duration_ms > 0 {
                card.root.set_sensitive(false);
                let parent_w =
                    f64::from(self.container.width().max(NOTIFICATION_POPUP_CONTENT_WIDTH));
                let anim = NotificationAnimation::new(
                    card.root.upcast_ref::<gtk4::Widget>(),
                    NotificationAnimationConfig {
                        parent_width: parent_w,
                        initial_left_margin: f64::from(card.root.margin_start()),
                        ..NotificationAnimationConfig::default()
                    },
                );
                let self_w = Rc::downgrade(self);
                let root_w = card.root.downgrade();
                anim.start_destroy(move || {
                    let Some(s) = self_w.upgrade() else {
                        return;
                    };
                    if let Some(root) = root_w.upgrade()
                        && root.parent().is_some()
                    {
                        s.container.remove(&root);
                    }
                    if s.container.first_child().is_none() && s.cards.borrow().is_empty() {
                        s.window.set_visible(false);
                        crate::shell::memory::trim_heap_soon(Duration::from_millis(500));
                    }
                });
            } else {
                if card.root.parent().is_some() {
                    self.container.remove(&card.root);
                }
                if self.container.first_child().is_none() && self.cards.borrow().is_empty() {
                    self.window.set_visible(false);
                    crate::shell::memory::trim_heap_soon(Duration::from_millis(500));
                }
            }
        } else if self.cards.borrow().is_empty() && self.container.first_child().is_none() {
            self.window.set_visible(false);
            crate::shell::memory::trim_heap_soon(Duration::from_millis(500));
        }
    }

    pub fn dismiss(self: &Rc<Self>, id: u32) {
        release_mem_avatar(id);
        self.dismiss_with_reason(id, 2);
    }

    pub fn clear_all(self: &Rc<Self>) {
        let ids = self.order.borrow().clone();
        for id in ids {
            self.dismiss(id);
        }
        if let Ok(mut map) = mem_avatars().lock() {
            map.clear();
        }
        let had_history = {
            let mut hist = self.history.borrow_mut();
            let non_empty = !hist.is_empty();
            hist.clear();
            non_empty
        };
        self.history_dirty.set(false);
        if let Some(id) = self.history_flush_source.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
        save_notification_history(&[]);
        if had_history {
            self.notify_popup_observers();
        }
        crate::shell::memory::trim_heap_soon(Duration::from_millis(500));
    }

    pub fn toggle(&self) {
        self.window.set_visible(!self.window.is_visible());
    }
}

impl Drop for NotificationsSurface {
    fn drop(&mut self) {
        if let Some(id) = self.observer_coalesce_source.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
        self.flush_history_now();
    }
}

fn update_card_labels_in_place(
    widget: &gtk4::Widget,
    old_summary: &str,
    new_summary: &str,
    old_body: &str,
    new_body: &str,
) -> bool {
    let mut updated_any = false;
    let mut stack = vec![widget.clone()];
    while let Some(w) = stack.pop() {
        if let Ok(lbl) = w.clone().downcast::<Label>() {
            let txt = lbl.text();
            if !old_summary.is_empty() && txt.as_str() == old_summary {
                if old_summary != new_summary {
                    lbl.set_text(new_summary);
                }
                updated_any = true;
            } else if !old_body.is_empty() && txt.as_str() == old_body {
                if old_body != new_body {
                    lbl.set_text(new_body);
                }
                updated_any = true;
            }
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            stack.push(c);
        }
    }
    updated_any
}
