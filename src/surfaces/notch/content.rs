use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotchContentContext {
    pub bar_position: String,
    pub notch_position: String,
    pub bar_pinned: bool,
    pub bar_hover_active: bool,
    pub bar_available_on_fullscreen: bool,
    pub notch_keep_hidden: bool,
    pub notch_theme: NotchTheme,
    pub has_windows: bool,
    pub active_window_fullscreen: bool,
    pub screen_notch_open: bool,
    pub dashboard_visible: bool,
    pub dashboard_current_tab: i32,
    pub widgets_tab_current_index: i32,
    pub has_active_notifications: bool,
    pub hover_active: bool,
}

impl Default for NotchContentContext {
    fn default() -> Self {
        Self {
            bar_position: "top".to_owned(),
            notch_position: "top".to_owned(),
            bar_pinned: true,
            bar_hover_active: false,
            bar_available_on_fullscreen: false,
            notch_keep_hidden: false,
            notch_theme: NotchTheme::Default,
            has_windows: false,
            active_window_fullscreen: false,
            screen_notch_open: false,
            dashboard_visible: false,
            dashboard_current_tab: 0,
            widgets_tab_current_index: 0,
            has_active_notifications: false,
            hover_active: false,
        }
    }
}

impl NotchContentContext {
    pub fn effective_bar_hover_active(&self) -> bool {
        self.bar_position == self.notch_position && self.bar_hover_active
    }

    pub fn interaction_active(&self) -> bool {
        self.screen_notch_open
            || self.has_active_notifications
            || self.hover_active
            || self.effective_bar_hover_active()
    }
}

pub fn notch_should_auto_hide(ctx: &NotchContentContext) -> bool {
    if ctx.bar_position != ctx.notch_position {
        if ctx.notch_keep_hidden {
            return true;
        }
        // `Island` notch (e.g. Frutiger Aqua with bottom bar + top island)
        // stays visible when `keepHidden` is false unless fullscreen.
        if ctx.notch_theme == NotchTheme::Island {
            return ctx.active_window_fullscreen;
        }
        return ctx.has_windows || ctx.active_window_fullscreen;
    }
    !ctx.bar_pinned || ctx.active_window_fullscreen
}

pub fn notch_should_reveal(ctx: &NotchContentContext) -> bool {
    // When `keepHidden` is true AND bar/notch are on different edges, ONLY show on interaction.
    // On the same edge, `keepHidden` is ignored for bar synchronization consistency.
    if ctx.notch_keep_hidden && ctx.bar_position != ctx.notch_position {
        return ctx.interaction_active();
    }
    if ctx.active_window_fullscreen && !ctx.bar_available_on_fullscreen {
        return false;
    }
    if !notch_should_auto_hide(ctx) {
        return true;
    }
    ctx.interaction_active()
}

pub fn notch_hover_region_dims(
    region_w: i32,
    region_h: i32,
    reveal: bool,
    hover_region_height: i32,
) -> (i32, i32) {
    (
        (region_w + 20).max(20),
        if reveal {
            region_h.max(1)
        } else {
            hover_region_height.max(8)
        },
    )
}

pub fn notch_edge_margin(
    theme: NotchTheme,
    frame_enabled: bool,
    frame_thickness: i32,
    active_window_fullscreen: bool,
) -> i32 {
    let frame_offset = if frame_enabled && !active_window_fullscreen {
        frame_thickness.max(0)
    } else {
        0
    };
    let theme_gap = match theme {
        NotchTheme::Island => 4,
        NotchTheme::Default => 0,
    };
    theme_gap + frame_offset
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_reveal_translate_y(reveal: bool, position: NotchPosition, notch_h: i32) -> i32 {
    if reveal {
        0
    } else {
        let delta = notch_h.max(50) + 16;
        match position {
            NotchPosition::Top => -delta,
            NotchPosition::Bottom => delta,
        }
    }
}

/// Shows the notch-attached popup only while the notch is open
/// occupies the notch.
pub fn notch_should_show_notification_popup(
    has_active_notifications: bool,
    screen_notch_open: bool,
    dashboard_visible: bool,
    dashboard_current_tab: i32,
    widgets_tab_current_index: i32,
) -> bool {
    if !has_active_notifications {
        return false;
    }
    // hidden — attaching it to the compact notch inflated the layer-shell
    // host to the full natural height of the notification list.
    if !screen_notch_open {
        return false;
    }
    if dashboard_visible {
        return !(dashboard_current_tab == 0 && widgets_tab_current_index == 0);
    }
    true
}

pub fn notch_should_show_notification_popup_on_monitor(
    has_active_notifications: bool,
    screen_notch_open: bool,
    dashboard_visible: bool,
    dashboard_current_tab: i32,
    widgets_tab_current_index: i32,
    monitor_focused: bool,
) -> bool {
    monitor_focused
        && notch_should_show_notification_popup(
            has_active_notifications,
            screen_notch_open,
            dashboard_visible,
            dashboard_current_tab,
            widgets_tab_current_index,
        )
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_popup_container_dims(
    should_show: bool,
    popup_hovered: bool,
    inner_popup_h: i32,
    roundness: i32,
) -> (i32, i32, i32) {
    let w = if popup_hovered { 420 + 48 } else { 320 + 48 };
    let h = if should_show { inner_popup_h + 16 } else { 0 };
    let r = if roundness > 0 { roundness + 20 } else { 0 };
    (w, h, r)
}

pub fn notch_notification_host_dims(
    notch_w: i32,
    notch_h: i32,
    popup_w: i32,
    popup_h: i32,
    popup_visible: bool,
) -> (i32, i32) {
    (
        notch_w.max(popup_w).max(1),
        (notch_h + if popup_visible { popup_h.max(0) } else { 0 }).max(1),
    )
}

/// Resize the layer-shell host so the attached notification card fits below
/// (top notch) or above (bottom notch) the notch without clipping. The notch
/// dimensions come from a content measurement of `notch_root` so repeated
/// calls stay stable even while `outer` already carries the popup-inclusive
/// size request.
pub(super) fn queue_notch_notification_host_resize(
    window: &gtk4::ApplicationWindow,
    outer: &Box,
    popup: &Revealer,
    island_w: i32,
    island_h: i32,
) {
    let popup_visible = popup.reveals_child();
    let popup_alloc = popup.allocation();
    let (host_w, host_h) = notch_notification_host_dims(
        island_w,
        island_h,
        popup_alloc.width().max(1),
        popup_alloc.height(),
        popup_visible,
    );
    // Hard clamp matching `apply_default_view_geometry`'s bound so the
    // hovered island width (492) is never clipped while the popup is shown.
    let host_w = host_w.clamp(1, 520);
    let host_h = host_h.clamp(1, 420);
    set_notch_window_size(window, outer, host_w, host_h);
}

/// Single authority for the layer-shell surface size. `set_size_request`
/// alone never shrinks a mapped layer-shell surface: GTK keeps allocating
/// the last committed allocation while the content minimum stays below it,
/// so the surface froze wide (the "notch grows forever" drift). Proposing
/// the size via `set_default_size` as well forces GDK to commit a new
/// buffer size, making the surface track the animated width exactly.
pub(super) fn set_notch_window_size(window: &gtk4::ApplicationWindow, outer: &Box, w: i32, h: i32) {
    let w = w.max(1);
    let h = h.max(1);
    let same_req = outer.width_request() == w && outer.height_request() == h;
    let same_win = window.width() == w && window.height() == h;
    let same_win_req = window.width_request() == w && window.height_request() == h;
    if same_req && same_win && same_win_req {
        return;
    }
    outer.set_size_request(w, h);
    window.set_size_request(w, h);
    if !same_win {
        window.set_default_size(w, h);
    }
    outer.queue_resize();
    window.queue_resize();
}
