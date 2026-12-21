use super::{morph_content_margins, morph_target_geometry};
use crate::shell::config::NotchSurfaceConfig;

#[test]
fn compact_menus_use_reduced_vertical_margins_and_launcher_resolves_exact_size() {
    assert_eq!(morph_content_margins("tools"), (12, 8));
    assert_eq!(morph_content_margins("powermenu"), (12, 8));
    assert_eq!(morph_content_margins("dashboard"), (16, 16));
    assert_eq!(morph_content_margins("launcher"), (16, 16));

    let cfg = NotchSurfaceConfig::default();
    let (mx, my) = morph_content_margins("launcher");
    let (sw, sh, to) =
        morph_target_geometry(&cfg, f64::from(464 + mx * 2), f64::from(296 + my * 2));
    assert_eq!((sw, sh), (464 + 32, 296 + 32));
    assert!((to.1 - f64::from(296 + 32)).abs() < 1e-6);
}

#[test]
fn single_container_interpolates_small_to_large_and_large_to_small() {
    let small = (496.0, 328.0, 18.0);
    let large = (928.0, 400.0, 24.0);

    let mid_up = super::interpolate_morph_rect(small, large, 0.5, true);
    assert!(mid_up.0 > small.0 && mid_up.0 < large.0);
    assert!(mid_up.1 > small.1 && mid_up.1 < large.1);

    let end_up = super::interpolate_morph_rect(small, large, 1.0, true);
    assert!((end_up.0 - large.0).abs() < 1e-6);
    assert!((end_up.1 - large.1).abs() < 1e-6);

    let mid_down = super::interpolate_morph_rect(large, small, 0.5, false);
    assert!(mid_down.0 < large.0 && mid_down.0 > small.0);
    assert!(mid_down.1 < large.1 && mid_down.1 > small.1);

    let end_down = super::interpolate_morph_rect(large, small, 1.0, false);
    assert!((end_down.0 - small.0).abs() < 1e-6);
    assert!((end_down.1 - small.1).abs() < 1e-6);
}

#[test]
fn notif_pill_width_is_bounded_to_notch_compact_width_at_rest() {
    let rest_w = super::morph_notif_pill_width(false);
    let hover_w = super::morph_notif_pill_width(true);
    assert_eq!(rest_w, crate::surfaces::notch::notch_notif_width(false));
    assert!(rest_w < hover_w);
}

#[test]
fn morph_base_dashboard_launcher_notch_base_resolves_exact_target_sizes() {
    let cfg = NotchSurfaceConfig::default();
    let (dx, dy) = morph_content_margins("dashboard");
    let (dw, dh, d_to) = super::morph_target_geometry_for(
        &cfg,
        "dashboard",
        f64::from(896 + dx * 2),
        f64::from(368 + dy * 2),
        super::CLOSED_W,
    );
    let (lx, ly) = morph_content_margins("launcher");
    let (lw, lh, l_to) = super::morph_target_geometry_for(
        &cfg,
        "launcher",
        f64::from(464 + lx * 2),
        f64::from(296 + ly * 2),
        super::CLOSED_W,
    );
    assert!(dw > lw && dh > lh);
    assert_eq!((lw, lh), (464 + 32, 296 + 32));
    assert!(l_to.0 < d_to.0 && l_to.1 < d_to.1);

    let (bw, bh, b_to) = super::morph_target_geometry_for(
        &cfg,
        "default",
        super::CLOSED_W,
        f64::from(cfg.closed_height),
        super::CLOSED_W,
    );
    assert!(bw < dw && bh < dh);
    assert!((b_to.1 - f64::from(cfg.closed_height)).abs() < 1e-6);
}

#[test]
fn single_container_morph_has_no_second_host_window_and_computes_radii() {
    let top =
        super::compute_morph_radii(super::NotchTheme::Default, super::NotchPosition::Top, 24.0);
    assert_eq!(top.top_left, 0.0);
    assert_eq!(top.bottom_left, 24.0);
    let bot = super::compute_morph_radii(
        super::NotchTheme::Default,
        super::NotchPosition::Bottom,
        24.0,
    );
    assert_eq!(bot.top_left, 24.0);
    assert_eq!(bot.bottom_left, 0.0);
    let src = include_str!("../../../../src/surfaces/effects/morph.rs");
    let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
    assert!(!prod.contains("wiredos-notch-host"));
}

#[test]
fn direct_island_switch_never_bounces_through_notch_base() {
    for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let (slot_op, base_op) =
            super::morph_opacities(super::MorphTransitionKind::DirectSwitch, t);
        assert!((slot_op - 1.0).abs() < 1e-9);
        assert!(base_op.abs() < 1e-9);
    }
    let island_a = (496.0, 328.0, 18.0);
    let island_b = (928.0, 400.0, 24.0);
    let mid = super::interpolate_morph_rect(island_a, island_b, 0.5, true);
    assert!(mid.0 > island_a.0 && mid.0 < island_b.0);
    assert!(mid.1 > island_a.1 && mid.1 < island_b.1);
    assert!(mid.0 > super::CLOSED_W);
}

#[test]
fn progressive_morph_samples_multiple_intermediate_steps_and_never_stretches_base_pill() {
    let base = (340.0, 40.0, 20.0);
    let dash = (968.0, 376.0, 36.0);

    let mut prev_w = base.0;
    let mut prev_h = base.1;
    for step in 1..10 {
        let t = f64::from(step) / 10.0;
        let (w, h, _) = super::interpolate_morph_rect(base, dash, t, true);
        assert!(w > prev_w && w < dash.0, "step {step} w={w} prev={prev_w}");
        assert!(h > prev_h && h < dash.1, "step {step} h={h} prev={prev_h}");
        prev_w = w;
        prev_h = h;
    }

    let mut close_prev_w = dash.0;
    let mut close_prev_h = dash.1;
    for step in 1..10 {
        let t = f64::from(step) / 10.0;
        let (w, h, _) = super::interpolate_morph_rect(dash, base, t, false);
        assert!(
            w < close_prev_w && w > base.0,
            "close step {step} w={w} prev={close_prev_w}"
        );
        assert!(
            h < close_prev_h && h > base.1,
            "close step {step} h={h} prev={close_prev_h}"
        );
        close_prev_w = w;
        close_prev_h = h;
    }

    // Base notch pill width invariant: compact notch pill stays at 290/340,
    // never stretched to dashboard width (968).
    let pill_rest =
        crate::surfaces::notch::default_view_target_width(false, false, false, false, false, 16);
    assert!(f64::from(pill_rest) < dash.0 * 0.5);
}

#[test]
fn close_to_base_keeps_silhouette_opaque_while_shrinking_and_fades_content() {
    let (s0, b0) = super::morph_opacities(super::MorphTransitionKind::CloseToBase, 0.0);
    assert!((s0 - 1.0).abs() < 1e-9);
    assert!(b0.abs() < 1e-9);

    for step in 1..=7 {
        let t = f64::from(step) / 10.0;
        let (slot_op, base_op) = super::morph_opacities(super::MorphTransitionKind::CloseToBase, t);
        assert!(
            (slot_op - 1.0).abs() < 1e-9,
            "silhouette must remain opaque during shrink at t={t}: slot={slot_op}"
        );
        assert!(
            base_op.abs() < 1e-9,
            "base notch should stay hidden behind solid silhouette at t={t}: base={base_op}"
        );
    }

    // During the tail crossfade (t >= 0.72), base notch must already be at 1.0
    // underneath the fading black silhouette so visible brightness `(1-slot)*base`
    // rises monotonically with no dark flicker dip.
    let mut prev_vis = 0.0;
    for step in 0..=20 {
        let t = f64::from(step) / 20.0;
        let (slot_op, base_op) = super::morph_opacities(super::MorphTransitionKind::CloseToBase, t);
        let vis_pill = (1.0 - slot_op) * base_op;
        assert!(
            vis_pill + 1e-9 >= prev_vis,
            "pill visibility must be monotonic at t={t}: {vis_pill} < {prev_vis}"
        );
        if t >= 0.72 {
            assert!(
                (base_op - 1.0).abs() < 1e-9,
                "base notch must be 1.0 during tail fade at t={t}: base={base_op}"
            );
        }
        prev_vis = vis_pill;
    }

    let (s1, b1) = super::morph_opacities(super::MorphTransitionKind::CloseToBase, 1.0);
    assert!(s1.abs() < 1e-9);
    assert!((b1 - 1.0).abs() < 1e-9);

    let c0 = super::morph_content_opacity(super::MorphTransitionKind::CloseToBase, 0.0);
    let c_mid = super::morph_content_opacity(super::MorphTransitionKind::CloseToBase, 0.25);
    let c1 = super::morph_content_opacity(super::MorphTransitionKind::CloseToBase, 1.0);
    assert!((c0 - 1.0).abs() < 1e-9);
    assert!(c_mid < c0 && c_mid > 0.0);
    assert!(c1.abs() < 1e-9);

    let open_end = super::morph_content_opacity(super::MorphTransitionKind::OpenFromBase, 1.0);
    assert!((open_end - 1.0).abs() < 1e-9);
    let direct_mid = super::morph_content_opacity(super::MorphTransitionKind::DirectSwitch, 0.5);
    assert!((direct_mid - 1.0).abs() < 1e-9);
}
