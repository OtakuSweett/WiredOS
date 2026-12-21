//! Hardening de ciclo de vida hover:
//! - Cero reentrancia `RefCell` (`try_borrow` / `try_borrow_mut` en callbacks y timers).
//! - Cero mutación/destrucción síncrona de hijos de `Stack` dentro de `EventControllerMotion`.
//! - Histéresis de salida cancelable (`NOTIF_LEAVE_HYSTERESIS_MS`) para evitar bucles `enter <-> leave`.
//! - Dimensionado dinámico inteligente en ancho y alto según el contenido real.

use super::*;

// Constantes y máquina de estados hover (testeables sin GTK)

pub const NOTIF_COMPACT_W: i32 = 320;
pub const NOTIF_COMPACT_H: i32 = 44;
pub const NOTIF_MAX_HOVER_W: i32 = 480;
pub const NOTIF_MAX_HOVER_H: i32 = 220;
pub const NOTIF_LEAVE_HYSTERESIS_MS: u64 = 130;
pub const NOTIF_EXPAND_OPEN_MS: u32 = 210;
pub const NOTIF_EXPAND_CLOSE_MS: u32 = 175;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotchNotifTransitionDir {
    Push,
    Pop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotchNotifHoverPhase {
    Idle,
    Hovered,
    LeavePending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotchNotifHoverOutcome {
    pub phase: NotchNotifHoverPhase,
    pub expanded_changed: bool,
    pub start_leave_timer: bool,
    pub cancel_leave_timer: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotchNotifHoverMachine {
    phase: NotchNotifHoverPhase,
}

impl Default for NotchNotifHoverMachine {
    fn default() -> Self {
        Self {
            phase: NotchNotifHoverPhase::Idle,
        }
    }
}

impl NotchNotifHoverMachine {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub fn phase(&self) -> NotchNotifHoverPhase {
        self.phase
    }

    pub fn is_expanded(&self) -> bool {
        matches!(
            self.phase,
            NotchNotifHoverPhase::Hovered | NotchNotifHoverPhase::LeavePending
        )
    }

    pub fn on_enter(&mut self) -> NotchNotifHoverOutcome {
        let was_expanded = self.is_expanded();
        let cancel_leave = self.phase == NotchNotifHoverPhase::LeavePending;
        self.phase = NotchNotifHoverPhase::Hovered;
        NotchNotifHoverOutcome {
            phase: self.phase,
            expanded_changed: !was_expanded,
            start_leave_timer: false,
            cancel_leave_timer: cancel_leave,
        }
    }

    pub fn on_leave(&mut self) -> NotchNotifHoverOutcome {
        match self.phase {
            NotchNotifHoverPhase::Hovered => {
                self.phase = NotchNotifHoverPhase::LeavePending;
                NotchNotifHoverOutcome {
                    phase: self.phase,
                    expanded_changed: false,
                    start_leave_timer: true,
                    cancel_leave_timer: false,
                }
            }
            NotchNotifHoverPhase::LeavePending => NotchNotifHoverOutcome {
                phase: self.phase,
                expanded_changed: false,
                start_leave_timer: false,
                cancel_leave_timer: false,
            },
            NotchNotifHoverPhase::Idle => NotchNotifHoverOutcome {
                phase: self.phase,
                expanded_changed: false,
                start_leave_timer: false,
                cancel_leave_timer: false,
            },
        }
    }

    pub fn on_leave_timeout(&mut self) -> NotchNotifHoverOutcome {
        if self.phase == NotchNotifHoverPhase::LeavePending {
            self.phase = NotchNotifHoverPhase::Idle;
            NotchNotifHoverOutcome {
                phase: self.phase,
                expanded_changed: true,
                start_leave_timer: false,
                cancel_leave_timer: false,
            }
        } else {
            NotchNotifHoverOutcome {
                phase: self.phase,
                expanded_changed: false,
                start_leave_timer: false,
                cancel_leave_timer: false,
            }
        }
    }

    /// Resetea limpiamente al cerrar o expirar una notificación.
    pub fn on_reset(&mut self) -> NotchNotifHoverOutcome {
        let was_expanded = self.is_expanded();
        let cancel_leave = self.phase == NotchNotifHoverPhase::LeavePending;
        self.phase = NotchNotifHoverPhase::Idle;
        NotchNotifHoverOutcome {
            phase: self.phase,
            expanded_changed: was_expanded,
            start_leave_timer: false,
            cancel_leave_timer: cancel_leave,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotchNotifHoverDims {
    pub width: i32,
    pub height: i32,
    pub needs_expand: bool,
}

#[allow(clippy::too_many_arguments)]
/// Calcula el rectángulo objetivo `(width, height)` de una notificación en hover.
/// - Si el contenido cabe completo en compacto y no tiene saltos de línea,
///   acciones, imagen ni urgencia crítica: NO se expande innecesariamente.
/// - Si sí necesita expandirse: crece proporcionalmente en ancho hasta `max_w`
///   y mide la altura real envuelta (`measure_wrapped_h`) hasta `max_h`.
pub fn compute_notif_hover_dims(
    compact_w: i32,
    compact_h: i32,
    max_w: i32,
    max_h: i32,
    natural_single_line_w: i32,
    has_newlines: bool,
    action_count: usize,
    has_image: bool,
    urgency: u8,
    measure_wrapped_h: impl FnOnce(i32) -> i32,
) -> NotchNotifHoverDims {
    let base_w = compact_w.max(1);
    let base_h = compact_h.max(1);
    let ceil_w = max_w.max(base_w);
    let ceil_h = max_h.max(base_h);

    let needs_expand = natural_single_line_w > base_w
        || has_newlines
        || action_count > 0
        || has_image
        || urgency >= 2;

    if !needs_expand {
        return NotchNotifHoverDims {
            width: base_w,
            height: base_h,
            needs_expand: false,
        };
    }

    let target_w = natural_single_line_w.clamp(base_w, ceil_w).max(1);
    let wrapped_h = measure_wrapped_h(target_w);
    let target_h = wrapped_h.clamp(base_h, ceil_h).max(1);
    NotchNotifHoverDims {
        width: target_w,
        height: target_h,
        needs_expand: true,
    }
}

pub fn notch_notif_width(hovered: bool) -> i32 {
    if hovered { 420 } else { NOTIF_COMPACT_W }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_notif_icon_size(hovered: bool) -> i32 {
    if hovered { 48 } else { 32 }
}

pub fn notch_notif_dismiss_size(hovered: bool) -> i32 {
    if hovered { 24 } else { 0 }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_notif_actions_height(hovered: bool, action_count: usize, is_cached: bool) -> i32 {
    crate::surfaces::notifications::notification_action_buttons_height(
        hovered && !is_cached,
        action_count,
    )
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_notif_critical_margins(hovered: bool, urgency: u8) -> (i32, i32) {
    if hovered && urgency >= 2 {
        (16, 8)
    } else {
        (0, 0)
    }
}

pub fn notch_notif_navigation_hold_ms(anim_duration_ms: u32) -> u64 {
    u64::from(anim_duration_ms) + 50
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_notif_expanded_opacity_timing(anim_duration_ms: u32) -> (u32, u32) {
    let d = f64::from(anim_duration_ms);
    ((d * 0.55).round() as u32, (d * 0.6).round() as u32)
}

pub fn notch_notif_page_dot_y(total: usize, current_index: usize) -> f64 {
    if total <= 3 {
        return 0.0;
    }
    let dot_h = 12.0_f64; // 8px dot + 4px spacing
    let max_y = -((total - 3) as f64) * dot_h;
    let target_y = if current_index >= 1 && current_index < total - 1 {
        -((current_index - 1) as f64) * dot_h
    } else if current_index >= total - 1 {
        max_y
    } else {
        0.0
    };
    target_y.clamp(max_y, 0.0)
}

pub fn notch_notif_dot_scale(is_current: bool) -> f64 {
    if is_current { 1.0 } else { 0.5 }
}

pub fn notch_notif_next_index(current: usize, len: usize) -> usize {
    if len <= 1 { 0 } else { (current + 1) % len }
}

pub fn notch_notif_prev_index(current: usize, len: usize) -> usize {
    if len <= 1 {
        0
    } else if current > 0 {
        current - 1
    } else {
        len - 1
    }
}

pub fn notch_notif_nav_direction(old_idx: usize, new_idx: usize) -> NotchNotifTransitionDir {
    if new_idx > old_idx {
        NotchNotifTransitionDir::Push
    } else {
        NotchNotifTransitionDir::Pop
    }
}

pub fn notch_notif_list_change_state(
    popups: &[NotificationPopupItem],
    last_count: usize,
    old_index: usize,
    old_current_id: Option<u32>,
    hovered: bool,
) -> (usize, Option<NotchNotifTransitionDir>) {
    if popups.is_empty() {
        return (0, None);
    }
    if popups.len() > last_count && !hovered {
        return (popups.len() - 1, Some(NotchNotifTransitionDir::Push));
    }
    let new_index = if old_index >= popups.len() {
        popups.len() - 1
    } else {
        old_index
    };
    let dir = match (old_current_id, popups.get(new_index)) {
        (Some(old_id), Some(new_item)) if old_id != new_item.id => {
            if old_index > 0 && new_index < old_index {
                Some(NotchNotifTransitionDir::Pop)
            } else if new_index == old_index {
                Some(NotchNotifTransitionDir::Push)
            } else {
                None
            }
        }
        _ => None,
    };
    (new_index, dir)
}

/// Estima la altura adicional de la fila de botones de acción o imagen.
fn estimate_extra_row_height(item: &NotificationPopupItem) -> i32 {
    if !item.actions.is_empty() && !item.is_cached {
        40 // 32px row + 8px spacing
    } else {
        0
    }
}

/// Mide en GTK4/Pango si la notificación necesita expandirse y cuál es su
/// `(width, height)` óptimo cuando está en hover.
fn measure_notif_hover_dims(
    item: &NotificationPopupItem,
    compact_w: i32,
    compact_h: i32,
    max_w: i32,
    max_h: i32,
) -> NotchNotifHoverDims {
    let body_plain = process_notification_body(&item.body, &item.app_name, false);
    let body_single = process_notification_body(&item.body, &item.app_name, true);
    let has_newlines = item.body.contains('\n');
    let has_image = !item.image.is_empty();
    let action_count = if item.is_cached {
        0
    } else {
        item.actions.len()
    };

    // Ancho natural en una sola línea (icono 32 + spacing 8 + summary + dot + body + dismiss 24 + paddings 28)
    let probe_compact = Label::new(None);
    probe_compact.add_css_class("notch-notif-summary");
    let combined_text = if body_single.is_empty() {
        item.summary.clone()
    } else {
        format!("{}  •  {}", item.summary, strip_pango_tags(&body_single))
    };
    probe_compact.set_text(&combined_text);
    probe_compact.set_single_line_mode(true);
    let (_, nat_text_w, _, _) = probe_compact.measure(Orientation::Horizontal, -1);

    // Incluye icono (32), gap (8), padding lateral (20) y hueco para dismiss al hover (28).
    let single_line_total_w = nat_text_w + 32 + 8 + 20 + 28;

    let extra_h = estimate_extra_row_height(item);
    let is_critical = item.urgency >= 2;
    let crit_pad_w = if is_critical { 16 } else { 0 };
    let crit_pad_h = if is_critical { 12 } else { 0 };

    let measure_wrapped_h = |target_w: i32| -> i32 {
        // Icono fijo de 32px en ambos estados (no se agranda al hover).
        let text_w = (target_w - 32 - 8 - 24 - 8 - crit_pad_w).max(120);

        let sum_lbl = Label::new(Some(&item.summary));
        sum_lbl.add_css_class("notch-notif-summary");
        sum_lbl.set_single_line_mode(true);
        let (_, sum_h, _, _) = sum_lbl.measure(Orientation::Vertical, text_w);

        let body_h = if body_plain.is_empty() {
            0
        } else {
            let b_lbl = Label::new(None);
            b_lbl.set_markup(&body_plain);
            b_lbl.add_css_class("notch-notif-body");
            b_lbl.set_wrap(true);
            b_lbl.set_wrap_mode(pango::WrapMode::WordChar);
            b_lbl.set_lines(6);
            b_lbl.set_ellipsize(pango::EllipsizeMode::End);
            let (_, bh, _, _) = b_lbl.measure(Orientation::Vertical, text_w);
            bh + 4 // spacing con header
        };

        let content_h = (sum_h + body_h).max(48);
        content_h + extra_h + crit_pad_h + 12
    };

    compute_notif_hover_dims(
        compact_w,
        compact_h,
        max_w,
        max_h,
        single_line_total_w + crit_pad_w,
        has_newlines,
        action_count,
        has_image,
        item.urgency,
        measure_wrapped_h,
    )
}

/// Elimina etiquetas Pango básicas para medir el texto en una línea sin marcado roto.
fn strip_pango_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

struct NotchNotifViewState {
    root: Box,
    stack: Stack,
    dots_area: DrawingArea,
    notifications: Rc<NotificationsSurface>,
    popups: Vec<NotificationPopupItem>,
    current_index: usize,
    last_count: usize,
    current_id: Option<u32>,
    hover_machine: NotchNotifHoverMachine,
    is_navigating: bool,
    nav_timer: Option<glib::SourceId>,
    leave_timer: Option<glib::SourceId>,
    cleanup_timer: Option<glib::SourceId>,
    deferred_hover: Option<glib::SourceId>,
    hover_dims: Option<NotchNotifHoverDims>,
    time_labels: Vec<Label>,
    page_counter: u64,
    on_state_changed: Option<Rc<dyn Fn()>>,
}

#[derive(Clone)]
pub struct NotchNotificationView {
    pub widget: Box,
    state: Rc<RefCell<NotchNotifViewState>>,
}

impl NotchNotificationView {
    pub fn new(notifications: Rc<NotificationsSurface>) -> Self {
        let root = Box::new(Orientation::Vertical, 0);
        root.set_overflow(gtk4::Overflow::Hidden);

        let content_row = Box::new(Orientation::Horizontal, 8);
        content_row.set_hexpand(true);
        content_row.set_halign(gtk4::Align::Fill);

        let stack = Stack::new();
        stack.set_hexpand(true);
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        stack.set_transition_type(StackTransitionType::SlideUp);
        stack.set_transition_duration(Motion::load().duration(1.0));
        content_row.append(&stack);

        let dots_area = DrawingArea::new();
        dots_area.set_size_request(8, 32);
        dots_area.set_valign(gtk4::Align::Center);
        dots_area.set_visible(false);
        content_row.append(&dots_area);

        root.append(&content_row);

        let state = Rc::new(RefCell::new(NotchNotifViewState {
            root: root.clone(),
            stack,
            dots_area: dots_area.clone(),
            notifications: Rc::clone(&notifications),
            popups: Vec::new(),
            current_index: 0,
            last_count: 0,
            current_id: None,
            hover_machine: NotchNotifHoverMachine::new(),
            is_navigating: false,
            nav_timer: None,
            leave_timer: None,
            cleanup_timer: None,
            deferred_hover: None,
            hover_dims: None,
            time_labels: Vec::new(),
            page_counter: 0,
            on_state_changed: None,
        }));

        let st_dots = Rc::downgrade(&state);
        dots_area.set_draw_func(move |_, cr, w, h| {
            let Some(st_rc) = st_dots.upgrade() else {
                return;
            };
            let Ok(st) = st_rc.try_borrow() else {
                return;
            };
            let total = st.popups.len();
            if total <= 1 {
                return;
            }
            let pal = ThemePalette::load();
            let over_primary = parse_hex_rgb(&pal.sr_item("overprimary"));
            let surface_bright = parse_hex_rgb(&pal.surface_bright);
            let crit_red = parse_hex_rgb("#FF0028");
            let offset_y = notch_notif_page_dot_y(total, st.current_index);

            let _ = cr.save();
            cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
            cr.clip();
            for (idx, item) in st.popups.iter().enumerate() {
                let cy = offset_y + (idx as f64) * 12.0 + 4.0;
                let cx = f64::from(w) * 0.5;
                let scale = notch_notif_dot_scale(idx == st.current_index);
                let r = 4.0 * scale;
                let rgb = if item.urgency >= 2 {
                    crit_red
                } else if idx == st.current_index {
                    over_primary
                } else {
                    surface_bright
                };
                cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
                cr.arc(cx, cy, r, 0.0, TAU);
                let _ = cr.fill();
            }
            let _ = cr.restore();
        });

        let scroll = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
        let st_scroll = Rc::downgrade(&state);
        scroll.connect_scroll(move |_, _dx, dy| {
            let Some(st_rc) = st_scroll.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let target = {
                let Ok(st) = st_rc.try_borrow() else {
                    return glib::Propagation::Proceed;
                };
                let len = st.popups.len();
                if len <= 1 {
                    return glib::Propagation::Proceed;
                }
                if dy < 0.0 {
                    notch_notif_prev_index(st.current_index, len)
                } else {
                    notch_notif_next_index(st.current_index, len)
                }
            };
            Self::navigate_to(&st_rc, target, None, true);
            glib::Propagation::Stop
        });
        root.add_controller(scroll);

        let mid_click = GestureClick::new();
        mid_click.set_button(2);
        let st_mid = Rc::downgrade(&state);
        mid_click.connect_pressed(move |_, _, _, _| {
            let Some(st_rc) = st_mid.upgrade() else {
                return;
            };
            let (id_opt, multi, notif_svc) = {
                let Ok(mut st) = st_rc.try_borrow_mut() else {
                    return;
                };
                let id_opt = st.popups.get(st.current_index).map(|p| p.id);
                let multi = st.popups.len() > 1;
                if multi {
                    st.is_navigating = true;
                }
                (id_opt, multi, Rc::clone(&st.notifications))
            };
            if multi {
                Self::restart_nav_timer(&st_rc);
                Self::schedule_hover_sync(&st_rc);
            }
            if let Some(id) = id_opt {
                notif_svc.dismiss(id);
            }
        });
        root.add_controller(mid_click);

        let st_tick = Rc::downgrade(&state);
        glib::timeout_add_local(Duration::from_secs(60), move || {
            let Some(st_rc) = st_tick.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let Ok(st) = st_rc.try_borrow() else {
                return glib::ControlFlow::Continue;
            };
            if st.root.is_visible() && !st.popups.is_empty() {
                let now_ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                if let Some(cur) = st.popups.get(st.current_index) {
                    let friendly = friendly_notif_time_string(cur.timestamp_ms, now_ms);
                    for lbl in &st.time_labels {
                        lbl.set_text(&friendly);
                        lbl.set_visible(!friendly.is_empty());
                    }
                }
            }
            glib::ControlFlow::Continue
        });

        let view = Self {
            widget: root,
            state,
        };
        let view_sub = view.downgrade();
        let cb: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(v) = view_sub.upgrade() {
                v.sync_popups();
            }
        });
        notifications.subscribe_popup_list(&cb);
        unsafe {
            view.widget.set_data("notch_notif_sub", cb);
        }
        view.sync_popups();
        view
    }

    pub(crate) fn downgrade(&self) -> WeakNotchNotificationView {
        WeakNotchNotificationView {
            widget: self.widget.downgrade(),
            state: Rc::downgrade(&self.state),
        }
    }

    pub fn set_on_state_changed(&self, cb: Rc<dyn Fn()>) {
        if let Ok(mut st) = self.state.try_borrow_mut() {
            st.on_state_changed = Some(cb);
        }
    }

    /// Devuelve el tamaño objetivo `(w, h)` de la notificación actual si está en
    /// hover y realmente necesita expandirse. Nunca entra en pánico.
    pub fn hovered_target_size(&self) -> Option<(i32, i32)> {
        let st = self.state.try_borrow().ok()?;
        let expanded = st.hover_machine.is_expanded() || st.is_navigating;
        if !expanded {
            return None;
        }
        let dims = st.hover_dims?;
        if dims.needs_expand {
            Some((dims.width.max(1), dims.height.max(1)))
        } else {
            None
        }
    }

    /// Entrada de puntero segura: cancela histéresis de salida y difiere la
    /// reconstrucción del widget fuera del dispatch de `EventControllerMotion`.
    pub fn on_hover_enter(&self) {
        let (should_sync, cancel_id) = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return;
            };
            let prev = st.hover_machine.is_expanded() || st.is_navigating;
            let outcome = st.hover_machine.on_enter();
            let cancel_id = if outcome.cancel_leave_timer {
                st.leave_timer.take()
            } else {
                None
            };
            let next = st.hover_machine.is_expanded() || st.is_navigating;
            (prev != next || outcome.expanded_changed, cancel_id)
        };
        if let Some(id) = cancel_id {
            crate::shell::animation::safe_remove_source(id);
        }
        if should_sync {
            Self::schedule_hover_sync(&self.state);
        }
    }

    /// Salida de puntero con histéresis cancelable (~130 ms): si el cursor
    /// reentra durante el repliegue o el retardo, nunca colapsa en cascada.
    pub fn on_hover_leave(&self) {
        let start_timer = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return;
            };
            let outcome = st.hover_machine.on_leave();
            outcome.start_leave_timer
        };
        if !start_timer {
            return;
        }
        let Ok(mut st) = self.state.try_borrow_mut() else {
            return;
        };
        if let Some(old) = st.leave_timer.take() {
            crate::shell::animation::safe_remove_source(old);
        }
        let st_w = Rc::downgrade(&self.state);
        st.leave_timer = Some(glib::timeout_add_local_once(
            Duration::from_millis(NOTIF_LEAVE_HYSTERESIS_MS),
            move || {
                let Some(s) = st_w.upgrade() else {
                    return;
                };
                let should_sync = {
                    let Ok(mut guard) = s.try_borrow_mut() else {
                        return;
                    };
                    guard.leave_timer = None;
                    let outcome = guard.hover_machine.on_leave_timeout();
                    outcome.expanded_changed
                };
                if should_sync {
                    Self::sync_hover_side_effects(&s);
                }
            },
        ));
    }

    pub fn is_hovered(&self) -> bool {
        self.state
            .try_borrow()
            .is_ok_and(|st| st.hover_machine.is_expanded() || st.is_navigating)
    }

    /// Navega entre notificaciones activas (`delta < 0` anterior, `delta > 0` siguiente).
    /// Devuelve `true` si había más de una notificación y se avanzó.
    pub fn step_page(&self, delta: isize) -> bool {
        let target = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return false;
            };
            let len = st.popups.len();
            if len <= 1 || delta == 0 {
                return false;
            }
            st.is_navigating = true;
            if delta < 0 {
                notch_notif_prev_index(st.current_index, len)
            } else {
                notch_notif_next_index(st.current_index, len)
            }
        };
        Self::restart_nav_timer(&self.state);
        Self::navigate_to(&self.state, target, None, true);
        true
    }

    /// Programa `sync_hover_side_effects` en idle (fuera del callback de señal GTK4)
    /// evitando destruir widgets activos durante `EventControllerMotion`.
    fn schedule_hover_sync(state: &Rc<RefCell<NotchNotifViewState>>) {
        let Ok(mut st) = state.try_borrow_mut() else {
            return;
        };
        if st.deferred_hover.is_some() {
            return;
        }
        let st_w = Rc::downgrade(state);
        st.deferred_hover = Some(glib::idle_add_local_once(move || {
            let Some(s) = st_w.upgrade() else {
                return;
            };
            if let Ok(mut guard) = s.try_borrow_mut() {
                guard.deferred_hover = None;
            }
            Self::sync_hover_side_effects(&s);
        }));
    }

    fn cancel_all_timers(st: &mut NotchNotifViewState) {
        if let Some(id) = st.nav_timer.take() {
            crate::shell::animation::safe_remove_source(id);
        }
        if let Some(id) = st.leave_timer.take() {
            crate::shell::animation::safe_remove_source(id);
        }
        if let Some(id) = st.cleanup_timer.take() {
            crate::shell::animation::safe_remove_source(id);
        }
        if let Some(id) = st.deferred_hover.take() {
            crate::shell::animation::safe_remove_source(id);
        }
    }

    pub fn sync_popups(&self) {
        let popups = {
            let Ok(st) = self.state.try_borrow() else {
                return;
            };
            st.notifications.popup_list()
        };
        let (target_idx, dir) = {
            let Ok(st) = self.state.try_borrow() else {
                return;
            };
            let hovered = st.hover_machine.is_expanded() || st.is_navigating;
            notch_notif_list_change_state(
                &popups,
                st.last_count,
                st.current_index,
                st.current_id,
                hovered,
            )
        };
        let is_empty = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return;
            };
            st.popups = popups;
            st.last_count = st.popups.len();
            st.dots_area.set_visible(!st.popups.is_empty());
            st.popups.is_empty()
        };
        if is_empty {
            let (old_pages, cb_opt) = {
                let Ok(mut st) = self.state.try_borrow_mut() else {
                    return;
                };
                Self::cancel_all_timers(&mut st);
                st.hover_machine.on_reset();
                st.is_navigating = false;
                st.hover_dims = None;
                st.time_labels.clear();
                st.current_index = 0;
                st.current_id = None;
                st.dots_area.queue_draw();
                let mut v = Vec::new();
                let mut child = st.stack.first_child();
                while let Some(c) = child {
                    let next = c.next_sibling();
                    v.push(c);
                    child = next;
                }
                (v, st.on_state_changed.clone())
            };
            if !old_pages.is_empty() {
                let st_w = Rc::downgrade(&self.state);
                glib::idle_add_local_once(move || {
                    if let Some(s) = st_w.upgrade()
                        && let Ok(st) = s.try_borrow()
                    {
                        for old in old_pages {
                            if old.parent().as_ref() == Some(st.stack.upcast_ref::<gtk4::Widget>())
                            {
                                st.stack.remove(&old);
                            }
                        }
                    }
                });
            }
            if let Some(cb) = cb_opt {
                cb();
            }
            return;
        }
        Self::navigate_to(&self.state, target_idx, dir, true);
    }

    fn restart_nav_timer(state: &Rc<RefCell<NotchNotifViewState>>) {
        let Ok(mut st) = state.try_borrow_mut() else {
            return;
        };
        if let Some(id) = st.nav_timer.take() {
            crate::shell::animation::safe_remove_source(id);
        }
        let hold_ms = notch_notif_navigation_hold_ms(Motion::load().duration(1.0));
        let st_w = Rc::downgrade(state);
        st.nav_timer = Some(glib::timeout_add_local_once(
            Duration::from_millis(hold_ms),
            move || {
                let Some(s) = st_w.upgrade() else {
                    return;
                };
                if let Ok(mut guard) = s.try_borrow_mut() {
                    guard.nav_timer = None;
                    guard.is_navigating = false;
                }
                Self::sync_hover_side_effects(&s);
            },
        ));
    }

    fn sync_hover_side_effects(state: &Rc<RefCell<NotchNotifViewState>>) {
        let (hovered, notif_svc, idx) = {
            let Ok(st) = state.try_borrow() else {
                return;
            };
            let h = st.hover_machine.is_expanded() || st.is_navigating;
            (h, Rc::clone(&st.notifications), st.current_index)
        };
        if hovered {
            notif_svc.pause_all_timers();
        } else {
            notif_svc.resume_all_timers();
        }
        Self::navigate_to(state, idx, None, true);
    }

    fn navigate_to(
        state: &Rc<RefCell<NotchNotifViewState>>,
        index: usize,
        forced_dir: Option<NotchNotifTransitionDir>,
        force_rebuild: bool,
    ) {
        let (item_opt, hovered, transition_dir, page_name, notif_svc, cb_opt) = {
            let Ok(mut st) = state.try_borrow_mut() else {
                return;
            };
            if index >= st.popups.len() {
                return;
            }
            let item = st.popups[index].clone();
            let same_id = st.current_id == Some(item.id);
            if same_id && !force_rebuild {
                return;
            }
            let dir = if same_id {
                StackTransitionType::None
            } else {
                let d = forced_dir
                    .unwrap_or_else(|| notch_notif_nav_direction(st.current_index, index));
                match d {
                    NotchNotifTransitionDir::Push => StackTransitionType::SlideUp,
                    NotchNotifTransitionDir::Pop => StackTransitionType::SlideDown,
                }
            };
            st.current_index = index;
            st.current_id = Some(item.id);
            st.page_counter = st.page_counter.wrapping_add(1);
            st.stack.set_transition_type(dir);
            st.stack
                .set_transition_duration(Motion::load().duration(1.0));
            let name = format!("notif-{}", st.page_counter);
            let hov = st.hover_machine.is_expanded() || st.is_navigating;
            (
                Some(item),
                hov,
                dir != StackTransitionType::None,
                name,
                Rc::clone(&st.notifications),
                st.on_state_changed.clone(),
            )
        };
        let Some(item) = item_opt else {
            return;
        };

        let dims = measure_notif_hover_dims(
            &item,
            NOTIF_COMPACT_W,
            NOTIF_COMPACT_H,
            NOTIF_MAX_HOVER_W,
            NOTIF_MAX_HOVER_H,
        );
        let expand_layout = hovered && dims.needs_expand;
        let card_w_req = if expand_layout { dims.width.max(1) } else { -1 };

        let (page, time_lbl) = build_notif_card_widget(&item, hovered, expand_layout, &notif_svc);

        let old_pages: Vec<gtk4::Widget> = {
            let Ok(mut st) = state.try_borrow_mut() else {
                return;
            };
            st.hover_dims = Some(dims);
            // En estado base (-1) nunca imponemos un ancho mínimo que estire el notch.
            st.root.set_size_request(card_w_req, -1);
            st.stack.add_named(&page, Some(&page_name));
            st.stack.set_visible_child_name(&page_name);
            st.dots_area.queue_draw();
            st.time_labels.clear();
            st.time_labels.push(time_lbl);
            let mut v = Vec::new();
            let mut child = st.stack.first_child();
            while let Some(c) = child {
                let next = c.next_sibling();
                if c != *page.upcast_ref::<gtk4::Widget>() {
                    v.push(c);
                }
                child = next;
            }
            v
        };

        // Limpieza segura de páginas previas: nunca destruirlas síncronamente
        // dentro de un dispatch de señal ni dejar dos timers peleando.
        if !old_pages.is_empty() {
            let delay_ms = if transition_dir {
                u64::from(Motion::load().duration(1.0) + 40)
            } else {
                0
            };
            if let Ok(mut st) = state.try_borrow_mut()
                && let Some(prev) = st.cleanup_timer.take()
            {
                crate::shell::animation::safe_remove_source(prev);
            }
            let st_clean = Rc::downgrade(state);
            let id = if delay_ms > 0 {
                glib::timeout_add_local_once(Duration::from_millis(delay_ms), move || {
                    if let Some(s) = st_clean.upgrade() {
                        if let Ok(mut g) = s.try_borrow_mut() {
                            g.cleanup_timer = None;
                        }
                        if let Ok(st) = s.try_borrow() {
                            for old in old_pages {
                                if old.parent().as_ref()
                                    == Some(st.stack.upcast_ref::<gtk4::Widget>())
                                {
                                    st.stack.remove(&old);
                                }
                            }
                        }
                    }
                })
            } else {
                glib::idle_add_local_once(move || {
                    if let Some(s) = st_clean.upgrade() {
                        if let Ok(mut g) = s.try_borrow_mut() {
                            g.cleanup_timer = None;
                        }
                        if let Ok(st) = s.try_borrow() {
                            for old in old_pages {
                                if old.parent().as_ref()
                                    == Some(st.stack.upcast_ref::<gtk4::Widget>())
                                {
                                    st.stack.remove(&old);
                                }
                            }
                        }
                    }
                })
            };
            if let Ok(mut st) = state.try_borrow_mut() {
                st.cleanup_timer = Some(id);
            }
        }
        if let Some(cb) = cb_opt {
            cb();
        }
    }
}

#[derive(Clone)]
pub(crate) struct WeakNotchNotificationView {
    widget: glib::WeakRef<Box>,
    state: std::rc::Weak<RefCell<NotchNotifViewState>>,
}

impl WeakNotchNotificationView {
    pub(crate) fn upgrade(&self) -> Option<NotchNotificationView> {
        Some(NotchNotificationView {
            widget: self.widget.upgrade()?,
            state: self.state.upgrade()?,
        })
    }
}

fn build_notif_card_widget(
    item: &NotificationPopupItem,
    hovered: bool,
    expanded: bool,
    notifications: &Rc<NotificationsSurface>,
) -> (Box, Label) {
    let is_critical = item.urgency >= 2;
    let outer = Box::new(Orientation::Vertical, if expanded { 8 } else { 0 });
    outer.set_hexpand(expanded);
    outer.set_overflow(gtk4::Overflow::Hidden);

    let main_overlay = Overlay::new();
    main_overlay.set_hexpand(expanded);
    main_overlay.set_overflow(gtk4::Overflow::Hidden);
    if is_critical {
        let stripes = DiagonalStripePattern::new(DiagonalStripePatternConfig {
            animation_running: true,
            ..DiagonalStripePatternConfig::default()
        });
        main_overlay.set_child(Some(&stripes.area));
    }

    let (crit_tb, crit_lr) = if expanded && is_critical {
        (6, 8)
    } else {
        (0, 0)
    };
    let main_row = Box::new(Orientation::Horizontal, 8);
    main_row.set_margin_top(crit_tb);
    main_row.set_margin_bottom(crit_tb);
    main_row.set_margin_start(crit_lr);
    main_row.set_margin_end(crit_lr);
    main_row.set_hexpand(expanded);
    main_row.set_halign(if expanded {
        gtk4::Align::Fill
    } else {
        gtk4::Align::Start
    });

    // Icono/imagen siempre de 32×32: no se amplía al hacer hover, solo el notch.
    let icon_sz = 32;
    let icon_w = crate::surfaces::notifications::build_notification_app_icon(
        &crate::surfaces::notifications::NotificationAppIconSpec {
            app_icon: item.app_icon.clone(),
            app_name: item.app_name.clone(),
            summary: item.summary.clone(),
            urgency: item.urgency,
            image: item.image.clone(),
            scale: f64::from(icon_sz) / 48.0,
            ..Default::default()
        },
    );
    icon_w.set_valign(gtk4::Align::Center);
    main_row.append(&icon_w);

    let text_col = Box::new(Orientation::Vertical, if expanded { 4 } else { 0 });
    text_col.set_hexpand(expanded);
    text_col.set_halign(if expanded {
        gtk4::Align::Fill
    } else {
        gtk4::Align::Start
    });
    text_col.set_valign(gtk4::Align::Center);

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let time_str = friendly_notif_time_string(item.timestamp_ms, now_ms);
    let time_lbl = Label::new(Some(&time_str));
    time_lbl.add_css_class("notch-notif-meta");
    if is_critical {
        time_lbl.add_css_class("critical");
    }
    time_lbl.set_visible(!time_str.is_empty());

    if expanded {
        let header_row = Box::new(Orientation::Horizontal, 4);
        header_row.set_hexpand(true);

        let sum_lbl = Label::new(Some(&item.summary));
        sum_lbl.add_css_class("notch-notif-summary");
        if is_critical {
            sum_lbl.add_css_class("critical-hover");
        }
        sum_lbl.set_ellipsize(pango::EllipsizeMode::End);
        sum_lbl.set_lines(1);
        sum_lbl.set_xalign(0.0);
        header_row.append(&sum_lbl);

        if !item.app_name.is_empty() {
            let app_lbl = Label::new(Some(&format!("• {}", item.app_name)));
            app_lbl.add_css_class("notch-notif-meta");
            if is_critical {
                app_lbl.add_css_class("critical");
            }
            app_lbl.set_ellipsize(pango::EllipsizeMode::End);
            app_lbl.set_lines(1);
            app_lbl.set_hexpand(true);
            app_lbl.set_xalign(0.0);
            header_row.append(&app_lbl);
        } else {
            let spacer = Box::new(Orientation::Horizontal, 0);
            spacer.set_hexpand(true);
            header_row.append(&spacer);
        }
        header_row.append(&time_lbl);
        text_col.append(&header_row);

        let body_text = process_notification_body(&item.body, &item.app_name, false);
        if !body_text.is_empty() {
            let body_lbl = Label::new(None);
            body_lbl.set_markup(&body_text);
            body_lbl.add_css_class("notch-notif-body");
            if is_critical {
                body_lbl.add_css_class("critical");
            }
            body_lbl.set_wrap(true);
            body_lbl.set_wrap_mode(pango::WrapMode::WordChar);
            body_lbl.set_lines(6);
            body_lbl.set_ellipsize(pango::EllipsizeMode::End);
            body_lbl.set_xalign(0.0);
            text_col.append(&body_lbl);
        }
    } else {
        let collapsed_row = Box::new(Orientation::Horizontal, 4);
        collapsed_row.set_hexpand(false);
        collapsed_row.set_halign(gtk4::Align::Start);
        let sum_lbl = Label::new(Some(&item.summary));
        sum_lbl.add_css_class("notch-notif-summary");
        if is_critical {
            sum_lbl.add_css_class("critical");
        }
        if hovered {
            sum_lbl.set_ellipsize(pango::EllipsizeMode::None);
            sum_lbl.set_wrap(true);
            sum_lbl.set_wrap_mode(pango::WrapMode::WordChar);
            sum_lbl.set_max_width_chars(-1);
        } else {
            sum_lbl.set_ellipsize(pango::EllipsizeMode::End);
            sum_lbl.set_lines(1);
            sum_lbl.set_max_width_chars(16);
        }
        sum_lbl.set_xalign(0.0);
        collapsed_row.append(&sum_lbl);

        let body_text = process_notification_body(&item.body, &item.app_name, !hovered);
        if !body_text.is_empty() {
            let dot_lbl = Label::new(Some("•"));
            dot_lbl.add_css_class("notch-notif-meta");
            if is_critical {
                dot_lbl.add_css_class("critical");
            }
            let body_lbl = Label::new(None);
            body_lbl.set_markup(&body_text);
            body_lbl.add_css_class("notch-notif-body");
            if is_critical {
                body_lbl.add_css_class("critical");
            }
            if hovered {
                body_lbl.set_ellipsize(pango::EllipsizeMode::None);
                body_lbl.set_wrap(true);
                body_lbl.set_wrap_mode(pango::WrapMode::WordChar);
                body_lbl.set_max_width_chars(-1);
            } else {
                body_lbl.set_ellipsize(pango::EllipsizeMode::End);
                body_lbl.set_lines(1);
                body_lbl.set_max_width_chars(16);
            }
            body_lbl.set_hexpand(hovered);
            body_lbl.set_xalign(0.0);
            collapsed_row.append(&dot_lbl);
            collapsed_row.append(&body_lbl);
        }
        text_col.append(&collapsed_row);
    }
    main_row.append(&text_col);

    // Dismiss button (`24×24`, visible on hover even for compact notifications)
    let dismiss_sz = notch_notif_dismiss_size(hovered);
    if dismiss_sz > 0 {
        let notif_w = Rc::downgrade(notifications);
        let nid = item.id;
        let dismiss_btn = crate::surfaces::notifications::build_notification_dismiss_button(
            true,
            item.urgency,
            move || {
                if let Some(n) = notif_w.upgrade() {
                    n.dismiss(nid);
                }
            },
        );
        dismiss_btn.set_size_request(dismiss_sz, dismiss_sz);
        main_row.append(&dismiss_btn);
    }

    if is_critical {
        main_overlay.add_overlay(&main_row);
        main_overlay.set_measure_overlay(&main_row, true);
    } else {
        main_overlay.set_child(Some(&main_row));
    }
    outer.append(&main_overlay);

    if let Some(acts_row) = crate::surfaces::notifications::build_notification_action_buttons(
        item.id,
        &item.actions,
        expanded && !item.is_cached,
        item.urgency,
        notifications,
    ) {
        outer.append(&acts_row);
    }

    (outer, time_lbl)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_dims_short_does_not_expand() {
        let mut called = false;
        let dims = compute_notif_hover_dims(
            NOTIF_COMPACT_W,
            NOTIF_COMPACT_H,
            NOTIF_MAX_HOVER_W,
            NOTIF_MAX_HOVER_H,
            210,
            false,
            0,
            false,
            1,
            |_| {
                called = true;
                999
            },
        );
        assert!(!dims.needs_expand);
        assert_eq!(dims.width, NOTIF_COMPACT_W);
        assert_eq!(dims.height, NOTIF_COMPACT_H);
        assert!(
            !called,
            "short notification should not trigger wrapped measurement"
        );
    }

    #[test]
    fn hover_dims_medium_grows_proportionally() {
        let dims = compute_notif_hover_dims(
            NOTIF_COMPACT_W,
            NOTIF_COMPACT_H,
            NOTIF_MAX_HOVER_W,
            NOTIF_MAX_HOVER_H,
            390,
            false,
            0,
            false,
            1,
            |w| {
                assert_eq!(w, 390);
                88
            },
        );
        assert!(dims.needs_expand);
        assert_eq!(dims.width, 390);
        assert_eq!(dims.height, 88);
    }

    #[test]
    fn hover_dims_very_long_clamped_to_max() {
        let dims = compute_notif_hover_dims(
            NOTIF_COMPACT_W,
            NOTIF_COMPACT_H,
            NOTIF_MAX_HOVER_W,
            NOTIF_MAX_HOVER_H,
            1800,
            true,
            0,
            false,
            1,
            |w| {
                assert_eq!(w, NOTIF_MAX_HOVER_W);
                950
            },
        );
        assert!(dims.needs_expand);
        assert_eq!(dims.width, NOTIF_MAX_HOVER_W);
        assert_eq!(dims.height, NOTIF_MAX_HOVER_H);
        assert!(dims.width >= 1 && dims.height >= 1);
    }

    #[test]
    fn hover_dims_short_with_actions_expands_for_action_row() {
        let dims = compute_notif_hover_dims(
            NOTIF_COMPACT_W,
            NOTIF_COMPACT_H,
            NOTIF_MAX_HOVER_W,
            NOTIF_MAX_HOVER_H,
            240,
            false,
            2,
            false,
            1,
            |w| {
                assert_eq!(w, NOTIF_COMPACT_W);
                NOTIF_COMPACT_H + 40
            },
        );
        assert!(dims.needs_expand);
        assert_eq!(dims.width, NOTIF_COMPACT_W);
        assert_eq!(dims.height, NOTIF_COMPACT_H + 40);
    }

    #[test]
    fn hover_machine_enter_leave_and_reenter_mid_hysteresis() {
        let mut m = NotchNotifHoverMachine::new();
        assert_eq!(m.phase(), NotchNotifHoverPhase::Idle);
        assert!(!m.is_expanded());

        let o = m.on_enter();
        assert_eq!(o.phase, NotchNotifHoverPhase::Hovered);
        assert!(o.expanded_changed);
        assert!(!o.start_leave_timer);

        // Leave starts hysteresis timer without collapsing synchronously
        let o = m.on_leave();
        assert_eq!(o.phase, NotchNotifHoverPhase::LeavePending);
        assert!(!o.expanded_changed);
        assert!(o.start_leave_timer);
        assert!(m.is_expanded());

        // Re-enter cancels leave timer and stays expanded
        let o = m.on_enter();
        assert_eq!(o.phase, NotchNotifHoverPhase::Hovered);
        assert!(!o.expanded_changed);
        assert!(o.cancel_leave_timer);

        // Stale timeout after re-entry is ignored
        let o = m.on_leave_timeout();
        assert_eq!(o.phase, NotchNotifHoverPhase::Hovered);
        assert!(!o.expanded_changed);

        // Clean leave + timeout returns to Idle (0 Hz)
        let o = m.on_leave();
        assert!(o.start_leave_timer);
        let o = m.on_leave_timeout();
        assert_eq!(o.phase, NotchNotifHoverPhase::Idle);
        assert!(o.expanded_changed);
        assert!(!m.is_expanded());
    }

    #[test]
    fn hover_machine_reset_on_dismiss_during_hover_or_leave() {
        let mut m = NotchNotifHoverMachine::new();
        m.on_enter();
        let o = m.on_reset();
        assert_eq!(o.phase, NotchNotifHoverPhase::Idle);
        assert!(o.expanded_changed);
        assert!(!o.cancel_leave_timer);

        m.on_enter();
        m.on_leave();
        let o = m.on_reset();
        assert_eq!(o.phase, NotchNotifHoverPhase::Idle);
        assert!(o.expanded_changed);
        assert!(o.cancel_leave_timer);

        // Double leave/timeout while Idle are safe no-ops
        assert_eq!(m.on_leave().phase, NotchNotifHoverPhase::Idle);
        assert!(!m.on_leave_timeout().expanded_changed);
    }
}
