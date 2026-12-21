//! Tests 1:1 de la geometría del overview (rejilla, escala/rotación,
//! rect de ventana y paso de workspace).
//!
//! Parte del paquete dividido desde `overview.rs` (1874L) en FASE 2b

use super::geom::{
    compute_overview_grid_geom, compute_overview_window_rect, step_workspace_in_group,
};

#[test]
fn grid_geom_matches_qml_1080p_with_top_bar_and_spacing() {
    let g = compute_overview_grid_geom(1920, 1080, 1.0, false, 2, 5, 0.16, 12.0, "top", 44.0);
    assert_eq!(g.rows, 2);
    assert_eq!(g.cols, 5);
    assert_eq!(g.cell_w, 307.0);
    assert_eq!(g.cell_h, 166.0);
    // 5 * (307 + 8) + 4 * 12 = 1575 + 48 = 1623
    assert_eq!(g.grid_w, 1623.0);
    // 2 * (166 + 8) + 1 * 12 = 348 + 12 = 360
    assert_eq!(g.grid_h, 360.0);
}

#[test]
fn grid_geom_applies_monitor_scale_and_vertical_rotation() {
    let hidpi = compute_overview_grid_geom(3840, 2160, 2.0, false, 2, 5, 0.16, 12.0, "top", 44.0);
    let lo = compute_overview_grid_geom(1920, 1080, 1.0, false, 2, 5, 0.16, 12.0, "top", 44.0);
    assert_eq!(hidpi, lo);

    let vert = compute_overview_grid_geom(1080, 1920, 1.0, true, 2, 5, 0.16, 12.0, "top", 44.0);
    assert_eq!(vert.rows, 5);
    assert_eq!(vert.cols, 2);
    assert!((vert.scale - 0.144).abs() < 1e-6);
}

#[test]
fn window_rect_subtracts_monitor_origin_and_clamps_inside_cell() {
    let g = compute_overview_grid_geom(1920, 1080, 1.0, false, 2, 5, 0.16, 12.0, "top", 44.0);
    // Monitor origin (0, 162), top bar reserved 44 -> window at (0, 206) sits at top of cell 1 (pad/2 = 4).
    let (x, y, w, h) = compute_overview_window_rect(
        (0.0, 206.0),
        (960.0, 500.0),
        1,
        (0.0, 162.0),
        "top",
        44.0,
        &g,
    );
    assert_eq!(x, 4.0);
    assert_eq!(y, 4.0);
    assert_eq!(w, 154.0);
    assert_eq!(h, 80.0);
}

#[test]
fn step_workspace_in_group_wraps_within_horizontal_and_vertical_monitors() {
    // Horizontal monitor (group 0: 1..=10, cols 5)
    assert_eq!(step_workspace_in_group(1, 1, 0, 10), 2);
    assert_eq!(step_workspace_in_group(1, -1, 0, 10), 10);
    assert_eq!(step_workspace_in_group(1, 5, 0, 10), 6);
    assert_eq!(step_workspace_in_group(6, -5, 0, 10), 1);

    // Vertical monitor (group 1: 11..=20, cols 2)
    assert_eq!(step_workspace_in_group(11, 1, 1, 10), 12);
    assert_eq!(step_workspace_in_group(11, -1, 1, 10), 20);
    assert_eq!(step_workspace_in_group(11, 2, 1, 10), 13);
    assert_eq!(step_workspace_in_group(11, -2, 1, 10), 19);
}
