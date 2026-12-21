use futures_util::StreamExt;
use std::collections::HashMap;
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

static DISCOVERY_GEN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BtDevice {
    pub mac: String,
    pub name: String,
    pub icon: String,
    pub paired: bool,
    pub connected: bool,
    pub trusted: bool,
    pub battery: i8,
    pub battery_available: bool,
}

impl Default for BtDevice {
    fn default() -> Self {
        Self {
            mac: String::new(),
            name: "Unknown".to_string(),
            icon: "bluetooth".to_string(),
            paired: false,
            connected: false,
            trusted: false,
            battery: -1,
            battery_available: false,
        }
    }
}

fn run_bt_async<F, T>(fut: F) -> Option<T>
where
    F: std::future::Future<Output = Option<T>> + Send + 'static,
    T: Send + 'static,
{
    run_bt_async_timeout(Duration::from_millis(450), fut)
}

fn run_bt_async_timeout<F, T>(timeout: Duration, fut: F) -> Option<T>
where
    F: std::future::Future<Output = Option<T>> + Send + 'static,
    T: Send + 'static,
{
    let rt = crate::shared::dbus::shared_runtime()?;
    rt.block_on(async move { tokio::time::timeout(timeout, fut).await.ok().flatten() })
}

pub fn is_service_available() -> bool {
    run_bt_async(async {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let dbus = zbus::fdo::DBusProxy::new(&conn).await.ok()?;
        let name: zbus::names::BusName<'_> = "org.bluez".try_into().ok()?;
        dbus.name_has_owner(name).await.ok()
    })
    .unwrap_or(false)
}

/// Subscribes to BlueZ ObjectManager (`InterfacesAdded` / `InterfacesRemoved`) and
/// `PropertiesChanged` signals on the system bus and notifies the returned channel.
pub fn monitor_changes() -> std::io::Result<std::sync::mpsc::Receiver<()>> {
    let (tx, rx) = std::sync::mpsc::sync_channel(4);
    crate::shared::dbus::spawn_watcher(async move {
        let Ok(conn) = crate::shared::dbus::system_connection().await else {
            return;
        };
        let Ok(dbus) = zbus::fdo::DBusProxy::new(&conn).await else {
            return;
        };
        let rules = [
            "type='signal',sender='org.bluez',interface='org.freedesktop.DBus.ObjectManager',member='InterfacesAdded'",
            "type='signal',sender='org.bluez',interface='org.freedesktop.DBus.ObjectManager',member='InterfacesRemoved'",
            "type='signal',sender='org.bluez',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged'",
        ];
        for rule_str in rules {
            if let Ok(rule) = zbus::MatchRule::try_from(rule_str) {
                let _ = dbus.add_match_rule(rule).await;
            }
        }
        let mut stream = zbus::MessageStream::from(&conn);
        use futures_util::StreamExt;
        while let Some(msg) = stream.next().await {
            let Ok(msg) = msg else { continue };
            let hdr = msg.header();
            if hdr.message_type() != zbus::message::Type::Signal {
                continue;
            }
            let iface = hdr.interface().map(|i| i.as_str()).unwrap_or("");
            if iface == "org.freedesktop.DBus.ObjectManager"
                || iface == "org.freedesktop.DBus.Properties"
            {
                let _ = tx.try_send(());
            }
        }
    });
    Ok(rx)
}

pub fn resolve_powered_state(rfkill_unblocked: Option<bool>, bluez_powered: Option<bool>) -> bool {
    if rfkill_unblocked == Some(false) {
        return false;
    }
    if let Some(powered) = bluez_powered {
        return powered;
    }
    rfkill_unblocked.unwrap_or(false)
}

pub fn is_powered() -> bool {
    let rfkill_on = crate::shared::rfkill::is_type_unblocked("bluetooth");
    if rfkill_on == Some(false) {
        return false;
    }
    let bluez_powered = run_bt_async(async {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let proxy = zbus::Proxy::new(
            &conn,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
        .ok()?;
        let objects: ManagedObjects = proxy.call("GetManagedObjects", &()).await.ok()?;
        Some(objects.values().any(|interfaces| {
            interfaces
                .get("org.bluez.Adapter1")
                .and_then(|properties| properties.get("Powered"))
                .and_then(|value| bool::try_from(value.clone()).ok())
                .unwrap_or(false)
        }))
    });
    resolve_powered_state(rfkill_on, bluez_powered)
}

pub fn set_powered(on: bool) -> bool {
    // Unblock kernel Bluetooth rfkill BEFORE asking BlueZ to power the adapter (`org.bluez.Error.Blocked`).
    let rfkill_ok = if on { set_rfkill_bt_state(true) } else { false };

    let bluez_ok = run_bt_async_timeout(Duration::from_millis(1500), async move {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let manager = zbus::Proxy::new(
            &conn,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
        .ok()?;
        for attempt in 0..6 {
            let objects: ManagedObjects = manager.call("GetManagedObjects", &()).await.ok()?;
            if let Some(adapter) = objects.iter().find_map(|(path, interfaces)| {
                interfaces
                    .contains_key("org.bluez.Adapter1")
                    .then(|| path.clone())
            }) {
                let proxy =
                    zbus::Proxy::new(&conn, "org.bluez", adapter.as_str(), "org.bluez.Adapter1")
                        .await
                        .ok()?;
                if proxy.set_property("Powered", on).await.is_ok() {
                    // Wait for BlueZ to reflect the new Powered state before returning so
                    // immediate `get_bluetooth_status()` calls do not read stale `Powered = false`.
                    for _ in 0..8 {
                        if proxy.get_property::<bool>("Powered").await.ok() == Some(on) {
                            return Some(true);
                        }
                        tokio::time::sleep(Duration::from_millis(40)).await;
                    }
                    return Some(true);
                }
            }
            if !on || attempt == 5 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        None
    })
    .unwrap_or(false);

    if !on {
        return set_rfkill_bt_state(false) || bluez_ok;
    }
    bluez_ok && (rfkill_ok || crate::shared::rfkill::is_type_unblocked("bluetooth") != Some(false))
}

pub fn toggle_power() -> bool {
    let target = !is_powered();
    set_powered(target)
}

fn set_rfkill_bt_state(on: bool) -> bool {
    if crate::shared::rfkill::set_type_blocked(crate::shared::rfkill::RFKILL_TYPE_BLUETOOTH, !on)
        .is_ok()
    {
        return crate::shared::rfkill::is_type_unblocked("bluetooth")
            .map(|unblocked| unblocked == on)
            .unwrap_or(true);
    }

    let Ok(entries) = fs::read_dir("/sys/class/rfkill") else {
        return false;
    };
    let expected = if on { "1" } else { "0" };
    let mut found = false;
    for entry in entries.flatten() {
        let path = entry.path();
        if fs::read_to_string(path.join("type"))
            .map(|kind| kind.trim() == "bluetooth")
            .unwrap_or(false)
        {
            found = true;
            if fs::write(path.join("state"), format!("{expected}\n")).is_err()
                || fs::read_to_string(path.join("state"))
                    .map(|state| state.trim() != expected)
                    .unwrap_or(true)
            {
                return false;
            }
        }
    }
    found
}

type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

pub fn list_devices() -> Vec<BtDevice> {
    run_bt_async(async {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let proxy = zbus::Proxy::new(
            &conn,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
        .ok()?;
        let objects: ManagedObjects = proxy.call("GetManagedObjects", &()).await.ok()?;
        Some(extract_devices(&objects))
    })
    .unwrap_or_default()
}

pub fn set_device_connected(address: &str, connected: bool) -> bool {
    let address = address.to_owned();
    run_bt_async(async move {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let manager = zbus::Proxy::new(
            &conn,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
        .ok()?;
        let objects: ManagedObjects = manager.call("GetManagedObjects", &()).await.ok()?;
        let path = find_device_path(&objects, &address)?;
        let proxy = zbus::Proxy::new(&conn, "org.bluez", path.as_str(), "org.bluez.Device1")
            .await
            .ok()?;
        if connected {
            let already_trusted = objects
                .get(&path)
                .and_then(|ifaces| ifaces.get("org.bluez.Device1"))
                .and_then(|props| props.get("Trusted"))
                .and_then(|v| bool::try_from(v.clone()).ok())
                .unwrap_or(false);
            if !already_trusted {
                let _ = proxy.set_property("Trusted", true).await;
            }
        }
        proxy
            .call_method(if connected { "Connect" } else { "Disconnect" }, &())
            .await
            .ok()?;
        Some(true)
    })
    .unwrap_or(false)
}

pub fn get_device_info(address: &str) -> Option<BtDevice> {
    let address = address.to_owned();
    run_bt_async(async move {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let manager = zbus::Proxy::new(
            &conn,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
        .ok()?;
        let objects: ManagedObjects = manager.call("GetManagedObjects", &()).await.ok()?;
        let path = find_device_path(&objects, &address)?;
        let ifaces = objects.get(&path)?;
        device_from_ifaces(ifaces)
    })
}

pub fn pair_device(address: &str) -> bool {
    let address = address.to_owned();
    run_bt_async(async move {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let manager = zbus::Proxy::new(
            &conn,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
        .ok()?;
        let objects: ManagedObjects = manager.call("GetManagedObjects", &()).await.ok()?;
        let path = find_device_path(&objects, &address)?;
        let proxy = zbus::Proxy::new(&conn, "org.bluez", path.as_str(), "org.bluez.Device1")
            .await
            .ok()?;
        proxy.call_method("Pair", &()).await.ok()?;
        Some(true)
    })
    .unwrap_or(false)
}

pub fn set_device_trusted(address: &str, trusted: bool) -> bool {
    let address = address.to_owned();
    run_bt_async(async move {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let manager = zbus::Proxy::new(
            &conn,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
        .ok()?;
        let objects: ManagedObjects = manager.call("GetManagedObjects", &()).await.ok()?;
        let path = find_device_path(&objects, &address)?;
        let proxy = zbus::Proxy::new(&conn, "org.bluez", path.as_str(), "org.bluez.Device1")
            .await
            .ok()?;
        proxy.set_property("Trusted", trusted).await.ok()?;
        Some(true)
    })
    .unwrap_or(false)
}

pub fn remove_device(address: &str) -> bool {
    let address = address.to_owned();
    run_bt_async(async move {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let manager = zbus::Proxy::new(
            &conn,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
        .ok()?;
        let objects: ManagedObjects = manager.call("GetManagedObjects", &()).await.ok()?;
        let dev_path = find_device_path(&objects, &address)?;
        let adapter_path = objects.iter().find_map(|(path, interfaces)| {
            interfaces
                .contains_key("org.bluez.Adapter1")
                .then(|| path.clone())
        })?;
        let adapter = zbus::Proxy::new(
            &conn,
            "org.bluez",
            adapter_path.as_str(),
            "org.bluez.Adapter1",
        )
        .await
        .ok()?;
        adapter
            .call_method("RemoveDevice", &(dev_path,))
            .await
            .ok()?;
        Some(true)
    })
    .unwrap_or(false)
}

fn device_from_ifaces(ifaces: &HashMap<String, HashMap<String, OwnedValue>>) -> Option<BtDevice> {
    let props = ifaces.get("org.bluez.Device1")?;
    let mac = props
        .get("Address")
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default();
    if mac.is_empty() {
        return None;
    }
    let name = props
        .get("Alias")
        .or_else(|| props.get("Name"))
        .and_then(|v| String::try_from(v.clone()).ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Unknown".to_string());
    let icon = props
        .get("Icon")
        .and_then(|v| String::try_from(v.clone()).ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "bluetooth".to_string());
    let paired = props
        .get("Paired")
        .and_then(|v| bool::try_from(v.clone()).ok())
        .unwrap_or(false);
    let connected = props
        .get("Connected")
        .and_then(|v| bool::try_from(v.clone()).ok())
        .unwrap_or(false);
    let trusted = props
        .get("Trusted")
        .and_then(|v| bool::try_from(v.clone()).ok())
        .unwrap_or(false);
    let battery = ifaces
        .get("org.bluez.Battery1")
        .and_then(|b| b.get("Percentage"))
        .and_then(|v| u8::try_from(v.clone()).ok())
        .map(|pct| pct.min(100) as i8)
        .unwrap_or(-1);
    Some(BtDevice {
        mac,
        name,
        icon,
        paired,
        connected,
        trusted,
        battery,
        battery_available: battery >= 0,
    })
}

pub fn is_discovering() -> bool {
    run_bt_async(async {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let manager = zbus::Proxy::new(
            &conn,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
        .ok()?;
        let objects: ManagedObjects = manager.call("GetManagedObjects", &()).await.ok()?;
        Some(objects.values().any(|interfaces| {
            interfaces
                .get("org.bluez.Adapter1")
                .and_then(|props| props.get("Discovering"))
                .and_then(|v| bool::try_from(v.clone()).ok())
                .unwrap_or(false)
        }))
    })
    .unwrap_or(false)
}

pub fn set_discovery(enabled: bool) -> bool {
    let ok = run_bt_async(async move {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let manager = zbus::Proxy::new(
            &conn,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
        .ok()?;
        let objects: ManagedObjects = manager.call("GetManagedObjects", &()).await.ok()?;
        let adapter = objects.iter().find_map(|(path, interfaces)| {
            interfaces
                .contains_key("org.bluez.Adapter1")
                .then(|| path.clone())
        })?;
        let proxy = zbus::Proxy::new(&conn, "org.bluez", adapter.as_str(), "org.bluez.Adapter1")
            .await
            .ok()?;
        let res = proxy
            .call_method(
                if enabled {
                    "StartDiscovery"
                } else {
                    "StopDiscovery"
                },
                &(),
            )
            .await;
        match res {
            Ok(_) => Some(true),
            Err(err) => {
                let msg = err.to_string();
                if (enabled && msg.contains("InProgress")) || (!enabled && msg.contains("NotReady"))
                {
                    Some(true)
                } else {
                    None
                }
            }
        }
    })
    .unwrap_or(false);

    let r#gen = DISCOVERY_GEN.fetch_add(1, Ordering::Relaxed) + 1;
    if enabled && ok {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(15_000));
            if DISCOVERY_GEN.load(Ordering::Relaxed) == r#gen && is_discovering() {
                let _ = set_discovery(false);
            }
        });
    }
    ok
}

/// to stop discovery before sleep and restore prior Bluetooth power `3000ms` after wake.
pub fn spawn_sleep_watcher() {
    crate::shared::dbus::spawn_watcher(async {
        let Ok(conn) = crate::shared::dbus::system_connection().await else {
            return;
        };
        let Ok(rule) = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.login1.Manager")
            .and_then(|b| b.member("PrepareForSleep"))
            .map(|b| b.build())
        else {
            return;
        };
        let Ok(mut stream) = zbus::MessageStream::for_match_rule(rule, &conn, Some(16)).await
        else {
            return;
        };
        let was_enabled = AtomicBool::new(false);
        while let Some(msg) = stream.next().await {
            let Ok(msg) = msg else { continue };
            let Ok(sleeping) = msg.body().deserialize::<bool>() else {
                continue;
            };
            if sleeping {
                let powered = is_powered();
                was_enabled.store(powered, Ordering::Relaxed);
                if is_discovering() {
                    let _ = set_discovery(false);
                }
            } else if was_enabled.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(3000)).await;
                let _ = set_powered(true);
            }
        }
    });
}

fn extract_devices(objects: &ManagedObjects) -> Vec<BtDevice> {
    let mut devices: Vec<BtDevice> = objects.values().filter_map(device_from_ifaces).collect();
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    devices
}

fn find_device_path(objects: &ManagedObjects, address: &str) -> Option<OwnedObjectPath> {
    objects.iter().find_map(|(path, interfaces)| {
        let properties = interfaces.get("org.bluez.Device1")?;
        let device_address = properties
            .get("Address")
            .and_then(|value| String::try_from(value.clone()).ok())?;
        device_address
            .eq_ignore_ascii_case(address)
            .then(|| path.clone())
    })
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BtAudioProfile {
    pub name: String,
    pub description: String,
    pub available: bool,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BtAudioCard {
    pub index: u32,
    pub name: String,
    pub mac: String,
    pub active_profile: String,
    pub profiles: Vec<BtAudioProfile>,
}

pub fn codec_label_from_profile_name(profile: &str) -> &'static str {
    let p = profile.to_ascii_lowercase();
    if p.contains("ldac") {
        "LDAC"
    } else if p.contains("aptx_hd") || p.contains("aptx-hd") {
        "aptX HD"
    } else if p.contains("aptx_adaptive") || p.contains("aptx-adaptive") {
        "aptX Adaptive"
    } else if p.contains("aptx") {
        "aptX"
    } else if p.contains("aac") {
        "AAC"
    } else if p.contains("sbc_xq") || p.contains("sbc-xq") {
        "SBC-XQ"
    } else if p.contains("sbc") || p.starts_with("a2dp-sink") {
        "SBC (A2DP)"
    } else if p.contains("headset-head-unit") || p.contains("hfp") || p.contains("hsp") {
        "HFP/HSP (Call)"
    } else if p == "off" {
        "Off"
    } else {
        "Audio"
    }
}

fn with_pulse_context<T, F>(f: F) -> Option<T>
where
    F: FnOnce(&mut pulse::mainloop::standard::Mainloop, &pulse::context::Context) -> Option<T>,
{
    use pulse::context::{Context, FlagSet, State};
    use pulse::mainloop::standard::{IterateResult, Mainloop};
    use std::cell::Cell;
    use std::rc::Rc;

    let mut ml = Mainloop::new()?;
    let mut ctx = Context::new(&ml, "wiredos-bt-audio")?;
    let ready = Rc::new(Cell::new(0i8));
    let ready_c = Rc::clone(&ready);
    ctx.set_state_callback(Some(Box::new(move || {})));
    if ctx.connect(None, FlagSet::NOFLAGS, None).is_err() {
        return None;
    }
    for _ in 0..200 {
        match ml.iterate(false) {
            IterateResult::Success(_) => {}
            _ => return None,
        }
        match ctx.get_state() {
            State::Ready => {
                ready_c.set(1);
                break;
            }
            State::Failed | State::Terminated => {
                ready_c.set(-1);
                break;
            }
            _ => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    if ready.get() != 1 {
        return None;
    }
    let res = f(&mut ml, &ctx);
    ctx.disconnect();
    res
}

pub fn list_bt_audio_cards() -> Vec<BtAudioCard> {
    use pulse::callbacks::ListResult;
    use pulse::mainloop::standard::IterateResult;
    use std::cell::RefCell;
    use std::rc::Rc;

    with_pulse_context(|ml, ctx| {
        let cards: Rc<RefCell<Vec<BtAudioCard>>> = Rc::new(RefCell::new(Vec::new()));
        let done = Rc::new(std::cell::Cell::new(false));
        let cards_c = Rc::clone(&cards);
        let done_c = Rc::clone(&done);
        let _op = ctx.introspect().get_card_info_list(move |res| match res {
            ListResult::Item(info) => {
                let name = info
                    .name
                    .as_ref()
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                let is_bt = name.starts_with("bluez_card.")
                    || info.proplist.get_str("device.bus").as_deref() == Some("bluetooth");
                if !is_bt {
                    return;
                }
                let mac = info.proplist.get_str("device.string").unwrap_or_else(|| {
                    name.strip_prefix("bluez_card.")
                        .unwrap_or(&name)
                        .replace('_', ":")
                });
                let active_profile = info
                    .active_profile
                    .as_ref()
                    .and_then(|p| p.name.as_ref().map(|s| s.to_string()))
                    .unwrap_or_default();
                let profiles = info
                    .profiles
                    .iter()
                    .filter_map(|p| {
                        let pname = p.name.as_ref()?.to_string();
                        let pdesc = p
                            .description
                            .as_ref()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| codec_label_from_profile_name(&pname).to_string());
                        Some(BtAudioProfile {
                            active: pname == active_profile,
                            name: pname,
                            description: pdesc,
                            available: p.available,
                        })
                    })
                    .collect();
                cards_c.borrow_mut().push(BtAudioCard {
                    index: info.index,
                    name,
                    mac: mac.to_ascii_uppercase(),
                    active_profile,
                    profiles,
                });
            }
            ListResult::End | ListResult::Error => {
                done_c.set(true);
            }
        });
        for _ in 0..200 {
            if done.get() {
                break;
            }
            match ml.iterate(false) {
                IterateResult::Success(_) => {}
                _ => break,
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let out = cards.borrow().clone();
        Some(out)
    })
    .unwrap_or_default()
}

pub fn set_bt_card_profile(card_index: u32, profile_name: &str) -> bool {
    use pulse::mainloop::standard::IterateResult;
    use std::cell::Cell;
    use std::rc::Rc;

    with_pulse_context(|ml, ctx| {
        let result = Rc::new(Cell::new(None::<bool>));
        let res_c = Rc::clone(&result);
        let mut intro = ctx.introspect();
        let _op = intro.set_card_profile_by_index(
            card_index,
            profile_name,
            Some(Box::new(move |ok| {
                res_c.set(Some(ok));
            })),
        );
        for _ in 0..200 {
            if result.get().is_some() {
                break;
            }
            match ml.iterate(false) {
                IterateResult::Success(_) => {}
                _ => break,
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        result.get()
    })
    .unwrap_or(false)
}

#[cfg(test)]
#[path = "../../test/bluetooth/tests.rs"]
mod tests;
