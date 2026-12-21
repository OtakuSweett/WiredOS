//! (`compute_overview_grid_geom`, `step_workspace_in_group`,
//! `compute_overview_window_rect`).

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OverviewGridGeom {
    pub scale: f64,
    pub rows: i32,
    pub cols: i32,
    pub shown: i32,
    pub cell_w: f64,
    pub cell_h: f64,
    pub pad: f64,
    pub spacing: f64,
    pub step_x: f64,
    pub step_y: f64,
    pub grid_w: f64,
    pub grid_h: f64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_overview_grid_geom(
    mon_w: i32,
    mon_h: i32,
    mon_scale: f64,
    vertical_transform: bool,
    cfg_rows: i32,
    cfg_cols: i32,
    cfg_scale: f64,
    spacing: f64,
    bar_position: &str,
    bar_reserved: f64,
) -> OverviewGridGeom {
    let is_vertical = mon_h > mon_w || vertical_transform;
    let base_scale = if cfg_scale > 0.0 { cfg_scale } else { 0.16 };
    let scale = if is_vertical {
        base_scale * 0.9
    } else {
        base_scale
    };
    let rows = if is_vertical {
        cfg_rows.max(cfg_cols)
    } else {
        cfg_rows.min(cfg_cols)
    }
    .max(1);
    let cols = if is_vertical {
        cfg_rows.min(cfg_cols)
    } else {
        cfg_rows.max(cfg_cols)
    }
    .max(1);
    let shown = (rows * cols).max(1);

    let safe_mon_scale = if mon_scale > 0.0 { mon_scale } else { 1.0 };
    let mut iw = (mon_w as f64 / safe_mon_scale) * scale;
    if bar_position == "left" || bar_position == "right" {
        iw -= bar_reserved * scale;
    }
    let cell_w = iw.max(50.0).round();

    let mut ih = (mon_h as f64 / safe_mon_scale) * scale;
    if bar_position == "top" || bar_position == "bottom" {
        ih -= bar_reserved * scale;
    }
    let cell_h = ih.max(50.0).round();

    let pad = 8.0; // `Overview.qml:26` `workspacePadding`
    let step_x = cell_w + pad + spacing;
    let step_y = cell_h + pad + spacing;
    let grid_w = cols as f64 * (cell_w + pad) + (cols - 1).max(0) as f64 * spacing;
    let grid_h = rows as f64 * (cell_h + pad) + (rows - 1).max(0) as f64 * spacing;

    OverviewGridGeom {
        scale,
        rows,
        cols,
        shown,
        cell_w,
        cell_h,
        pad,
        spacing,
        step_x,
        step_y,
        grid_w,
        grid_h,
    }
}

pub(crate) fn step_workspace_in_group(current: i32, delta: i32, group: i32, shown: i32) -> i32 {
    let shown = shown.max(1);
    let base = group.max(0) * shown;
    let local = (current - 1 - base + delta).rem_euclid(shown);
    base + local + 1
}

/// Pure window delegate rectangle `(init_x, init_y, target_w, target_h)` matching
pub(crate) fn compute_overview_window_rect(
    win_at: (f64, f64),
    win_size: (f64, f64),
    win_ws: i32,
    mon_origin: (f64, f64),
    bar_position: &str,
    bar_reserved: f64,
    geom: &OverviewGridGeom,
) -> (f64, f64, f64, f64) {
    let target_w = ((win_size.0 * geom.scale).round())
        .min(geom.cell_w)
        .max(1.0);
    let target_h = ((win_size.1 * geom.scale).round())
        .min(geom.cell_h)
        .max(1.0);
    let mut base_x = win_at.0 - mon_origin.0;
    let mut base_y = win_at.1 - mon_origin.1;
    if bar_position == "left" {
        base_x -= bar_reserved;
    }
    if bar_position == "top" {
        base_y -= bar_reserved;
    }
    let scaled_x = (base_x * geom.scale).max(0.0).round();
    let scaled_y = (base_y * geom.scale).max(0.0).round();
    let clamped_x = scaled_x.min((geom.cell_w - target_w).max(0.0));
    let clamped_y = scaled_y.min((geom.cell_h - target_h).max(0.0));
    let col_index = (win_ws - 1).rem_euclid(geom.cols);
    let row_index = ((win_ws - 1).rem_euclid(geom.shown)) / geom.cols;
    let x_off = (geom.step_x * col_index as f64 + geom.pad / 2.0).round();
    let y_off = (geom.step_y * row_index as f64 + geom.pad / 2.0).round();
    (clamped_x + x_off, clamped_y + y_off, target_w, target_h)
}
