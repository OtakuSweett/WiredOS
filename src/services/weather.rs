//! Servicio del tiempo: runtime con hilo de fetch, callbacks débiles de
//! actualización, listener de suspend y modo depuración (hora/código).
//!
//! 1110-1377.

use super::suspend::{SuspendEvent, is_suspending, subscribe_suspend_events};
use std::time::Duration;

type WeatherUpdateCb = std::rc::Weak<dyn Fn(&crate::shared::weather::WeatherServiceState)>;

struct WeatherRuntime {
    state: crate::shared::weather::WeatherServiceState,
    on_update: WeatherUpdateCb,
    retry_gen: u64,
    wake_gen: u64,
    last_location: String,
    last_unit: String,
    _suspend_listener: Option<std::rc::Rc<dyn Fn(SuspendEvent)>>,
}

std::thread_local! {
    static WEATHER_RUNTIME: std::cell::RefCell<Option<std::rc::Rc<std::cell::RefCell<WeatherRuntime>>>> =
        const { std::cell::RefCell::new(None) };
}

fn local_hour_now() -> f64 {
    use chrono::Timelike;
    let now = chrono::Local::now();
    f64::from(now.hour()) + f64::from(now.minute()) / 60.0
}

fn weather_fetch_with_rt(rt: &std::rc::Rc<std::cell::RefCell<WeatherRuntime>>) {
    let (token, location, unit) = {
        let mut r = rt.borrow_mut();
        let token = r.state.next_request_token();
        r.state.is_loading = true;
        r.state.has_failed = false;
        let loc = crate::shell::config::WiredConfig::qml_module_string("weather", "location", "");
        let unit = crate::shell::config::WiredConfig::qml_module_string("weather", "unit", "C");
        r.last_location = loc.clone();
        r.last_unit = unit.clone();
        (token, loc.trim().to_string(), unit)
    };
    let rt_weak = std::rc::Rc::downgrade(rt);
    crate::shell::backend::async_call(
        "weather.get",
        serde_json::json!({ "location": location }),
        move |res| {
            let Some(rt) = rt_weak.upgrade() else {
                return;
            };
            let hour = local_hour_now();
            let (cb_opt, should_retry) = {
                let mut r = rt.borrow_mut();
                let payload_opt = res.ok();
                let Some((_ok, retry)) =
                    r.state
                        .apply_response(token, payload_opt.as_ref(), &unit, hour, &|key| {
                            crate::shell::i18n::t(key)
                        })
                else {
                    return;
                };
                if retry {
                    r.retry_gen = r.retry_gen.wrapping_add(1);
                }
                (r.on_update.upgrade(), retry.then_some(r.retry_gen))
            };
            if let Some(cb) = cb_opt {
                cb(&rt.borrow().state);
            }
            if let Some(retry_gen) = should_retry {
                let rt_retry = std::rc::Rc::downgrade(&rt);
                gtk4::glib::timeout_add_local_once(
                    Duration::from_millis(crate::shared::weather::RETRY_INTERVAL_MS),
                    move || {
                        let Some(rt) = rt_retry.upgrade() else {
                            return;
                        };
                        if rt.borrow().retry_gen == retry_gen && !is_suspending() {
                            weather_fetch_with_rt(&rt);
                        }
                    },
                );
            }
        },
    );
}

pub fn start_weather_service(
    on_update: &std::rc::Rc<dyn Fn(&crate::shared::weather::WeatherServiceState)>,
) {
    let mut init_state = crate::shared::weather::WeatherServiceState::default();
    init_state.calculate_sun_position_at(local_hour_now());
    let rt = std::rc::Rc::new(std::cell::RefCell::new(WeatherRuntime {
        state: init_state,
        on_update: std::rc::Rc::downgrade(on_update),
        retry_gen: 0,
        wake_gen: 0,
        last_location: crate::shell::config::WiredConfig::qml_module_string(
            "weather", "location", "",
        ),
        last_unit: crate::shell::config::WiredConfig::qml_module_string("weather", "unit", "C"),
        _suspend_listener: None,
    }));

    let rt_sub = std::rc::Rc::downgrade(&rt);
    let listener: std::rc::Rc<dyn Fn(SuspendEvent)> = std::rc::Rc::new(move |ev| {
        let Some(rt) = rt_sub.upgrade() else {
            return;
        };
        match ev {
            SuspendEvent::PreparingForSleep => {
                let mut r = rt.borrow_mut();
                r.state.invalidate_requests();
                r.retry_gen = r.retry_gen.wrapping_add(1);
                r.wake_gen = r.wake_gen.wrapping_add(1);
            }
            SuspendEvent::WakingUp => {
                let wake_gen = {
                    let mut r = rt.borrow_mut();
                    r.wake_gen = r.wake_gen.wrapping_add(1);
                    r.wake_gen
                };
                let rt_wake = std::rc::Rc::downgrade(&rt);
                gtk4::glib::timeout_add_local_once(
                    Duration::from_millis(crate::shared::weather::WAKE_REFRESH_DELAY_MS),
                    move || {
                        let Some(rt) = rt_wake.upgrade() else {
                            return;
                        };
                        if rt.borrow().wake_gen == wake_gen && !is_suspending() {
                            weather_fetch_with_rt(&rt);
                        }
                    },
                );
            }
        }
    });
    subscribe_suspend_events(&listener);
    rt.borrow_mut()._suspend_listener = Some(listener);
    WEATHER_RUNTIME.with(|slot| *slot.borrow_mut() = Some(std::rc::Rc::clone(&rt)));

    let rt_refresh = std::rc::Rc::downgrade(&rt);
    gtk4::glib::timeout_add_local(
        Duration::from_millis(crate::shared::weather::REFRESH_INTERVAL_MS),
        move || {
            let Some(rt) = rt_refresh.upgrade() else {
                return gtk4::glib::ControlFlow::Break;
            };
            if !is_suspending() {
                weather_fetch_with_rt(&rt);
            }
            gtk4::glib::ControlFlow::Continue
        },
    );

    let rt_sun = std::rc::Rc::downgrade(&rt);
    gtk4::glib::timeout_add_local(
        Duration::from_millis(crate::shared::weather::SUN_POSITION_INTERVAL_MS),
        move || {
            let Some(rt) = rt_sun.upgrade() else {
                return gtk4::glib::ControlFlow::Break;
            };
            if is_suspending() {
                return gtk4::glib::ControlFlow::Continue;
            }
            let loc =
                crate::shell::config::WiredConfig::qml_module_string("weather", "location", "");
            let unit = crate::shell::config::WiredConfig::qml_module_string("weather", "unit", "C");
            let config_changed = {
                let r = rt.borrow();
                r.last_location != loc || r.last_unit != unit
            };
            if config_changed {
                weather_fetch_with_rt(&rt);
            } else {
                let cb_opt = {
                    let mut r = rt.borrow_mut();
                    r.state.calculate_sun_position_at(local_hour_now());
                    r.on_update.upgrade()
                };
                if let Some(cb) = cb_opt {
                    cb(&rt.borrow().state);
                }
            }
            gtk4::glib::ControlFlow::Continue
        },
    );
}

pub fn request_weather_update_if_needed() {
    WEATHER_RUNTIME.with(|slot| {
        if let Some(rt) = slot.borrow().as_ref().cloned() {
            let needs_fetch = {
                let r = rt.borrow();
                let loc =
                    crate::shell::config::WiredConfig::qml_module_string("weather", "location", "");
                let unit =
                    crate::shell::config::WiredConfig::qml_module_string("weather", "unit", "C");
                (!r.state.data_available && !r.state.is_loading)
                    || r.last_location != loc
                    || r.last_unit != unit
            };
            if needs_fetch {
                weather_fetch_with_rt(&rt);
            }
        }
    });
}

// `debugHour` / `debugWeatherCode`) ────────────────────────────────────────
//
// debug slider/grid set `debugHour`/`debugWeatherCode`. Mutating the runtime
// state + notifying `on_update` propagates the effective values to every

pub fn weather_toggle_debug_mode() {
    WEATHER_RUNTIME.with(|slot| {
        let Some(rt) = slot.borrow().as_ref().cloned() else {
            return;
        };
        let cb = {
            let mut r = rt.borrow_mut();
            r.state.debug_mode = !r.state.debug_mode;
            r.on_update.upgrade()
        };
        if let Some(cb) = cb {
            cb(&rt.borrow().state);
        }
    });
}

pub fn weather_set_debug_hour(hour: f64) {
    WEATHER_RUNTIME.with(|slot| {
        let Some(rt) = slot.borrow().as_ref().cloned() else {
            return;
        };
        let cb = {
            let mut r = rt.borrow_mut();
            r.state.debug_hour = hour;
            r.on_update.upgrade()
        };
        if let Some(cb) = cb {
            cb(&rt.borrow().state);
        }
    });
}

/// Weather code picked from the debug grid (drives the effective symbol,
/// effect and intensity through `effective_weather_code`).
pub fn weather_set_debug_code(code: i32) {
    WEATHER_RUNTIME.with(|slot| {
        let Some(rt) = slot.borrow().as_ref().cloned() else {
            return;
        };
        let cb = {
            let mut r = rt.borrow_mut();
            r.state.debug_weather_code = code;
            r.on_update.upgrade()
        };
        if let Some(cb) = cb {
            cb(&rt.borrow().state);
        }
    });
}
