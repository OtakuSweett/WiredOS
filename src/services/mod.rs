//! cambios de comportamiento. La API externa se reexporta ídem (consumidores
//! verificados consumidor a consumidor con grep de `services::`).

mod focus_grab;
mod mpris;
mod mpris_async;
mod mpris_service;
mod suspend;
mod weather;

#[cfg(test)]
#[path = "../../test/services/tests.rs"]
mod tests;
pub use focus_grab::{FocusGrab, has_active_focus_grab};
pub use mpris::{MprisPlayerInfo, MprisService, MprisTrack};
#[cfg(test)]
pub use mpris_async::parse_mpris_micros;
pub use suspend::{suspend_prepare, suspend_wake};
pub use weather::{
    request_weather_update_if_needed, start_weather_service, weather_set_debug_code,
    weather_set_debug_hour, weather_toggle_debug_mode,
};
