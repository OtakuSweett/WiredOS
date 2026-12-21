use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegratedDockSlot {
    Start,
    Center,
    End,
}

/// horizontal bars map `left`/`start` → Start and `right`/`end` → End,
/// everything else (including `top`/`bottom`) falls back to Center.
pub fn integrated_dock_slot(position: &str) -> IntegratedDockSlot {
    match position.trim().to_ascii_lowercase().as_str() {
        "left" | "start" => IntegratedDockSlot::Start,
        "right" | "end" => IntegratedDockSlot::End,
        _ => IntegratedDockSlot::Center,
    }
}

/// `topLeft, topRight, bottomRight, bottomLeft` corner radii.
/// outer, endRadius = dockAtEnd ? inner : outer, mapped by
/// endRadius = outerRadius (the dock is always appended after the pin
/// button) → (start, start, end, end) = (inner, inner, outer, outer),
/// independent of `Config.dock.position`.
pub fn integrated_dock_corner_radii(cfg: &BarBgConfig) -> (f64, f64, f64, f64) {
    if cfg.is_vertical() {
        let (s, e) = (cfg.inner_pill_radius(), cfg.outer_pill_radius());
        return (s, s, e, e);
    }
    let slot = cfg.integrated_dock_slot();
    let (start_r, end_r) = match slot {
        IntegratedDockSlot::Start => (cfg.inner_pill_radius(), cfg.outer_pill_radius()),
        IntegratedDockSlot::Center => (cfg.outer_pill_radius(), cfg.outer_pill_radius()),
        IntegratedDockSlot::End => (cfg.outer_pill_radius(), cfg.inner_pill_radius()),
    };
    (start_r, end_r, end_r, start_r)
}

pub fn integrated_dock_preferred_dimensions(is_vertical: bool, content_len: i32) -> (i32, i32) {
    let padded = content_len.max(0) + 8;
    if is_vertical {
        (36, padded)
    } else {
        (padded, 36)
    }
}

pub fn integrated_dock_button_dimensions(
    is_separator: bool,
    is_vertical: bool,
    icon_size: i32,
) -> (i32, i32) {
    if is_separator {
        if is_vertical {
            (icon_size, 2)
        } else {
            (2, icon_size)
        }
    } else {
        (icon_size + 8, icon_size + 8)
    }
}

pub fn integrated_dock_button_bg_alpha(active: bool, hovered: bool, pressed: bool) -> f64 {
    let base_alpha = if active {
        1.0
    } else if hovered || pressed {
        0.15
    } else {
        0.0
    };
    let opacity = if pressed {
        1.0
    } else if active {
        0.3
    } else {
        0.7
    };
    base_alpha * opacity
}

pub fn integrated_dock_indicator_layout(instance_count: usize) -> (usize, f64) {
    let count = instance_count.min(3);
    let len = if instance_count <= 3 { 6.0 } else { 4.0 };
    (count, len)
}

pub fn integrated_dock_indicator_rgba(pal: &ThemePalette, active: bool) -> (f64, f64, f64, f64) {
    if active {
        let (r, g, b) = parse_hex_rgb(&pal.sr_item("overprimary"));
        (r, g, b, 1.0)
    } else {
        let (r, g, b) = parse_hex_rgb(&pal.over_background);
        (r, g, b, 0.4)
    }
}

/// 36px, `PreserveAspectFit`) with a `Tinted` overlay active only when
/// loaded as a 36px pixbuf and routed through the shared `TintedImage`
/// (documented Cairo approximation of the palette shader); when the pixbuf
/// cannot be resolved, falls back to the plain themed image.
pub(super) fn dock_icon_widget(icon_name: &str, tint_icons: bool) -> Image {
    if tint_icons {
        let icon_px = 36i32;
        let pb = if icon_name.starts_with('/') {
            gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(icon_name, icon_px, icon_px, true).ok()
        } else if let Some(display) = gdk::Display::default() {
            let theme = gtk4::IconTheme::for_display(&display);
            if theme.has_icon(icon_name) {
                let paintable = theme.lookup_icon(
                    icon_name,
                    &[],
                    icon_px,
                    1,
                    gtk4::TextDirection::None,
                    gtk4::IconLookupFlags::empty(),
                );
                paintable.file().and_then(|f| f.path()).and_then(|p| {
                    gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(&p, icon_px, icon_px, true).ok()
                })
            } else {
                None
            }
        } else {
            None
        };
        if let Some(pb) = pb {
            let tinted = TintedImage::new(TintedConfig {
                active: true,
                full_tint: false,
            });
            tinted.set_pixbuf(Some(&pb));
            return tinted.image;
        }
    }
    if icon_name.starts_with('/') {
        Image::from_file(icon_name)
    } else {
        Image::from_icon_name(icon_name)
    }
}
