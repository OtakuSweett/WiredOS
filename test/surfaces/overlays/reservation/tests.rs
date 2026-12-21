use super::*;

#[test]
fn reservation_namespaces_match_qml_literal() {
    assert_eq!(ReservationSide::Top.namespace(), "wiredos:reservation:top");
    assert_eq!(
        ReservationSide::Bottom.namespace(),
        "wiredos:reservation:bottom"
    );
    assert_eq!(
        ReservationSide::Left.namespace(),
        "wiredos:reservation:left"
    );
    assert_eq!(
        ReservationSide::Right.namespace(),
        "wiredos:reservation:right"
    );
}

#[test]
fn reservation_zones_match_qml_formulas_1_to_1() {
    let not_ready = ReservationInputs {
        bar_ready: false,
        bar_enabled: true,
        bar_pinned: true,
        bar_size: 44,
        bar_outer_margin: 4,
        dock_enabled: true,
        dock_pinned: true,
        dock_height: 48,
        frame_enabled: true,
        frame_thickness: 6,
        ..Default::default()
    };
    assert_eq!(
        compute_reservation_zones(&not_ready),
        ReservationZones::default()
    );

    // Top bar + containBar + frame + bottom dock
    let contained_top_with_bottom_dock = ReservationInputs {
        bar_ready: true,
        bar_enabled: true,
        bar_position: ReservationSide::Top,
        bar_pinned: true,
        bar_size: 44,
        bar_outer_margin: 0,
        contain_bar: true,
        dock_enabled: true,
        dock_position: ReservationSide::Bottom,
        dock_pinned: true,
        dock_height: 48,
        frame_enabled: true,
        frame_thickness: 6,
    };
    assert_eq!(
        compute_reservation_zones(&contained_top_with_bottom_dock),
        ReservationZones {
            top: 6 + 44 + 8 + 6, // frame(6) + bar(44) + breathing(8) + containBar extra frame(6) = 64
            bottom: 6 + 48,      // frame(6) + dock(48) = 54
            left: 6,
            right: 6,
        }
    );

    // Bottom bar does NOT add +8 breathing space and can share edge with bottom dock
    let bottom_bar_and_dock = ReservationInputs {
        bar_ready: true,
        bar_enabled: true,
        bar_position: ReservationSide::Bottom,
        bar_pinned: true,
        bar_size: 44,
        bar_outer_margin: 4,
        contain_bar: false,
        dock_enabled: true,
        dock_position: ReservationSide::Bottom,
        dock_pinned: true,
        dock_height: 52,
        frame_enabled: false,
        frame_thickness: 6,
    };
    assert_eq!(
        compute_reservation_zones(&bottom_bar_and_dock),
        ReservationZones {
            top: 0,
            bottom: 44 + 4 + 52,
            left: 0,
            right: 0,
        }
    );
}

#[test]
fn zones_never_depend_on_fullscreen_state() {
    // Workspace switches and fullscreen/maximize transitions must not move
    // the exclusive zones: `ReservationInputs` carries no fullscreen field,
    // so identical inputs always yield identical zones (the chrome sits on
    // Layer::Top and Hyprland ignores zones only for real mode-2 clients).
    let inputs = ReservationInputs {
        bar_ready: true,
        bar_enabled: true,
        bar_position: ReservationSide::Top,
        bar_pinned: true,
        bar_size: 44,
        bar_outer_margin: 0,
        contain_bar: true,
        dock_enabled: true,
        dock_position: ReservationSide::Bottom,
        dock_pinned: true,
        dock_height: 56,
        frame_enabled: true,
        frame_thickness: 28,
    };
    let first = compute_reservation_zones(&inputs);
    for _ in 0..3 {
        let again = compute_reservation_zones(&inputs);
        assert_eq!(first.top, again.top);
        assert_eq!(first.bottom, again.bottom);
        assert_eq!(first.left, again.left);
        assert_eq!(first.right, again.right);
    }
    assert!(first.top > 0 && first.bottom > 0);
}
