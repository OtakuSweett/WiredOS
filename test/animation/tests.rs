use super::{AnimTrack, EasingCurve, Motion, set_ai_mode};

#[test]
fn anim_track_interpolates_out_quart_and_snaps_when_zero_duration() {
    assert!((Motion::ease_out_quart(0.0) - 0.0).abs() < f64::EPSILON);
    assert!((Motion::ease_out_quart(0.5) - 0.9375).abs() < 1e-9);
    assert!((Motion::ease_out_quart(1.0) - 1.0).abs() < f64::EPSILON);

    let mut track = AnimTrack::new(0.0, EasingCurve::OutQuart);
    assert!(track.set_target(1.0, 200, 1_000));
    assert!(track.advance(101_000));
    assert!((track.current - 0.9375).abs() < 1e-9);
    assert!(!track.advance(201_000));
    assert!((track.current - 1.0).abs() < f64::EPSILON);

    assert!(!track.set_target(0.25, 0, 300_000));
    assert!((track.current - 0.25).abs() < f64::EPSILON);
}

#[test]
fn ai_mode_zeroes_motion_duration_while_active() {
    // B4.3 (task 20): el modo rendimiento IA pone a cero las duraciones
    // de animación del shell (mismo mecanismo que game mode). Se restaura
    // la bandera al final para no contaminar otros tests.
    set_ai_mode(true);
    assert_eq!(Motion::load().duration_ms, 0);
    set_ai_mode(false);
}
