use pulse::callbacks::ListResult;
use pulse::context::subscribe::{Facility, InterestMaskSet};
use pulse::context::{Context, FlagSet, State};
use pulse::mainloop::standard::{IterateResult, Mainloop};
use pulse::volume::{ChannelVolumes, Volume};
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::rc::Rc;

const I2C_SLAVE_IOCTL: libc::c_ulong = 0x0703;
const DDC_I2C_ADDR: u16 = 0x37;
const EDID_I2C_ADDR: u16 = 0x50;
const DDC_VCP_LUMINANCE: u8 = 0x10;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DdcMonitorInfo {
    pub bus_num: String,
    pub model: String,
    pub connectors: Vec<String>,
}

pub const MAX_VOLUME_JUMP_PCT: u16 = 15;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub nickname: String,
    pub friendly_name: String,
    pub volume: u16,
    pub muted: bool,
    pub channels: u8,
    pub is_sink: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AudioAppNodeInfo {
    pub index: u32,
    pub name: String,
    pub application_name: String,
    pub display_name: String,
    pub volume: u16,
    pub muted: bool,
    pub channels: u8,
    pub is_sink: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeProtectionOutcome {
    pub target_pct: u16,
    pub triggered: bool,
    pub reason: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioWatchEvent {
    Volume { volume: u16, muted: bool },
    MicVolume { volume: u16, muted: bool },
    Nodes,
}

pub struct HardwareManager;

impl HardwareManager {
    pub fn get_audio_state() -> std::io::Result<(u16, bool)> {
        let (volume, muted, _) = Self::audio_device(false)?;
        Ok((volume, muted))
    }

    pub fn get_audio_source_state() -> std::io::Result<(u16, bool)> {
        let (volume, muted, _) = Self::audio_device(true)?;
        Ok((volume, muted))
    }

    // Audio / Volume Control (PulseAudio protocol, including PipeWire-Pulse)

    /// (`"increment"`/`"decrement"` `<10% -> 1%`, `>=10% -> 2%` capped `[0, 100]`),
    /// and persisted `+15` pt ear-protection limit on sink increases.
    pub fn set_volume_protected(
        action: &str,
        step_pct: Option<i32>,
        source: bool,
        protection_enabled: bool,
    ) -> std::io::Result<(u16, bool, bool, Option<&'static str>)> {
        let step = step_pct.unwrap_or(5).unsigned_abs().min(200) as i32;
        let (current, muted, channels) = Self::audio_device(source)?;
        if matches!(action, "mute" | "toggle-mute" | "mute-on" | "mute-off") {
            let next_mute = match action {
                "mute" | "toggle-mute" => !muted,
                "mute-on" => true,
                _ => false,
            };
            Self::set_audio_mute(source, next_mute)?;
            return Ok((current, next_mute, false, None));
        }
        let raw_target = match action {
            "increment" => adaptive_volume_step(current, true),
            "decrement" => adaptive_volume_step(current, false),
            _ => volume_target(current, action, step)?,
        };
        let outcome = if source {
            VolumeProtectionOutcome {
                target_pct: raw_target.min(200),
                triggered: false,
                reason: None,
            }
        } else {
            protected_volume_target(current, raw_target, protection_enabled)
        };
        Self::set_audio_volume(source, outcome.target_pct, channels)?;
        Ok((outcome.target_pct, muted, outcome.triggered, outcome.reason))
    }

    pub fn list_audio_devices(is_sink: bool) -> io::Result<Vec<AudioDeviceInfo>> {
        let (mut mainloop, context) = Self::pulse_context()?;
        let defaults = Rc::new(RefCell::new(None));
        let defaults_cb = Rc::clone(&defaults);
        let _op_def = context.introspect().get_server_info(move |info| {
            *defaults_cb.borrow_mut() = Some((
                info.default_sink_name.as_deref().unwrap_or("").to_owned(),
                info.default_source_name.as_deref().unwrap_or("").to_owned(),
            ));
        });
        Self::pulse_wait(&mut mainloop, &context, || defaults.borrow().is_some())?;
        let (default_sink, default_source) = defaults.borrow_mut().take().unwrap_or_default();

        let devices = Rc::new(RefCell::new(Vec::new()));
        let done = Rc::new(Cell::new(false));
        let devs_cb = Rc::clone(&devices);
        let done_cb = Rc::clone(&done);
        if is_sink {
            let _op = context
                .introspect()
                .get_sink_info_list(move |res| match res {
                    ListResult::Item(info) => {
                        let name = info.name.as_deref().unwrap_or("").to_owned();
                        let description = info.description.as_deref().unwrap_or("").to_owned();
                        let nickname = info.proplist.get_str("device.nick").unwrap_or_default();
                        let friendly_name = friendly_device_name(&nickname, &description);
                        let raw = info.volume.get().first().map(|v| v.0).unwrap_or(0);
                        devs_cb.borrow_mut().push(AudioDeviceInfo {
                            index: info.index,
                            is_default: name == default_sink,
                            name,
                            description,
                            nickname,
                            friendly_name,
                            volume: pulse_percent(raw),
                            muted: info.mute,
                            channels: info.volume.get().len().max(1) as u8,
                            is_sink: true,
                        });
                    }
                    ListResult::End | ListResult::Error => done_cb.set(true),
                });
            Self::pulse_wait(&mut mainloop, &context, || done.get())?;
        } else {
            let _op = context
                .introspect()
                .get_source_info_list(move |res| match res {
                    ListResult::Item(info) => {
                        if info.monitor_of_sink.is_some() {
                            return;
                        }
                        let name = info.name.as_deref().unwrap_or("").to_owned();
                        let description = info.description.as_deref().unwrap_or("").to_owned();
                        let nickname = info.proplist.get_str("device.nick").unwrap_or_default();
                        let friendly_name = friendly_device_name(&nickname, &description);
                        let raw = info.volume.get().first().map(|v| v.0).unwrap_or(0);
                        devs_cb.borrow_mut().push(AudioDeviceInfo {
                            index: info.index,
                            is_default: name == default_source,
                            name,
                            description,
                            nickname,
                            friendly_name,
                            volume: pulse_percent(raw),
                            muted: info.mute,
                            channels: info.volume.get().len().max(1) as u8,
                            is_sink: false,
                        });
                    }
                    ListResult::End | ListResult::Error => done_cb.set(true),
                });
            Self::pulse_wait(&mut mainloop, &context, || done.get())?;
        }
        let result = std::mem::take(&mut *devices.borrow_mut());
        Ok(result)
    }

    pub fn list_audio_app_nodes(is_sink: bool) -> io::Result<Vec<AudioAppNodeInfo>> {
        let (mut mainloop, context) = Self::pulse_context()?;
        let nodes = Rc::new(RefCell::new(Vec::new()));
        let done = Rc::new(Cell::new(false));
        let nodes_cb = Rc::clone(&nodes);
        let done_cb = Rc::clone(&done);
        if is_sink {
            let _op = context
                .introspect()
                .get_sink_input_info_list(move |res| match res {
                    ListResult::Item(info) => {
                        let name = info.name.as_deref().unwrap_or("").to_owned();
                        let app_name = info
                            .proplist
                            .get_str("application.name")
                            .unwrap_or_default();
                        let desc = info.proplist.get_str("media.name").unwrap_or_default();
                        let display_name = app_node_display_name(&app_name, &desc, &name);
                        let raw = info.volume.get().first().map(|v| v.0).unwrap_or(0);
                        nodes_cb.borrow_mut().push(AudioAppNodeInfo {
                            index: info.index,
                            name,
                            application_name: app_name,
                            display_name,
                            volume: pulse_percent(raw),
                            muted: info.mute,
                            channels: info.volume.get().len().max(1) as u8,
                            is_sink: true,
                        });
                    }
                    ListResult::End | ListResult::Error => done_cb.set(true),
                });
            Self::pulse_wait(&mut mainloop, &context, || done.get())?;
        } else {
            let _op = context
                .introspect()
                .get_source_output_info_list(move |res| match res {
                    ListResult::Item(info) => {
                        let name = info.name.as_deref().unwrap_or("").to_owned();
                        let app_name = info
                            .proplist
                            .get_str("application.name")
                            .unwrap_or_default();
                        let desc = info.proplist.get_str("media.name").unwrap_or_default();
                        let display_name = app_node_display_name(&app_name, &desc, &name);
                        let raw = info.volume.get().first().map(|v| v.0).unwrap_or(0);
                        nodes_cb.borrow_mut().push(AudioAppNodeInfo {
                            index: info.index,
                            name,
                            application_name: app_name,
                            display_name,
                            volume: pulse_percent(raw),
                            muted: info.mute,
                            channels: info.volume.get().len().max(1) as u8,
                            is_sink: false,
                        });
                    }
                    ListResult::End | ListResult::Error => done_cb.set(true),
                });
            Self::pulse_wait(&mut mainloop, &context, || done.get())?;
        }
        let result = std::mem::take(&mut *nodes.borrow_mut());
        Ok(result)
    }

    pub fn set_default_audio_device(is_sink: bool, name: &str) -> io::Result<()> {
        if name.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "audio device name must not be empty",
            ));
        }
        let (mut mainloop, mut context) = Self::pulse_context()?;
        let completed = Rc::new(Cell::new(None));
        let done_cb = Rc::clone(&completed);
        let _op = if is_sink {
            context.set_default_sink(name, move |ok| done_cb.set(Some(ok)))
        } else {
            context.set_default_source(name, move |ok| done_cb.set(Some(ok)))
        };
        Self::pulse_wait(&mut mainloop, &context, || completed.get().is_some())?;
        if completed.get() == Some(true) {
            Ok(())
        } else {
            Err(io::Error::other("failed to switch default audio device"))
        }
    }

    pub fn set_audio_node_volume_or_mute(
        is_sink: bool,
        index: u32,
        action: &str,
        step_pct: Option<i32>,
        protection_enabled: bool,
    ) -> io::Result<(u16, bool, bool, Option<&'static str>)> {
        let (mut mainloop, context) = Self::pulse_context()?;
        let info_cell = Rc::new(Cell::new(None));
        let info_cb = Rc::clone(&info_cell);
        if is_sink {
            let _op = context.introspect().get_sink_input_info(index, move |res| {
                if let ListResult::Item(info) = res {
                    let raw = info.volume.get().first().map(|v| v.0).unwrap_or(0);
                    info_cb.set(Some((
                        pulse_percent(raw),
                        info.mute,
                        info.volume.get().len().max(1) as u8,
                    )));
                }
            });
        } else {
            let _op = context
                .introspect()
                .get_source_output_info(index, move |res| {
                    if let ListResult::Item(info) = res {
                        let raw = info.volume.get().first().map(|v| v.0).unwrap_or(0);
                        info_cb.set(Some((
                            pulse_percent(raw),
                            info.mute,
                            info.volume.get().len().max(1) as u8,
                        )));
                    }
                });
        }
        Self::pulse_wait(&mut mainloop, &context, || info_cell.get().is_some())?;
        let (current, muted, channels) = info_cell
            .get()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "audio stream not found"))?;

        if matches!(action, "mute" | "toggle-mute" | "mute-on" | "mute-off") {
            let next_mute = match action {
                "mute" | "toggle-mute" => !muted,
                "mute-on" => true,
                _ => false,
            };
            let done = Rc::new(Cell::new(None));
            let done_cb = Rc::clone(&done);
            let cb = Box::new(move |ok| done_cb.set(Some(ok)));
            let _op = if is_sink {
                context
                    .introspect()
                    .set_sink_input_mute(index, next_mute, Some(cb))
            } else {
                context
                    .introspect()
                    .set_source_output_mute(index, next_mute, Some(cb))
            };
            Self::pulse_wait(&mut mainloop, &context, || done.get().is_some())?;
            if done.get() == Some(true) {
                return Ok((current, next_mute, false, None));
            }
            return Err(io::Error::other("stream mute update failed"));
        }

        let step = step_pct.unwrap_or(5).unsigned_abs().min(200) as i32;
        let raw_target = match action {
            "increment" => adaptive_volume_step(current, true),
            "decrement" => adaptive_volume_step(current, false),
            _ => volume_target(current, action, step)?,
        };
        let outcome = protected_volume_target(current, raw_target, protection_enabled);
        let raw = (Volume::NORMAL.0 as u64 * outcome.target_pct as u64 / 100) as u32;
        let mut volume = ChannelVolumes::default();
        volume.set(channels, Volume(raw));

        let done = Rc::new(Cell::new(None));
        let done_cb = Rc::clone(&done);
        let cb = Box::new(move |ok| done_cb.set(Some(ok)));
        let _op = if is_sink {
            context
                .introspect()
                .set_sink_input_volume(index, &volume, Some(cb))
        } else {
            context
                .introspect()
                .set_source_output_volume(index, &volume, Some(cb))
        };
        Self::pulse_wait(&mut mainloop, &context, || done.get().is_some())?;
        if done.get() == Some(true) {
            Ok((outcome.target_pct, muted, outcome.triggered, outcome.reason))
        } else {
            Err(io::Error::other("stream volume update failed"))
        }
    }

    /// so default sink/source volume & mute transitions drive OSD + daemon subscribers in real time.
    pub fn spawn_audio_watcher<F>(on_event: F)
    where
        F: Fn(AudioWatchEvent) + Send + Sync + 'static,
    {
        std::thread::spawn(move || {
            let mut last_sink = Self::get_audio_state().ok();
            let mut last_source = Self::get_audio_source_state().ok();
            loop {
                let Ok((mut mainloop, mut context)) = Self::pulse_context() else {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    continue;
                };
                let dirty_sink = Rc::new(Cell::new(false));
                let dirty_source = Rc::new(Cell::new(false));
                let dirty_nodes = Rc::new(Cell::new(false));
                {
                    let ds = Rc::clone(&dirty_sink);
                    let dm = Rc::clone(&dirty_source);
                    let dn = Rc::clone(&dirty_nodes);
                    context.set_subscribe_callback(Some(Box::new(
                        move |fac, _op, _idx| match fac {
                            Some(Facility::Sink) => {
                                ds.set(true);
                                dn.set(true);
                            }
                            Some(Facility::Source) => {
                                dm.set(true);
                                dn.set(true);
                            }
                            Some(Facility::Server) => {
                                ds.set(true);
                                dm.set(true);
                                dn.set(true);
                            }
                            Some(Facility::SinkInput) | Some(Facility::SourceOutput) => {
                                dn.set(true);
                            }
                            _ => {}
                        },
                    )));
                }
                context.subscribe(
                    InterestMaskSet::SINK
                        | InterestMaskSet::SOURCE
                        | InterestMaskSet::SINK_INPUT
                        | InterestMaskSet::SOURCE_OUTPUT
                        | InterestMaskSet::SERVER,
                    |_| {},
                );

                loop {
                    match mainloop.iterate(true) {
                        IterateResult::Success(_)
                            if !matches!(
                                context.get_state(),
                                State::Failed | State::Terminated
                            ) =>
                        {
                            if dirty_sink.replace(false)
                                && let Ok(cur) = Self::get_audio_state()
                                && last_sink != Some(cur)
                            {
                                last_sink = Some(cur);
                                on_event(AudioWatchEvent::Volume {
                                    volume: cur.0,
                                    muted: cur.1,
                                });
                            }
                            if dirty_source.replace(false)
                                && let Ok(cur) = Self::get_audio_source_state()
                                && last_source != Some(cur)
                            {
                                last_source = Some(cur);
                                on_event(AudioWatchEvent::MicVolume {
                                    volume: cur.0,
                                    muted: cur.1,
                                });
                            }
                            if dirty_nodes.replace(false) {
                                on_event(AudioWatchEvent::Nodes);
                            }
                        }
                        _ => break,
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });
    }

    fn audio_device(source: bool) -> io::Result<(u16, bool, u8)> {
        let (mut mainloop, context) = Self::pulse_context()?;
        let defaults = Rc::new(RefCell::new(None));
        let defaults_cb = Rc::clone(&defaults);
        let _operation = context.introspect().get_server_info(move |info| {
            *defaults_cb.borrow_mut() = Some((
                info.default_sink_name.as_deref().unwrap_or("").to_owned(),
                info.default_source_name.as_deref().unwrap_or("").to_owned(),
            ));
        });
        Self::pulse_wait(&mut mainloop, &context, || defaults.borrow().is_some())?;
        let (sink, input) = defaults
            .borrow_mut()
            .take()
            .ok_or_else(|| io::Error::other("PulseAudio returned no defaults"))?;
        let name = if source { input } else { sink };
        if name.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no default audio device",
            ));
        }
        let result = Rc::new(Cell::new(None));
        if source {
            let result_cb = Rc::clone(&result);
            let _operation = context
                .introspect()
                .get_source_info_by_name(&name, move |item| match item {
                    ListResult::Item(info) => result_cb.set(Some((
                        info.volume.get().first().map(|v| v.0).unwrap_or(0),
                        info.mute,
                        info.volume.get().len() as u8,
                    ))),
                    ListResult::End | ListResult::Error => {}
                });
            Self::pulse_wait(&mut mainloop, &context, || result.get().is_some())?;
        } else {
            let result_cb = Rc::clone(&result);
            let _operation = context
                .introspect()
                .get_sink_info_by_name(&name, move |item| match item {
                    ListResult::Item(info) => result_cb.set(Some((
                        info.volume.get().first().map(|v| v.0).unwrap_or(0),
                        info.mute,
                        info.volume.get().len() as u8,
                    ))),
                    ListResult::End | ListResult::Error => {}
                });
            Self::pulse_wait(&mut mainloop, &context, || result.get().is_some())?;
        }
        let (raw, muted, channels) = result
            .get()
            .ok_or_else(|| io::Error::other("audio device query failed"))?;
        let pct = pulse_percent(raw);
        Ok((pct, muted, channels.max(1)))
    }

    fn set_audio_volume(source: bool, pct: u16, channels: u8) -> io::Result<()> {
        let (mut mainloop, context) = Self::pulse_context()?;
        let defaults = Rc::new(RefCell::new(None));
        let defaults_cb = Rc::clone(&defaults);
        let _operation = context.introspect().get_server_info(move |info| {
            *defaults_cb.borrow_mut() = Some(
                if source {
                    info.default_source_name.as_deref()
                } else {
                    info.default_sink_name.as_deref()
                }
                .unwrap_or("")
                .to_owned(),
            );
        });
        Self::pulse_wait(&mut mainloop, &context, || defaults.borrow().is_some())?;
        let name = defaults
            .borrow_mut()
            .take()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no default audio device"))?;
        let raw = (Volume::NORMAL.0 as u64 * pct as u64 / 100) as u32;
        let mut volume = ChannelVolumes::default();
        volume.set(channels, Volume(raw));
        let completed = Rc::new(Cell::new(None));
        let completed_cb = Rc::clone(&completed);
        let callback = Box::new(move |ok| completed_cb.set(Some(ok)));
        let _operation = if source {
            context
                .introspect()
                .set_source_volume_by_name(&name, &volume, Some(callback))
        } else {
            context
                .introspect()
                .set_sink_volume_by_name(&name, &volume, Some(callback))
        };
        Self::pulse_wait(&mut mainloop, &context, || completed.get().is_some())?;
        if completed.get() == Some(true) {
            Ok(())
        } else {
            Err(io::Error::other("audio volume update failed"))
        }
    }

    fn set_audio_mute(source: bool, mute: bool) -> io::Result<()> {
        let (mut mainloop, context) = Self::pulse_context()?;
        let defaults = Rc::new(RefCell::new(None));
        let defaults_cb = Rc::clone(&defaults);
        let _operation = context.introspect().get_server_info(move |info| {
            *defaults_cb.borrow_mut() = Some(
                if source {
                    info.default_source_name.as_deref()
                } else {
                    info.default_sink_name.as_deref()
                }
                .unwrap_or("")
                .to_owned(),
            );
        });
        Self::pulse_wait(&mut mainloop, &context, || defaults.borrow().is_some())?;
        let name = defaults
            .borrow_mut()
            .take()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no default audio device"))?;
        let completed = Rc::new(Cell::new(None));
        let completed_cb = Rc::clone(&completed);
        let callback = Box::new(move |ok| completed_cb.set(Some(ok)));
        let _operation = if source {
            context
                .introspect()
                .set_source_mute_by_name(&name, mute, Some(callback))
        } else {
            context
                .introspect()
                .set_sink_mute_by_name(&name, mute, Some(callback))
        };
        Self::pulse_wait(&mut mainloop, &context, || completed.get().is_some())?;
        if completed.get() == Some(true) {
            Ok(())
        } else {
            Err(io::Error::other("audio mute update failed"))
        }
    }

    fn pulse_context() -> io::Result<(Mainloop, Context)> {
        let mut mainloop =
            Mainloop::new().ok_or_else(|| io::Error::other("PulseAudio mainloop unavailable"))?;
        let mut context = Context::new(&mainloop, "WiredOS Shell")
            .ok_or_else(|| io::Error::other("PulseAudio context unavailable"))?;
        context
            .connect(None, FlagSet::NOFLAGS, None)
            .map_err(io::Error::other)?;
        Self::pulse_wait(&mut mainloop, &context, || {
            matches!(
                context.get_state(),
                State::Ready | State::Failed | State::Terminated
            )
        })?;
        if context.get_state() != State::Ready {
            return Err(io::Error::other("PulseAudio server unavailable"));
        }
        Ok((mainloop, context))
    }

    fn pulse_wait(
        mainloop: &mut Mainloop,
        context: &Context,
        done: impl Fn() -> bool,
    ) -> io::Result<()> {
        while !done() {
            match mainloop.iterate(true) {
                IterateResult::Success(_)
                    if !matches!(context.get_state(), State::Failed | State::Terminated) => {}
                IterateResult::Success(_) => {
                    return Err(io::Error::other("PulseAudio connection closed"));
                }
                IterateResult::Err(error) => {
                    return Err(io::Error::other(format!(
                        "PulseAudio iteration failed: {error}"
                    )));
                }
                IterateResult::Quit(error) => {
                    return Err(io::Error::other(format!("PulseAudio loop quit: {error:?}")));
                }
            }
        }
        Ok(())
    }

    // Backlight / Brightness (Direct Kernel sysfs inspection + zero-alloc set)

    /// Returns `true` when at least one kernel backlight or DDC/CI monitor is present.
    pub fn has_hardware_brightness() -> bool {
        if let Ok(entries) = fs::read_dir("/sys/class/backlight")
            && entries.flatten().any(|e| {
                let p = e.path();
                p.join("brightness").exists() && p.join("max_brightness").exists()
            })
        {
            return true;
        }
        !Self::detect_ddc_monitors().is_empty()
    }

    pub fn get_brightness() -> (i64, i64, f64) {
        if let Ok(entries) = fs::read_dir("/sys/class/backlight") {
            for entry in entries.flatten() {
                let p = entry.path();
                let b_path = p.join("brightness");
                let m_path = p.join("max_brightness");
                if let (Ok(b_str), Ok(m_str)) =
                    (fs::read_to_string(&b_path), fs::read_to_string(&m_path))
                {
                    let cur = b_str.trim().parse::<i64>().unwrap_or(0);
                    let max = m_str.trim().parse::<i64>().unwrap_or(1);
                    let pct = if max > 0 {
                        (cur as f64 / max as f64) * 100.0
                    } else {
                        0.0
                    };
                    return (cur, max, pct);
                }
            }
        }
        if let Some(mon) = Self::detect_ddc_monitors().into_iter().next()
            && let Ok((cur, max)) = Self::ddc_get_vcp(&mon.bus_num, DDC_VCP_LUMINANCE)
        {
            let max_i = i64::from(max.max(1));
            let cur_i = i64::from(cur).clamp(0, max_i);
            let pct = (cur_i as f64 / max_i as f64) * 100.0;
            return (cur_i, max_i, pct);
        }
        (0, 100, 0.0)
    }

    pub fn set_brightness_synced(arg: &str, sync_all: bool) -> std::io::Result<()> {
        let trimmed = arg.trim();
        let mut last_error = None;
        let mut any_ok = false;
        if let Ok(entries) = fs::read_dir("/sys/class/backlight") {
            for entry in entries.flatten() {
                let p = entry.path();
                let b_path = p.join("brightness");
                let m_path = p.join("max_brightness");
                if let (Ok(b_str), Ok(m_str)) =
                    (fs::read_to_string(&b_path), fs::read_to_string(&m_path))
                {
                    let current = match b_str.trim().parse::<i64>() {
                        Ok(value) => value,
                        Err(error) => {
                            last_error =
                                Some(std::io::Error::new(std::io::ErrorKind::InvalidData, error));
                            continue;
                        }
                    };
                    let max = match m_str.trim().parse::<i64>() {
                        Ok(value) if value > 0 => value,
                        _ => continue,
                    };
                    let new_val = brightness_target(current, max, trimmed)?;
                    match fs::write(&b_path, format!("{}\n", new_val)) {
                        Ok(()) => {
                            any_ok = true;
                            if !sync_all {
                                return Ok(());
                            }
                            continue;
                        }
                        Err(error) => last_error = Some(error),
                    }

                    let Some(device) = p.file_name().and_then(|name| name.to_str()) else {
                        continue;
                    };
                    let dbus_result = (|| {
                        let connection = zbus::blocking::Connection::system().map_err(bus_error)?;
                        let proxy = zbus::blocking::Proxy::new(
                            &connection,
                            "org.freedesktop.login1",
                            "/org/freedesktop/login1/session/auto",
                            "org.freedesktop.login1.Session",
                        )
                        .map_err(bus_error)?;
                        proxy
                            .call::<_, _, ()>(
                                "SetBrightness",
                                &("backlight", device, new_val as u32),
                            )
                            .map_err(bus_error)
                    })();
                    match dbus_result {
                        Ok(()) => {
                            any_ok = true;
                            if !sync_all {
                                return Ok(());
                            }
                        }
                        Err(error) => last_error = Some(error),
                    }
                }
            }
        }
        if !any_ok || sync_all {
            for mon in Self::detect_ddc_monitors() {
                let Ok((cur, max)) = Self::ddc_get_vcp(&mon.bus_num, DDC_VCP_LUMINANCE) else {
                    continue;
                };
                let max_i = i64::from(max.max(1));
                let target = brightness_target(i64::from(cur), max_i, trimmed)?;
                if Self::ddc_set_vcp(&mon.bus_num, DDC_VCP_LUMINANCE, target as u16).is_ok() {
                    any_ok = true;
                    if !sync_all {
                        return Ok(());
                    }
                }
            }
        }
        if any_ok {
            return Ok(());
        }
        Err(last_error.unwrap_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "no writable backlight device")
        }))
    }

    /// avoiding spawning `ddcutil detect`.
    pub fn detect_ddc_monitors() -> Vec<DdcMonitorInfo> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir("/sys/class/drm") else {
            return out;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("card") || !name.contains('-') {
                continue;
            }
            if fs::read_to_string(path.join("status"))
                .map(|s| s.trim() != "connected")
                .unwrap_or(true)
            {
                continue;
            }
            let Ok(edid) = fs::read(path.join("edid")) else {
                continue;
            };
            let Some(model) = parse_edid_model(&edid) else {
                continue;
            };
            let Some(bus_num) = Self::find_drm_i2c_bus(&path) else {
                continue;
            };
            if Self::ddc_get_vcp(&bus_num, DDC_VCP_LUMINANCE).is_ok() {
                let connector = name.split_once('-').map(|(_, c)| c).unwrap_or(&name);
                if let Some(existing) = out
                    .iter_mut()
                    .find(|m: &&mut DdcMonitorInfo| m.bus_num == bus_num)
                {
                    existing.connectors.push(connector.to_string());
                } else {
                    out.push(DdcMonitorInfo {
                        bus_num,
                        model,
                        connectors: vec![connector.to_string()],
                    });
                }
            }
        }
        out.sort_by(|a, b| a.bus_num.cmp(&b.bus_num));
        out
    }

    fn find_drm_i2c_bus(connector_path: &std::path::Path) -> Option<String> {
        for dir in [
            connector_path.join("ddc/i2c-dev"),
            connector_path.to_path_buf(),
        ] {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if let Some(num) = name.strip_prefix("i2c-") {
                        return Some(num.to_string());
                    }
                }
            }
        }
        None
    }

    fn open_i2c_slave(bus_num: &str, addr: u16) -> io::Result<fs::File> {
        let bus: u32 = bus_num
            .trim()
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid i2c bus"))?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!("/dev/i2c-{bus}"))?;
        let rc =
            unsafe { libc::ioctl(file.as_raw_fd(), I2C_SLAVE_IOCTL, libc::c_ulong::from(addr)) };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(file)
    }

    fn ddc_get_vcp(bus_num: &str, vcp_code: u8) -> io::Result<(u16, u16)> {
        let mut file = Self::open_i2c_slave(bus_num, DDC_I2C_ADDR)?;
        let _ = EDID_I2C_ADDR;
        let req = build_ddc_get_vcp(vcp_code);
        file.write_all(&req)?;
        std::thread::sleep(std::time::Duration::from_millis(45));
        let mut reply = [0u8; 12];
        let n = file.read(&mut reply)?;
        parse_ddc_vcp_reply(&reply[..n], vcp_code)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid DDC/CI VCP reply"))
    }

    fn ddc_set_vcp(bus_num: &str, vcp_code: u8, value: u16) -> io::Result<()> {
        let mut file = Self::open_i2c_slave(bus_num, DDC_I2C_ADDR)?;
        let pkt = build_ddc_set_vcp(vcp_code, value);
        file.write_all(&pkt)?;
        std::thread::sleep(std::time::Duration::from_millis(50));
        Ok(())
    }

    // Media / MPRIS Player Control

    fn pick_mpris_player(
        connection: &zbus::blocking::Connection,
    ) -> std::io::Result<(Option<String>, bool)> {
        let bus = zbus::blocking::Proxy::new(
            connection,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        )
        .map_err(bus_error)?;
        let names: Vec<String> = bus.call("ListNames", &()).map_err(bus_error)?;
        let mut selected = None;
        for name in names
            .into_iter()
            .filter(|name| name.starts_with("org.mpris.MediaPlayer2."))
        {
            let Ok(player) = zbus::blocking::Proxy::new(
                connection,
                name.as_str(),
                "/org/mpris/MediaPlayer2",
                "org.mpris.MediaPlayer2.Player",
            ) else {
                continue;
            };
            let is_playing = player
                .get_property::<String>("PlaybackStatus")
                .map(|status| status == "Playing")
                .unwrap_or(false);
            drop(player);
            if is_playing {
                return Ok((Some(name), true));
            }
            if selected.is_none() {
                selected = Some(name);
            }
        }
        Ok((selected, false))
    }

    pub fn any_mpris_playing() -> bool {
        let Ok(connection) = zbus::blocking::Connection::session() else {
            return false;
        };
        Self::pick_mpris_player(&connection)
            .map(|(_, playing)| playing)
            .unwrap_or(false)
    }

    pub fn media_action(action: &str) -> std::io::Result<()> {
        let dbus_method = match action {
            "play-pause" | "toggle" => "PlayPause",
            "next" => "Next",
            "prev" | "previous" => "Previous",
            "stop" => "Stop",
            "play" => "Play",
            "pause" => "Pause",
            _ => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "unknown media action",
                ));
            }
        };
        let connection = zbus::blocking::Connection::session().map_err(bus_error)?;
        let (selected, _) = Self::pick_mpris_player(&connection)?;
        let player_name = selected.ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "no MPRIS player is available")
        })?;
        let player = zbus::blocking::Proxy::new(
            &connection,
            player_name.as_str(),
            "/org/mpris/MediaPlayer2",
            "org.mpris.MediaPlayer2.Player",
        )
        .map_err(bus_error)?;
        player.call_method(dbus_method, &()).map_err(bus_error)?;
        Ok(())
    }
}

fn bus_error(error: zbus::Error) -> std::io::Error {
    std::io::Error::other(error.to_string())
}

pub fn brightness_target(current: i64, max: i64, argument: &str) -> std::io::Result<i64> {
    if max <= 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid maximum backlight value",
        ));
    }
    let value = argument
        .trim_end_matches('%')
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid brightness value")
        })?;
    let target = if argument.starts_with('+') || argument.starts_with('-') {
        (current as f64 + max as f64 * value / 100.0).round()
    } else {
        (max as f64 * value / 100.0).round()
    };
    Ok((target as i64).clamp(1, max))
}

fn pulse_percent(raw: u32) -> u16 {
    ((raw as u64 * 100) / Volume::NORMAL.0 as u64).min(200) as u16
}

fn volume_target(current: u16, action: &str, step: i32) -> std::io::Result<u16> {
    match action {
        "up" => Ok((current as i32 + step).clamp(0, 200) as u16),
        "down" => Ok((current as i32 - step).clamp(0, 200) as u16),
        value => value
            .trim_end_matches('%')
            .parse::<u16>()
            .map(|value| value.min(200))
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid volume action")),
    }
}

pub fn friendly_device_name(nickname: &str, description: &str) -> String {
    if !nickname.trim().is_empty() {
        nickname.to_string()
    } else if !description.trim().is_empty() {
        description.to_string()
    } else {
        "Unknown".to_string()
    }
}

pub fn app_node_display_name(app_name: &str, description: &str, name: &str) -> String {
    if !app_name.trim().is_empty() {
        app_name.to_string()
    } else if !description.trim().is_empty() {
        description.to_string()
    } else if !name.trim().is_empty() {
        name.to_string()
    } else {
        "Unknown".to_string()
    }
}

/// `step = current < 10% ? 1% : 2%`, clamped to `[0, 100]`.
pub fn adaptive_volume_step(current_pct: u16, up: bool) -> u16 {
    let step = if current_pct < 10 { 1 } else { 2 };
    if up {
        current_pct.saturating_add(step).min(100)
    } else {
        current_pct.saturating_sub(step)
    }
}

/// when `protection_enabled` is true and clamps to `hardMaxValue` (`200%`).
pub fn protected_volume_target(
    current_pct: u16,
    target_pct: u16,
    protection_enabled: bool,
) -> VolumeProtectionOutcome {
    let clamped = target_pct.min(200);
    if !protection_enabled || clamped <= current_pct {
        return VolumeProtectionOutcome {
            target_pct: clamped,
            triggered: false,
            reason: None,
        };
    }
    if clamped - current_pct > MAX_VOLUME_JUMP_PCT {
        return VolumeProtectionOutcome {
            target_pct: current_pct.saturating_add(MAX_VOLUME_JUMP_PCT).min(200),
            triggered: true,
            reason: Some("Volume jump limited"),
        };
    }
    VolumeProtectionOutcome {
        target_pct: clamped,
        triggered: false,
        reason: None,
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn is_internal_screen(screen_name: &str) -> bool {
    let lower = screen_name.to_ascii_lowercase();
    lower.contains("edp") || lower.contains("lvds") || lower.contains("dsi")
}

pub fn clamp_normalized_brightness(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.01;
    }
    value.clamp(0.01, 1.0)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn should_echo_skip_brightness(
    elapsed_ms: u128,
    new_normalized: f64,
    last_user_write_value: Option<f64>,
) -> bool {
    let Some(last) = last_user_write_value else {
        return false;
    };
    elapsed_ms < 1500 && (new_normalized - last).abs() < 0.05
}

fn build_ddc_get_vcp(vcp_code: u8) -> [u8; 5] {
    let mut pkt = [0x51, 0x82, 0x01, vcp_code, 0x00];
    pkt[4] = 0x6E ^ pkt[0] ^ pkt[1] ^ pkt[2] ^ pkt[3];
    pkt
}

fn build_ddc_set_vcp(vcp_code: u8, value: u16) -> [u8; 7] {
    let [hi, lo] = value.to_be_bytes();
    let mut pkt = [0x51, 0x84, 0x03, vcp_code, hi, lo, 0x00];
    pkt[6] = 0x6E ^ pkt[0] ^ pkt[1] ^ pkt[2] ^ pkt[3] ^ pkt[4] ^ pkt[5];
    pkt
}

fn parse_ddc_vcp_reply(reply: &[u8], expected_code: u8) -> Option<(u16, u16)> {
    if reply.len() < 11 || reply[2] != 0x02 || reply[3] != 0x00 || reply[4] != expected_code {
        return None;
    }
    let max = u16::from_be_bytes([reply[6], reply[7]]);
    let cur = u16::from_be_bytes([reply[8], reply[9]]);
    Some((cur, max))
}

fn parse_edid_model(edid: &[u8]) -> Option<String> {
    if edid.len() < 128 || edid[0..8] != [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] {
        return None;
    }
    for offset in [54usize, 72, 90, 108] {
        let block = &edid[offset..offset + 18];
        if block[0..4] == [0x00, 0x00, 0x00, 0xFC] {
            let raw = String::from_utf8_lossy(&block[5..18]);
            let name = raw
                .trim_end_matches(['\n', '\r', ' ', '\0'])
                .trim()
                .to_string();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    let mfg = u16::from_be_bytes([edid[8], edid[9]]);
    let c1 = (((mfg >> 10) & 0x1f) as u8 + b'@') as char;
    let c2 = (((mfg >> 5) & 0x1f) as u8 + b'@') as char;
    let c3 = ((mfg & 0x1f) as u8 + b'@') as char;
    Some(format!("{c1}{c2}{c3}"))
}

#[cfg(test)]
#[path = "../../test/hardware/audio_tests.rs"]
mod audio_tests;
