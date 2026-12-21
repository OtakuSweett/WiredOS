//! Workspaces de la barra — geometría de slots, easing y funcs puras de

use super::*;

pub(super) const WS_SLOT_W: f64 = 28.0;
pub(super) const WS_H: f64 = 28.0;

pub(super) fn set_power_profile(profile: &str) -> std::io::Result<()> {
    crate::shared::power::PowerManager::set_power_profile(profile)
}

pub(super) fn ws_out_cubic(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

pub(super) fn ws_out_sine(t: f64) -> f64 {
    (t * FRAC_PI_2).sin()
}

pub(crate) fn workspaces_group_for_monitor(mon_name: &str, active_ws_id: i32, shown: i32) -> i32 {
    if mon_name == "HDMI-A-2" {
        1
    } else if mon_name == "DP-2" {
        0
    } else {
        let s = shown.max(1);
        let ws = if active_ws_id < 1 { 1 } else { active_ws_id };
        (ws - 1) / s
    }
}

pub(crate) fn workspaces_display_num(value: i32, dynamic_mode: bool, shown: i32) -> String {
    if dynamic_mode {
        return value.to_string();
    }
    let s = shown.max(1);
    let num = ((value - 1).rem_euclid(s)) + 1;
    if num == 10 {
        "0".to_owned()
    } else {
        num.to_string()
    }
}

pub(crate) fn workspaces_special_name(
    mon: &crate::shared::hypr_ipc::CompositorMonitor,
) -> Option<String> {
    let is_special = (mon.special_workspace_id != 0 && !mon.special_workspace_name.is_empty())
        || mon.active_workspace_special
        || mon.active_workspace_id < 0;
    if !is_special {
        return None;
    }
    let raw = if mon.special_workspace_id != 0 && !mon.special_workspace_name.is_empty() {
        mon.special_workspace_name.as_str()
    } else {
        mon.active_workspace_name.as_str()
    };
    let stripped = raw.strip_prefix("special:").unwrap_or(raw);
    Some(if stripped.is_empty() {
        "special".to_owned()
    } else {
        stripped.to_owned()
    })
}

pub(crate) fn workspaces_compute_slots(
    dynamic_mode: bool,
    shown: i32,
    group: i32,
    active_ws_id: i32,
    workspaces: &[crate::shared::hypr_ipc::CompositorWorkspace],
    occupation: &std::collections::HashSet<i32>,
) -> (Vec<i32>, Vec<bool>, usize) {
    let shown_u = shown.max(1) as usize;
    if dynamic_mode {
        let mut ids: Vec<i32> = workspaces
            .iter()
            .map(|w| w.id)
            .filter(|id| *id > 0 && occupation.contains(id))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids.truncate(shown_u);

        let active = active_ws_id.max(1);
        if !ids.contains(&active) {
            ids.push(active);
            ids.sort_unstable();
            if ids.len() > shown_u {
                ids.pop();
            }
        }
        let active_idx = ids
            .iter()
            .position(|id| *id == active)
            .unwrap_or_else(|| ids.partition_point(|id| *id < active));
        let eff_count = ids.len().max(active_idx + 1);
        let mut slot_ids = ids;
        while slot_ids.len() < eff_count {
            slot_ids.push(active);
        }
        let occ_flags = slot_ids.iter().map(|id| occupation.contains(id)).collect();
        (slot_ids, occ_flags, active_idx)
    } else {
        let active_idx = ((active_ws_id.max(1) - 1).rem_euclid(shown.max(1))) as usize;
        let base = group * shown.max(1);
        let mut slot_ids = Vec::with_capacity(shown_u);
        let mut occ_flags = Vec::with_capacity(shown_u);
        for i in 0..shown_u {
            let id = base + (i as i32) + 1;
            slot_ids.push(id);
            occ_flags.push(occupation.contains(&id));
        }
        (slot_ids, occ_flags, active_idx)
    }
}

pub(crate) fn workspaces_occupied_ranges(occupied: &[bool]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start: Option<usize> = None;
    for (i, &is_occ) in occupied.iter().enumerate() {
        if is_occ {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            ranges.push((s, i - 1));
        }
    }
    if let Some(s) = start
        && !occupied.is_empty()
    {
        ranges.push((s, occupied.len() - 1));
    }
    ranges
}

pub(crate) fn workspaces_horizontal_icon_positions_with<F>(
    clients: &[crate::shared::hypr_ipc::CompositorClient],
    mon_w: i32,
    mon_h: i32,
    btn_size: f64,
    mut resolve_icon: F,
) -> Vec<(String, f64, f64)>
where
    F: FnMut(&str) -> Option<String>,
{
    let mon_w = f64::from(mon_w.max(1));
    let mon_h = f64::from(mon_h.max(1));
    let center = btn_size / 2.0;

    let mut valid: Vec<(&crate::shared::hypr_ipc::CompositorClient, String)> = Vec::new();
    for c in clients {
        if c.class.is_empty() {
            continue;
        }
        if let Some(icon) = resolve_icon(&c.class)
            && !icon.is_empty()
        {
            valid.push((c, icon));
            if valid.len() >= 4 {
                break;
            }
        }
    }

    let mut out = Vec::with_capacity(valid.len());
    match valid.len() {
        0 => {}
        1 => {
            out.push((valid[0].1.clone(), center - 5.0, btn_size - 10.0));
        }
        2 => {
            let diff_x = (valid[0].0.at[0] - valid[1].0.at[0]).abs();
            let diff_y = (valid[0].0.at[1] - valid[1].0.at[1]).abs();
            if diff_y > diff_x {
                let (top, bot) = if valid[0].0.at[1] <= valid[1].0.at[1] {
                    (&valid[0], &valid[1])
                } else {
                    (&valid[1], &valid[0])
                };
                out.push((top.1.clone(), center - 5.0, 1.0));
                out.push((bot.1.clone(), center - 5.0, btn_size - 11.0));
            } else {
                let (left, right) = if valid[0].0.at[0] <= valid[1].0.at[0] {
                    (&valid[0], &valid[1])
                } else {
                    (&valid[1], &valid[0])
                };
                out.push((left.1.clone(), 1.0, btn_size - 11.0));
                out.push((right.1.clone(), btn_size - 11.0, btn_size - 11.0));
            }
        }
        3 => {
            let wide_idx = valid
                .iter()
                .position(|(w, _)| f64::from(w.size[0]) > mon_w * 0.65);
            let tall_idx = valid
                .iter()
                .position(|(w, _)| f64::from(w.size[1]) > mon_h * 0.65);
            if let Some(wi) = wide_idx {
                let wide = &valid[wi];
                let mid_y = f64::from(wide.0.at[1]) + f64::from(wide.0.size[1]) / 2.0;
                let mut others: Vec<_> = valid
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != wi)
                    .map(|(_, v)| v)
                    .collect();
                others.sort_by_key(|(w, _)| w.at[0]);
                if mid_y > mon_h * 0.5 {
                    out.push((others[0].1.clone(), 1.0, 1.0));
                    out.push((others[1].1.clone(), btn_size - 11.0, 1.0));
                    out.push((wide.1.clone(), center - 5.0, btn_size - 11.0));
                } else {
                    out.push((wide.1.clone(), center - 5.0, 1.0));
                    out.push((others[0].1.clone(), 1.0, btn_size - 11.0));
                    out.push((others[1].1.clone(), btn_size - 11.0, btn_size - 11.0));
                }
            } else if let Some(ti) = tall_idx {
                let tall = &valid[ti];
                let mid_x = f64::from(tall.0.at[0]) + f64::from(tall.0.size[0]) / 2.0;
                let mut others: Vec<_> = valid
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != ti)
                    .map(|(_, v)| v)
                    .collect();
                others.sort_by_key(|(w, _)| w.at[1]);
                if mid_x < mon_w * 0.5 {
                    out.push((tall.1.clone(), 1.0, center - 5.0));
                    out.push((others[0].1.clone(), btn_size - 11.0, 1.0));
                    out.push((others[1].1.clone(), btn_size - 11.0, btn_size - 11.0));
                } else {
                    out.push((others[0].1.clone(), 1.0, 1.0));
                    out.push((others[1].1.clone(), 1.0, btn_size - 11.0));
                    out.push((tall.1.clone(), btn_size - 11.0, center - 5.0));
                }
            } else {
                for (w, ic) in valid {
                    let cx = (f64::from(w.at[0]) + f64::from(w.size[0]) / 2.0) / mon_w;
                    let cy = (f64::from(w.at[1]) + f64::from(w.size[1]) / 2.0) / mon_h;
                    out.push((
                        ic,
                        if cx < 0.5 { 1.0 } else { btn_size - 11.0 },
                        if cy < 0.5 { 1.0 } else { btn_size - 11.0 },
                    ));
                }
            }
        }
        _ => {
            for (w, ic) in valid {
                let cx = (f64::from(w.at[0]) + f64::from(w.size[0]) / 2.0) / mon_w;
                let cy = (f64::from(w.at[1]) + f64::from(w.size[1]) / 2.0) / mon_h;
                out.push((
                    ic,
                    if cx < 0.5 { 1.0 } else { btn_size - 11.0 },
                    if cy < 0.5 { 1.0 } else { btn_size - 11.0 },
                ));
            }
        }
    }
    for (_, x, y) in &mut out {
        *x = x.clamp(0.0, btn_size - 10.0);
        *y = y.clamp(0.0, btn_size - 10.0);
    }
    out
}

pub(crate) fn workspaces_vertical_icons_with<F>(
    clients: &[crate::shared::hypr_ipc::CompositorClient],
    mut resolve_icon: F,
) -> (Vec<String>, i32)
where
    F: FnMut(&str) -> Option<String>,
{
    let mut seen = std::collections::HashSet::new();
    let mut icons = Vec::new();
    for c in clients {
        if c.class.is_empty() || !seen.insert(c.class.as_str()) {
            continue;
        }
        if let Some(ic) = resolve_icon(&c.class)
            && !ic.is_empty()
        {
            icons.push(ic);
            if icons.len() >= 3 {
                break;
            }
        }
    }
    let size = if icons.len() > 2 { 8 } else { 10 };
    (icons, size)
}
