use super::*;

pub(super) fn trace_asymmetric_rect(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    tl: f64,
    tr: f64,
    br: f64,
    bl: f64,
) {
    let (tl, tr, br, bl) = (
        tl.min(w / 2.0).min(h / 2.0).max(0.0),
        tr.min(w / 2.0).min(h / 2.0).max(0.0),
        br.min(w / 2.0).min(h / 2.0).max(0.0),
        bl.min(w / 2.0).min(h / 2.0).max(0.0),
    );
    cr.new_sub_path();
    cr.arc(w - tr, tr, tr, -FRAC_PI_2, 0.0);
    cr.arc(w - br, h - br, br, 0.0, FRAC_PI_2);
    cr.arc(bl, h - bl, bl, FRAC_PI_2, PI);
    cr.arc(tl, tl, tl, PI, 1.5 * PI);
    cr.close_path();
}

pub fn battery_arc_target_deg(available: bool, pct: f64) -> f64 {
    if !available {
        return 0.0;
    }
    let gap = 45.0;
    (pct.clamp(0.0, 100.0) / 100.0) * (360.0 - 2.0 * gap)
}

pub fn battery_color_rgb(pal: &ThemePalette, available: bool, pct: f64) -> (f64, f64, f64) {
    if !available {
        return parse_hex_rgb(&pal.over_background);
    }
    let red = parse_hex_rgb(&pal.red);
    let green = parse_hex_rgb(&pal.green);
    if pct <= 15.0 {
        red
    } else if pct >= 85.0 {
        green
    } else {
        let ratio = (pct - 15.0) / (85.0 - 15.0);
        (
            red.0 + (green.0 - red.0) * ratio,
            red.1 + (green.1 - red.1) * ratio,
            red.2 + (green.2 - red.2) * ratio,
        )
    }
}

pub fn power_profile_icon(profile: &str) -> &'static str {
    match profile {
        "power-saver" | "low-power" => icons::POWER_SAVE,
        "performance" => icons::PERFORMANCE,
        _ => icons::BALANCED,
    }
}

pub fn power_profile_display_name(profile: &str) -> String {
    match profile {
        "power-saver" | "low-power" => i18n::t("power_profile.power_save"),
        "performance" => i18n::t("power_profile.performance"),
        _ => i18n::t("power_profile.balanced"),
    }
}

pub fn battery_icon_glyph(available: bool, plugged_in: bool, profile: &str) -> &'static str {
    if available {
        if plugged_in {
            icons::PLUG
        } else {
            icons::LIGHTNING
        }
    } else {
        power_profile_icon(profile)
    }
}

/// plugged in → charging glyph (takes precedence over the percentage);
/// otherwise level by percentage: `>75` full, `>50` high, `>25` medium,
pub fn battery_detail_glyph(available: bool, plugged_in: bool, pct: f64) -> &'static str {
    if !available {
        return icons::BATTERY_EMPTY;
    }
    if plugged_in {
        return icons::BATTERY_CHARGING;
    }
    if pct > 75.0 {
        return icons::BATTERY_FULL;
    }
    if pct > 50.0 {
        return icons::BATTERY_HIGH;
    }
    if pct > 25.0 {
        return icons::BATTERY_MEDIUM;
    }
    if pct > 5.0 {
        return icons::BATTERY_LOW;
    }
    icons::BATTERY_EMPTY
}

pub fn battery_tooltip_text(snap: &BatterySnapshot) -> String {
    if snap.available {
        let pct_str = format!("{}", snap.percentage.round() as i32);
        if snap.is_charging {
            i18n::t("battery.status_charging")
                .replace("%1", &pct_str)
                .replace("%2", &i18n::t("battery.charging"))
        } else {
            i18n::t("battery.status").replace("%1", &pct_str)
        }
    } else {
        i18n::t("battery.power_profile")
            .replace("%1", &power_profile_display_name(&snap.current_profile))
    }
}

pub fn format_battery_duration(secs: u64) -> String {
    let mins = secs / 60;
    let h = mins / 60;
    let m = mins % 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn battery_service_icon_glyph(
    available: bool,
    is_plugged_in: bool,
    percentage: f64,
) -> &'static str {
    if !available {
        icons::BATTERY_EMPTY
    } else if is_plugged_in {
        icons::BATTERY_CHARGING
    } else if percentage > 75.0 {
        icons::BATTERY_FULL
    } else if percentage > 50.0 {
        icons::BATTERY_HIGH
    } else if percentage > 25.0 {
        icons::BATTERY_MEDIUM
    } else if percentage > 5.0 {
        icons::BATTERY_LOW
    } else {
        icons::BATTERY_EMPTY
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryAlertSpec {
    pub threshold: u8,
    pub percentage: u8,
    pub is_critical: bool,
    pub summary: &'static str,
    pub body: String,
}

pub fn evaluate_battery_alert(
    available: bool,
    is_plugged_in: bool,
    percentage: f64,
    last_threshold: &mut u8,
) -> Option<BatteryAlertSpec> {
    if !available || is_plugged_in {
        *last_threshold = 0;
        return None;
    }
    let rounded = percentage.floor().clamp(0.0, 100.0) as u8;
    let threshold = if rounded <= 10 {
        10
    } else if rounded <= 20 {
        20
    } else {
        0
    };
    if threshold == 0 {
        *last_threshold = 0;
        return None;
    }
    if threshold == *last_threshold {
        return None;
    }
    *last_threshold = threshold;
    let is_critical = threshold <= 10;
    let summary = if is_critical {
        "Critical battery"
    } else {
        "Low battery"
    };
    let suffix = if is_critical {
        " Connect your charger or enable power saver."
    } else {
        " Enable power saver to reduce consumption."
    };
    Some(BatteryAlertSpec {
        threshold,
        percentage: rounded,
        is_critical,
        summary,
        body: format!("Battery is at {rounded}%.{suffix}"),
    })
}

pub(super) fn evaluate_and_notify_battery_alert(snap: &BatterySnapshot) {
    static LAST_BATTERY_ALERT_THRESHOLD: OnceLock<Mutex<u8>> = OnceLock::new();
    let lock = LAST_BATTERY_ALERT_THRESHOLD.get_or_init(|| Mutex::new(0));
    let Ok(mut last) = lock.lock() else {
        return;
    };
    let Some(spec) = evaluate_battery_alert(
        snap.available,
        snap.is_plugged_in,
        snap.percentage,
        &mut last,
    ) else {
        return;
    };
    drop(last);

    crate::surfaces::notifications::notify_internal(
        crate::surfaces::notifications::InternalNotificationRequest {
            app_name: "Battery",
            summary: spec.summary,
            body: &spec.body,
            urgency: 2,
            history_priority: 100,
            expire_timeout: 10_000,
            replace_key: "battery-low-alert",
            actions: &[("enable-power-saver", "Power saver"), ("dismiss", "Ignore")],
            on_action: Arc::new(|action| {
                if action == "enable-power-saver" {
                    let _ = set_power_profile("power-saver");
                }
            }),
        },
    );
}
