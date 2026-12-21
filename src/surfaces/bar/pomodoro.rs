//! (lógica pura: reanudación, etiqueta play, disparo de alarma).

use super::*;

pub(crate) fn pomodoro_is_resuming(
    is_running: bool,
    alarm_active: bool,
    time_left: u32,
    is_work_session: bool,
    cfg: &crate::shell::config::PomodoroConfig,
) -> bool {
    let target = if is_work_session {
        cfg.work_time
    } else {
        cfg.rest_time
    };
    !is_running && !alarm_active && time_left > 0 && time_left < target
}

pub(crate) fn pomodoro_play_button_label(
    is_running: bool,
    alarm_active: bool,
    is_work_session: bool,
    is_resuming: bool,
) -> String {
    if alarm_active {
        i18n::t("pomodoro.stop_alarm")
    } else if is_running {
        i18n::t("pomodoro.pause")
    } else if is_resuming {
        i18n::t("pomodoro.resume")
    } else if is_work_session {
        i18n::t("pomodoro.start_work")
    } else {
        i18n::t("pomodoro.start_rest")
    }
}

pub(crate) fn pomodoro_should_play_alarm(
    is_work_session: bool,
    sync_spotify: bool,
    has_spotify: bool,
) -> bool {
    is_work_session || !(sync_spotify && has_spotify)
}
