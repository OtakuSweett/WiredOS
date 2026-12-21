use nmrs::{
    ConnectByUuidConfig, ConnectionError, ConnectionStateReason, DeviceState, MonitorHandle,
    NetworkManager, SettingsSummary, StateReason, WifiSecurity,
};
use serde_json::{Value, json};
use std::io;
use std::sync::{Mutex, mpsc};
use std::time::Instant;
use tokio::runtime::Runtime;

static NETWORK_MONITOR: Mutex<Option<MonitorHandle>> = Mutex::new(None);
static LAST_WIFI_SCAN: Mutex<Option<Instant>> = Mutex::new(None);

const WIFI_RESCAN_THROTTLE_MS: u128 = 10_000;

pub fn should_rescan_wifi(elapsed_ms: Option<u128>) -> bool {
    match elapsed_ms {
        None => true,
        Some(ms) => ms >= WIFI_RESCAN_THROTTLE_MS,
    }
}

fn check_and_record_scan_throttle() -> bool {
    let Ok(mut guard) = LAST_WIFI_SCAN.lock() else {
        return true;
    };
    let elapsed_ms = guard.map(|t| t.elapsed().as_millis());
    if should_rescan_wifi(elapsed_ms) {
        *guard = Some(Instant::now());
        true
    } else {
        false
    }
}

pub fn monitor_changes() -> io::Result<mpsc::Receiver<()>> {
    let runtime = runtime()?;
    let (changed_tx, changed_rx) = mpsc::sync_channel(1);
    let handle = runtime.block_on(async {
        let nm = NetworkManager::new().await.map_err(io::Error::other)?;
        nm.monitor_network_changes(move || {
            let _ = changed_tx.try_send(());
        })
        .await
        .map_err(io::Error::other)
    })?;
    *NETWORK_MONITOR
        .lock()
        .map_err(|_| io::Error::other("NetworkManager monitor lock poisoned"))? = Some(handle);
    Ok(changed_rx)
}

fn runtime() -> io::Result<&'static Runtime> {
    crate::shared::dbus::shared_runtime()
        .ok_or_else(|| io::Error::other("shared tokio runtime unavailable"))
}

pub fn status() -> Value {
    let Ok(runtime) = runtime() else {
        return offline_status();
    };
    runtime
        .block_on(async {
            let Ok(nm) = NetworkManager::new().await else {
                return None;
            };
            let (wifi, devices, network) =
                tokio::join!(nm.wifi_state(), nm.list_devices(), nm.current_network());
            let wifi = wifi.ok()?;
            let devices = devices.ok()?;
            let network = network.ok().flatten();
            let ethernet_connected = devices
                .iter()
                .any(|device| device.is_wired() && device.state == DeviceState::Activated);
            let wifi_connecting = devices.iter().any(|device| {
                device.is_wireless()
                    && matches!(
                        device.state,
                        DeviceState::Prepare
                            | DeviceState::Config
                            | DeviceState::NeedAuth
                            | DeviceState::IpConfig
                            | DeviceState::IpCheck
                            | DeviceState::Secondaries
                    )
            });
            let wifi_status = if !(wifi.enabled && wifi.hardware_enabled) {
                "disabled"
            } else if network.is_some() {
                "connected"
            } else if wifi_connecting {
                "connecting"
            } else {
                "disconnected"
            };
            Some(json!({
                "wifi": wifi.present,
                "ethernet": ethernet_connected,
                "wifi_enabled": wifi.enabled && wifi.hardware_enabled,
                "wifi_status": wifi_status,
                "network_name": network.as_ref().map(|net| net.ssid.as_str()).unwrap_or(""),
                "strength": network.and_then(|net| net.strength).unwrap_or(0)
            }))
        })
        .unwrap_or_else(offline_status)
}

fn offline_status() -> Value {
    json!({
        "wifi": false,
        "ethernet": false,
        "wifi_enabled": false,
        "wifi_status": "disabled",
        "network_name": "",
        "strength": 0
    })
}

pub fn networks() -> Value {
    networks_inner(false)
}

pub fn rescan_networks() -> Value {
    networks_inner(true)
}

async fn request_wireless_scan_dbus() -> Result<(), String> {
    let conn = crate::shared::dbus::system_connection()
        .await
        .map_err(|e| format!("System D-Bus unavailable: {e}"))?;
    let nm_proxy = zbus::Proxy::new(
        &conn,
        "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager",
        "org.freedesktop.NetworkManager",
    )
    .await
    .map_err(|e| format!("NM proxy error: {e}"))?;

    let devices: Vec<zbus::zvariant::OwnedObjectPath> = nm_proxy
        .call("GetDevices", &())
        .await
        .map_err(|e| format!("NM GetDevices failed: {e}"))?;

    let mut requested = 0usize;
    let mut last_err = None;
    for dev_path in devices {
        let dev_proxy = match zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            dev_path.as_str(),
            "org.freedesktop.NetworkManager.Device",
        )
        .await
        {
            Ok(p) => p,
            Err(_) => continue,
        };
        // DeviceType 2 == NM_DEVICE_TYPE_WIFI
        let dev_type: u32 = dev_proxy.get_property("DeviceType").await.unwrap_or(0);
        if dev_type != 2 {
            continue;
        }
        let wifi_proxy = match zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            dev_path.as_str(),
            "org.freedesktop.NetworkManager.Device.Wireless",
        )
        .await
        {
            Ok(p) => p,
            Err(e) => {
                last_err = Some(e.to_string());
                continue;
            }
        };
        let prev_scan: i64 = wifi_proxy.get_property("LastScan").await.unwrap_or(-1);
        let opts: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
            std::collections::HashMap::new();
        match wifi_proxy.call_method("RequestScan", &(opts,)).await {
            Ok(_) => {
                requested += 1;
                // Wait briefly (up to 2s) for LastScan to advance so list_networks sees fresh APs.
                for _ in 0..10 {
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                    let curr_scan: i64 = wifi_proxy.get_property("LastScan").await.unwrap_or(-1);
                    if curr_scan != prev_scan && curr_scan > 0 {
                        break;
                    }
                }
            }
            Err(e) => {
                last_err = Some(e.to_string());
            }
        }
    }
    if requested > 0 {
        Ok(())
    } else if let Some(err) = last_err {
        Err(err)
    } else {
        Ok(())
    }
}

fn networks_inner(force_scan: bool) -> Value {
    let Ok(runtime) = runtime() else {
        return json!([]);
    };
    runtime
        .block_on(async {
            let Ok(nm) = NetworkManager::new().await else {
                return None;
            };
            if force_scan || check_and_record_scan_throttle() {
                if let Ok(mut guard) = LAST_WIFI_SCAN.lock() {
                    *guard = Some(Instant::now());
                }
                if force_scan {
                    if let Err(err) = request_wireless_scan_dbus().await {
                        eprintln!("[WiredOS-Network] RequestScan D-Bus warning: {err}");
                        let _ = nm.scan_networks(None).await;
                        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                    }
                } else {
                    let _ = nm.scan_networks(None).await;
                }
            }
            let networks = nm.list_networks(None).await.ok()?;
            Some(json!(
                networks
                    .into_iter()
                    .filter(|network| !network.ssid.is_empty())
                    .map(|network| json!({
                        "active": network.is_active,
                        "ssid": network.ssid,
                        "bssid": network.bssid.unwrap_or(network.best_bssid),
                        "frequency": network.frequency.unwrap_or(2400),
                        "strength": network.strength.unwrap_or(50),
                        "security": security_name(network.secured, network.is_eap)
                    }))
                    .collect::<Vec<_>>()
            ))
        })
        .unwrap_or_else(|| json!([]))
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WifiAccessPoint {
    pub active: bool,
    pub strength: u64,
    pub frequency: u64,
    pub ssid: String,
    pub bssid: String,
    pub security: String,
    #[serde(skip)]
    pub asking_password: bool,
}

impl WifiAccessPoint {
    pub fn from_ipc_value(val: &Value) -> Self {
        Self {
            active: val.get("active").and_then(Value::as_bool).unwrap_or(false),
            strength: val.get("strength").and_then(Value::as_u64).unwrap_or(0),
            frequency: val.get("frequency").and_then(Value::as_u64).unwrap_or(0),
            ssid: val
                .get("ssid")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            bssid: val
                .get("bssid")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            security: val
                .get("security")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            asking_password: false,
        }
    }

    pub fn is_secure(&self) -> bool {
        wifi_security_is_secure(&self.security)
    }

    pub fn is_5ghz(&self) -> bool {
        self.frequency > 4900
    }
}

pub fn wifi_security_is_secure(security: &str) -> bool {
    !security.is_empty() && security != "--" && security != "Open"
}

fn security_name(secured: bool, enterprise: bool) -> &'static str {
    if !secured {
        "Open"
    } else if enterprise {
        "WPA-EAP"
    } else {
        "WPA-PSK"
    }
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let rfkill_ok = if enabled {
        let ok =
            crate::shared::rfkill::set_type_blocked(crate::shared::rfkill::RFKILL_TYPE_WLAN, false)
                .is_ok();
        if ok {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        ok
    } else {
        false
    };
    let nm_res = runtime()?.block_on(async {
        let nm = NetworkManager::new().await.map_err(io::Error::other)?;
        nm.set_wireless_enabled(enabled)
            .await
            .map_err(io::Error::other)
    });
    if !enabled {
        if nm_res.is_ok() {
            return Ok(());
        }
        if crate::shared::rfkill::set_type_blocked(crate::shared::rfkill::RFKILL_TYPE_WLAN, true)
            .is_ok()
        {
            return Ok(());
        }
        return nm_res;
    }
    if nm_res.is_ok() || rfkill_ok {
        Ok(())
    } else {
        nm_res
    }
}

pub fn connect(ssid: &str, password: Option<&str>) -> (bool, bool) {
    if ssid.is_empty() {
        return (false, false);
    }
    let Ok(runtime) = runtime() else {
        return (false, false);
    };
    runtime
        .block_on(async {
            let Ok(nm) = NetworkManager::new().await else {
                return (false, false);
            };

            if password.is_none()
                && let Ok(profiles) = nm.list_saved_connections().await
                    && let Some(profile) = profiles.into_iter().find(|profile| {
                        matches!(&profile.summary, SettingsSummary::Wifi { ssid: saved, .. } if saved == ssid)
                    }) {
                        let result = nm
                            .connect_by_uuid(&profile.uuid, ConnectByUuidConfig::default())
                            .await;
                        let need_password = matches!(
                            result,
                            Err(ConnectionError::ActivationFailed(
                                ConnectionStateReason::NoSecrets
                            )) | Err(ConnectionError::DeviceFailed(StateReason::NoSecrets))
                        );
                        return (result.is_ok(), need_password);
                    }

            let _ = nm.scan_networks(None).await;
            let Ok(networks) = nm.list_networks(None).await else {
                return (false, false);
            };
            let Some(network) = networks
                .into_iter()
                .find(|network| network.ssid == ssid)
            else {
                return (false, false);
            };
            if password.is_none() && network.secured {
                return (false, true);
            }
            let credentials = match password {
                Some(psk) => WifiSecurity::WpaPsk {
                    psk: psk.to_owned(),
                },
                None => WifiSecurity::Open,
            };
            (
                nm.connect(ssid, Some(&network.device), credentials)
                    .await
                    .is_ok(),
                false,
            )
        })
}

pub fn disconnect(ssid: &str) -> bool {
    let Ok(runtime) = runtime() else {
        return false;
    };
    runtime.block_on(async {
        let Ok(nm) = NetworkManager::new().await else {
            return false;
        };
        if nm.current_ssid().await.as_deref() != Some(ssid) {
            return false;
        }
        nm.disconnect(None).await.is_ok()
    })
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
pub struct NetworkProfileSummary {
    pub uuid: String,
    pub id: String,
    pub conn_type: String,
    pub interface: String,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
pub struct NetworkProfileConfig {
    pub uuid: String,
    pub id: String,
    pub conn_type: String,
    pub ipv4_method: String,
    pub ipv4_addresses: String,
    pub ipv4_gateway: String,
    pub ipv4_dns: String,
    pub ipv4_routes: String,
    pub ipv6_method: String,
    pub ipv6_addresses: String,
    pub ipv6_gateway: String,
    pub ipv6_dns: String,
    pub proxy_mode: String,
    pub proxy_http: String,
    pub proxy_https: String,
    pub proxy_socks: String,
    pub proxy_pac_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KernelIfAddr {
    pub if_index: u32,
    pub if_name: String,
    pub family: String,
    pub address: String,
    pub prefix: u8,
}

/// Queries active interface IPv4/IPv6 addresses directly from the Linux kernel
/// via `AF_NETLINK` / `NETLINK_ROUTE` (`RTM_GETADDR`), without external tools.
pub fn rtnetlink_interface_addrs() -> Vec<KernelIfAddr> {
    #[repr(C)]
    struct AddrReq {
        nlh: libc::nlmsghdr,
        ifa: libc::ifaddrmsg,
    }

    let mut out = Vec::new();
    // SAFETY: Standard POSIX socket + netlink route request/recv on valid FD.
    unsafe {
        let fd = libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_ROUTE,
        );
        if fd < 0 {
            return out;
        }
        let mut req: AddrReq = std::mem::zeroed();
        req.nlh.nlmsg_len = std::mem::size_of::<AddrReq>() as u32;
        req.nlh.nlmsg_type = libc::RTM_GETADDR;
        req.nlh.nlmsg_flags = (libc::NLM_F_REQUEST | libc::NLM_F_DUMP) as u16;
        req.nlh.nlmsg_seq = 1;
        req.ifa.ifa_family = libc::AF_UNSPEC as u8;

        let sent = libc::send(
            fd,
            (&req as *const AddrReq).cast::<libc::c_void>(),
            std::mem::size_of::<AddrReq>(),
            0,
        );
        if sent < 0 {
            libc::close(fd);
            return out;
        }

        let mut buf = vec![0u8; 16384];
        loop {
            let len = libc::recv(fd, buf.as_mut_ptr().cast::<libc::c_void>(), buf.len(), 0);
            if len <= 0 {
                break;
            }
            let mut offset = 0usize;
            let total = len as usize;
            let mut done = false;
            while offset + std::mem::size_of::<libc::nlmsghdr>() <= total {
                let nlh =
                    std::ptr::read_unaligned(buf.as_ptr().add(offset).cast::<libc::nlmsghdr>());
                let msg_len = nlh.nlmsg_len as usize;
                if msg_len < std::mem::size_of::<libc::nlmsghdr>() || offset + msg_len > total {
                    break;
                }
                if nlh.nlmsg_type == libc::NLMSG_DONE as u16 {
                    done = true;
                    break;
                }
                if nlh.nlmsg_type == libc::NLMSG_ERROR as u16 {
                    done = true;
                    break;
                }
                if nlh.nlmsg_type == libc::RTM_NEWADDR && msg_len >= std::mem::size_of::<AddrReq>()
                {
                    let ifa = std::ptr::read_unaligned(
                        buf.as_ptr()
                            .add(offset + std::mem::size_of::<libc::nlmsghdr>())
                            .cast::<libc::ifaddrmsg>(),
                    );
                    let mut attr_off = offset + std::mem::size_of::<AddrReq>();
                    let msg_end = offset + msg_len;
                    let mut addr_str = String::new();
                    while attr_off + std::mem::size_of::<libc::rtattr>() <= msg_end {
                        let rta = std::ptr::read_unaligned(
                            buf.as_ptr().add(attr_off).cast::<libc::rtattr>(),
                        );
                        let rta_len = rta.rta_len as usize;
                        if rta_len < std::mem::size_of::<libc::rtattr>()
                            || attr_off + rta_len > msg_end
                        {
                            break;
                        }
                        let payload_off = attr_off + std::mem::size_of::<libc::rtattr>();
                        let payload_len = rta_len - std::mem::size_of::<libc::rtattr>();
                        if rta.rta_type == libc::IFA_LOCAL
                            || (rta.rta_type == libc::IFA_ADDRESS && addr_str.is_empty())
                        {
                            if ifa.ifa_family == libc::AF_INET as u8 && payload_len >= 4 {
                                let b = &buf[payload_off..payload_off + 4];
                                addr_str =
                                    std::net::Ipv4Addr::new(b[0], b[1], b[2], b[3]).to_string();
                            } else if ifa.ifa_family == libc::AF_INET6 as u8 && payload_len >= 16 {
                                let mut b = [0u8; 16];
                                b.copy_from_slice(&buf[payload_off..payload_off + 16]);
                                addr_str = std::net::Ipv6Addr::from(b).to_string();
                            }
                        }
                        let aligned = (rta_len + 3) & !3;
                        attr_off += aligned;
                    }
                    if !addr_str.is_empty() {
                        let mut name_buf = [0i8; libc::IF_NAMESIZE];
                        let if_name = if !libc::if_indextoname(ifa.ifa_index, name_buf.as_mut_ptr())
                            .is_null()
                        {
                            std::ffi::CStr::from_ptr(name_buf.as_ptr())
                                .to_string_lossy()
                                .into_owned()
                        } else {
                            format!("if{}", ifa.ifa_index)
                        };
                        out.push(KernelIfAddr {
                            if_index: ifa.ifa_index,
                            if_name,
                            family: if ifa.ifa_family == libc::AF_INET as u8 {
                                "ipv4".into()
                            } else {
                                "ipv6".into()
                            },
                            address: addr_str,
                            prefix: ifa.ifa_prefixlen,
                        });
                    }
                }
                let aligned_msg = (msg_len + 3) & !3;
                offset += aligned_msg;
            }
            if done {
                break;
            }
        }
        libc::close(fd);
    }
    out
}

pub fn parse_cidr_list_v4(input: &str) -> Vec<(std::net::Ipv4Addr, u32)> {
    input
        .split([',', ';', '\n'])
        .filter_map(|part| {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                return None;
            }
            let (ip_s, pfx_s) = trimmed.split_once('/')?;
            let ip: std::net::Ipv4Addr = ip_s.trim().parse().ok()?;
            let pfx: u32 = pfx_s.trim().parse().ok()?;
            if pfx <= 32 { Some((ip, pfx)) } else { None }
        })
        .collect()
}

pub fn parse_cidr_list_v6(input: &str) -> Vec<(std::net::Ipv6Addr, u32)> {
    input
        .split([',', ';', '\n'])
        .filter_map(|part| {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                return None;
            }
            let (ip_s, pfx_s) = trimmed.split_once('/')?;
            let ip: std::net::Ipv6Addr = ip_s.trim().parse().ok()?;
            let pfx: u32 = pfx_s.trim().parse().ok()?;
            if pfx <= 128 { Some((ip, pfx)) } else { None }
        })
        .collect()
}

pub fn parse_route_list_v4(input: &str) -> Vec<(String, u32, String, u32)> {
    input
        .split([',', ';', '\n'])
        .filter_map(|part| {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                return None;
            }
            let mut tokens = trimmed.split_whitespace();
            let cidr = tokens.next()?;
            let (dest_s, pfx_s) = cidr.split_once('/')?;
            let dest: std::net::Ipv4Addr = dest_s.trim().parse().ok()?;
            let pfx: u32 = pfx_s.trim().parse().ok()?;
            if pfx > 32 {
                return None;
            }
            let mut next_hop = String::new();
            let mut metric = 100u32;
            while let Some(tok) = tokens.next() {
                if tok == "via" {
                    if let Some(nh) = tokens.next()
                        && nh.parse::<std::net::Ipv4Addr>().is_ok()
                    {
                        next_hop = nh.to_string();
                    }
                } else if tok == "metric" {
                    if let Some(m) = tokens.next().and_then(|v| v.parse::<u32>().ok()) {
                        metric = m;
                    }
                } else if next_hop.is_empty() && tok.parse::<std::net::Ipv4Addr>().is_ok() {
                    next_hop = tok.to_string();
                }
            }
            Some((dest.to_string(), pfx, next_hop, metric))
        })
        .collect()
}

fn proxy_store_path() -> std::path::PathBuf {
    crate::shared::paths::wiredos_config_dir().join("network_proxy.json")
}

fn load_manual_proxy_map() -> serde_json::Map<String, Value> {
    std::fs::read_to_string(proxy_store_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn save_manual_proxy_entry(uuid: &str, cfg: &NetworkProfileConfig) {
    let mut map = load_manual_proxy_map();
    map.insert(
        uuid.to_string(),
        json!({
            "mode": cfg.proxy_mode,
            "http": cfg.proxy_http,
            "https": cfg.proxy_https,
            "socks": cfg.proxy_socks,
            "pac_url": cfg.proxy_pac_url,
        }),
    );
    if let Some(parent) = proxy_store_path().parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(proxy_store_path(), Value::Object(map).to_string());
}

type NmSettingsMap = std::collections::HashMap<
    String,
    std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
>;

pub fn list_profiles() -> Vec<NetworkProfileSummary> {
    let Ok(rt) = runtime() else {
        return Vec::new();
    };
    rt.block_on(async {
        let Ok(conn) = crate::shared::dbus::system_connection().await else {
            return Vec::new();
        };
        let Ok(nm_proxy) = zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
        )
        .await
        else {
            return Vec::new();
        };
        let active_uuids: std::collections::HashSet<String> = match nm_proxy
            .get_property::<Vec<zbus::zvariant::OwnedObjectPath>>("ActiveConnections")
            .await
        {
            Ok(paths) => {
                let mut set = std::collections::HashSet::new();
                for p in paths {
                    if let Ok(ap) = zbus::Proxy::new(
                        &conn,
                        "org.freedesktop.NetworkManager",
                        p.as_str(),
                        "org.freedesktop.NetworkManager.Connection.Active",
                    )
                    .await
                        && let Ok(uuid) = ap.get_property::<String>("Uuid").await
                    {
                        set.insert(uuid);
                    }
                }
                set
            }
            Err(_) => std::collections::HashSet::new(),
        };

        let Ok(settings_proxy) = zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager/Settings",
            "org.freedesktop.NetworkManager.Settings",
        )
        .await
        else {
            return Vec::new();
        };
        let Ok(paths) = settings_proxy
            .call::<_, _, Vec<zbus::zvariant::OwnedObjectPath>>("ListConnections", &())
            .await
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for path in paths {
            let Ok(cp) = zbus::Proxy::new(
                &conn,
                "org.freedesktop.NetworkManager",
                path.as_str(),
                "org.freedesktop.NetworkManager.Settings.Connection",
            )
            .await
            else {
                continue;
            };
            let Ok(settings) = cp.call::<_, _, NmSettingsMap>("GetSettings", &()).await else {
                continue;
            };
            let Some(c) = settings.get("connection") else {
                continue;
            };
            let uuid = c
                .get("uuid")
                .and_then(|v| String::try_from(v.clone()).ok())
                .unwrap_or_default();
            let id = c
                .get("id")
                .and_then(|v| String::try_from(v.clone()).ok())
                .unwrap_or_default();
            let conn_type = c
                .get("type")
                .and_then(|v| String::try_from(v.clone()).ok())
                .unwrap_or_default();
            let interface = c
                .get("interface-name")
                .and_then(|v| String::try_from(v.clone()).ok())
                .unwrap_or_default();
            if uuid.is_empty() {
                continue;
            }
            let active = active_uuids.contains(&uuid);
            out.push(NetworkProfileSummary {
                uuid,
                id,
                conn_type,
                interface,
                active,
            });
        }
        out.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| a.id.cmp(&b.id)));
        out
    })
}

pub fn get_profile_config(uuid: &str) -> Option<NetworkProfileConfig> {
    let rt = runtime().ok()?;
    let uuid = uuid.to_string();
    rt.block_on(async move {
        let conn = crate::shared::dbus::system_connection().await.ok()?;
        let settings_proxy = zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager/Settings",
            "org.freedesktop.NetworkManager.Settings",
        )
        .await
        .ok()?;
        let conn_path: zbus::zvariant::OwnedObjectPath = settings_proxy
            .call("GetConnectionByUuid", &(uuid.as_str(),))
            .await
            .ok()?;
        let cp = zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            conn_path.as_str(),
            "org.freedesktop.NetworkManager.Settings.Connection",
        )
        .await
        .ok()?;
        let settings: NmSettingsMap = cp.call("GetSettings", &()).await.ok()?;
        let c = settings.get("connection")?;
        let id = c
            .get("id")
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default();
        let conn_type = c
            .get("type")
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default();

        let ip4 = settings.get("ipv4");
        let ipv4_method = ip4
            .and_then(|m| m.get("method"))
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_else(|| "auto".to_string());
        let ipv4_gateway = ip4
            .and_then(|m| m.get("gateway"))
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default();
        let ipv4_addresses = ip4
            .and_then(|m| m.get("address-data"))
            .and_then(|v| {
                Vec::<std::collections::HashMap<String, zbus::zvariant::OwnedValue>>::try_from(
                    v.clone(),
                )
                .ok()
            })
            .map(|list| {
                list.into_iter()
                    .filter_map(|d| {
                        let a = d
                            .get("address")
                            .and_then(|v| String::try_from(v.clone()).ok())?;
                        let p = d
                            .get("prefix")
                            .and_then(|v| u32::try_from(v.clone()).ok())?;
                        Some(format!("{a}/{p}"))
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let ipv4_dns = ip4
            .and_then(|m| m.get("dns"))
            .and_then(|v| Vec::<u32>::try_from(v.clone()).ok())
            .map(|list| {
                list.into_iter()
                    .map(|raw| std::net::Ipv4Addr::from(raw.to_ne_bytes()).to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let ipv4_routes = ip4
            .and_then(|m| m.get("route-data"))
            .and_then(|v| {
                Vec::<std::collections::HashMap<String, zbus::zvariant::OwnedValue>>::try_from(
                    v.clone(),
                )
                .ok()
            })
            .map(|list| {
                list.into_iter()
                    .filter_map(|d| {
                        let dest = d
                            .get("dest")
                            .and_then(|v| String::try_from(v.clone()).ok())?;
                        let p = d
                            .get("prefix")
                            .and_then(|v| u32::try_from(v.clone()).ok())?;
                        let nh = d
                            .get("next-hop")
                            .and_then(|v| String::try_from(v.clone()).ok())
                            .unwrap_or_default();
                        if nh.is_empty() {
                            Some(format!("{dest}/{p}"))
                        } else {
                            Some(format!("{dest}/{p} via {nh}"))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();

        let ip6 = settings.get("ipv6");
        let ipv6_method = ip6
            .and_then(|m| m.get("method"))
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_else(|| "auto".to_string());
        let ipv6_gateway = ip6
            .and_then(|m| m.get("gateway"))
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default();
        let ipv6_addresses = ip6
            .and_then(|m| m.get("address-data"))
            .and_then(|v| {
                Vec::<std::collections::HashMap<String, zbus::zvariant::OwnedValue>>::try_from(
                    v.clone(),
                )
                .ok()
            })
            .map(|list| {
                list.into_iter()
                    .filter_map(|d| {
                        let a = d
                            .get("address")
                            .and_then(|v| String::try_from(v.clone()).ok())?;
                        let p = d
                            .get("prefix")
                            .and_then(|v| u32::try_from(v.clone()).ok())?;
                        Some(format!("{a}/{p}"))
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let ipv6_dns = ip6
            .and_then(|m| m.get("dns"))
            .and_then(|v| Vec::<Vec<u8>>::try_from(v.clone()).ok())
            .map(|list| {
                list.into_iter()
                    .filter_map(|bytes| {
                        if bytes.len() == 16 {
                            let mut b = [0u8; 16];
                            b.copy_from_slice(&bytes);
                            Some(std::net::Ipv6Addr::from(b).to_string())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();

        let proxy = settings.get("proxy");
        let nm_proxy_method = proxy
            .and_then(|m| m.get("method"))
            .and_then(|v| i32::try_from(v.clone()).ok())
            .unwrap_or(0);
        let nm_pac_url = proxy
            .and_then(|m| m.get("pac-url"))
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default();
        let stored_proxy = load_manual_proxy_map();
        let sp = stored_proxy.get(&uuid);
        let proxy_mode = sp
            .and_then(|v| v.get("mode").and_then(Value::as_str))
            .map(str::to_string)
            .unwrap_or_else(|| {
                if nm_proxy_method == 1 {
                    "pac".to_string()
                } else {
                    "none".to_string()
                }
            });

        Some(NetworkProfileConfig {
            uuid,
            id,
            conn_type,
            ipv4_method,
            ipv4_addresses,
            ipv4_gateway,
            ipv4_dns,
            ipv4_routes,
            ipv6_method,
            ipv6_addresses,
            ipv6_gateway,
            ipv6_dns,
            proxy_mode,
            proxy_http: sp
                .and_then(|v| v.get("http").and_then(Value::as_str))
                .unwrap_or("")
                .to_string(),
            proxy_https: sp
                .and_then(|v| v.get("https").and_then(Value::as_str))
                .unwrap_or("")
                .to_string(),
            proxy_socks: sp
                .and_then(|v| v.get("socks").and_then(Value::as_str))
                .unwrap_or("")
                .to_string(),
            proxy_pac_url: if nm_pac_url.is_empty() {
                sp.and_then(|v| v.get("pac_url").and_then(Value::as_str))
                    .unwrap_or("")
                    .to_string()
            } else {
                nm_pac_url
            },
        })
    })
}

pub fn apply_profile_config(cfg: &NetworkProfileConfig) -> Result<(), String> {
    let rt = runtime().map_err(|e| e.to_string())?;
    let cfg = cfg.clone();
    rt.block_on(async move {
        let conn = crate::shared::dbus::system_connection()
            .await
            .map_err(|e| e.to_string())?;
        let settings_proxy = zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager/Settings",
            "org.freedesktop.NetworkManager.Settings",
        )
        .await
        .map_err(|e| e.to_string())?;
        let conn_path: zbus::zvariant::OwnedObjectPath = settings_proxy
            .call("GetConnectionByUuid", &(cfg.uuid.as_str(),))
            .await
            .map_err(|e| e.to_string())?;
        let cp = zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            conn_path.as_str(),
            "org.freedesktop.NetworkManager.Settings.Connection",
        )
        .await
        .map_err(|e| e.to_string())?;
        let existing: NmSettingsMap = cp
            .call("GetSettings", &())
            .await
            .map_err(|e| e.to_string())?;

        use zbus::zvariant::Value as ZVal;
        let mut updated: std::collections::HashMap<
            String,
            std::collections::HashMap<String, ZVal<'_>>,
        > = std::collections::HashMap::new();
        for (sec, map) in existing {
            let mut inner = std::collections::HashMap::new();
            for (k, v) in map {
                inner.insert(k, ZVal::from(v));
            }
            updated.insert(sec, inner);
        }

        // IPv4
        let ip4_sec = updated.entry("ipv4".to_string()).or_default();
        let m4 = if cfg.ipv4_method.is_empty() {
            "auto"
        } else {
            cfg.ipv4_method.as_str()
        };
        ip4_sec.insert("method".to_string(), ZVal::from(m4.to_string()));
        ip4_sec.remove("addresses");
        if m4 == "manual" {
            let addrs: Vec<std::collections::HashMap<String, ZVal<'_>>> =
                parse_cidr_list_v4(&cfg.ipv4_addresses)
                    .into_iter()
                    .map(|(ip, pfx)| {
                        let mut d = std::collections::HashMap::new();
                        d.insert("address".to_string(), ZVal::from(ip.to_string()));
                        d.insert("prefix".to_string(), ZVal::from(pfx));
                        d
                    })
                    .collect();
            if addrs.is_empty() {
                return Err(
                    "Static IPv4 requires at least one address/prefix (e.g. 192.168.1.50/24)"
                        .into(),
                );
            }
            ip4_sec.insert("address-data".to_string(), ZVal::from(addrs));
            if !cfg.ipv4_gateway.trim().is_empty() {
                let gw: std::net::Ipv4Addr = cfg
                    .ipv4_gateway
                    .trim()
                    .parse()
                    .map_err(|_| "Invalid IPv4 gateway".to_string())?;
                ip4_sec.insert("gateway".to_string(), ZVal::from(gw.to_string()));
            } else {
                ip4_sec.remove("gateway");
            }
        } else {
            ip4_sec.remove("address-data");
            ip4_sec.remove("gateway");
        }
        let dns4: Vec<u32> = cfg
            .ipv4_dns
            .split([',', ';', ' '])
            .filter_map(|s| s.trim().parse::<std::net::Ipv4Addr>().ok())
            .map(|ip| u32::from_ne_bytes(ip.octets()))
            .collect();
        if dns4.is_empty() {
            ip4_sec.remove("dns");
        } else {
            ip4_sec.insert("dns".to_string(), ZVal::from(dns4));
        }
        let routes4: Vec<std::collections::HashMap<String, ZVal<'_>>> =
            parse_route_list_v4(&cfg.ipv4_routes)
                .into_iter()
                .map(|(dest, pfx, nh, metric)| {
                    let mut d = std::collections::HashMap::new();
                    d.insert("dest".to_string(), ZVal::from(dest));
                    d.insert("prefix".to_string(), ZVal::from(pfx));
                    if !nh.is_empty() {
                        d.insert("next-hop".to_string(), ZVal::from(nh));
                    }
                    d.insert("metric".to_string(), ZVal::from(metric));
                    d
                })
                .collect();
        if routes4.is_empty() {
            ip4_sec.remove("route-data");
        } else {
            ip4_sec.insert("route-data".to_string(), ZVal::from(routes4));
        }

        // IPv6
        let ip6_sec = updated.entry("ipv6".to_string()).or_default();
        let m6 = if cfg.ipv6_method.is_empty() {
            "auto"
        } else {
            cfg.ipv6_method.as_str()
        };
        ip6_sec.insert("method".to_string(), ZVal::from(m6.to_string()));
        ip6_sec.remove("addresses");
        if m6 == "manual" {
            let addrs: Vec<std::collections::HashMap<String, ZVal<'_>>> =
                parse_cidr_list_v6(&cfg.ipv6_addresses)
                    .into_iter()
                    .map(|(ip, pfx)| {
                        let mut d = std::collections::HashMap::new();
                        d.insert("address".to_string(), ZVal::from(ip.to_string()));
                        d.insert("prefix".to_string(), ZVal::from(pfx));
                        d
                    })
                    .collect();
            if !addrs.is_empty() {
                ip6_sec.insert("address-data".to_string(), ZVal::from(addrs));
            }
            if !cfg.ipv6_gateway.trim().is_empty() {
                let gw: std::net::Ipv6Addr = cfg
                    .ipv6_gateway
                    .trim()
                    .parse()
                    .map_err(|_| "Invalid IPv6 gateway".to_string())?;
                ip6_sec.insert("gateway".to_string(), ZVal::from(gw.to_string()));
            } else {
                ip6_sec.remove("gateway");
            }
        } else {
            ip6_sec.remove("address-data");
            ip6_sec.remove("gateway");
        }
        let dns6: Vec<Vec<u8>> = cfg
            .ipv6_dns
            .split([',', ';', ' '])
            .filter_map(|s| s.trim().parse::<std::net::Ipv6Addr>().ok())
            .map(|ip| ip.octets().to_vec())
            .collect();
        if dns6.is_empty() {
            ip6_sec.remove("dns");
        } else {
            ip6_sec.insert("dns".to_string(), ZVal::from(dns6));
        }

        // Proxy (NM D-Bus proxy setting + local manual HTTP/HTTPS/SOCKS store)
        let proxy_sec = updated.entry("proxy".to_string()).or_default();
        if cfg.proxy_mode == "pac" && !cfg.proxy_pac_url.trim().is_empty() {
            proxy_sec.insert("method".to_string(), ZVal::from(1i32));
            proxy_sec.insert(
                "pac-url".to_string(),
                ZVal::from(cfg.proxy_pac_url.trim().to_string()),
            );
        } else {
            proxy_sec.insert("method".to_string(), ZVal::from(0i32));
            proxy_sec.remove("pac-url");
        }
        save_manual_proxy_entry(&cfg.uuid, &cfg);

        cp.call::<_, _, ()>("Update", &(updated,))
            .await
            .map_err(|e| e.to_string())?;

        // Re-activate if currently active so kernel/NM applies new IP/DNS/routes immediately.
        if let Ok(nm) = NetworkManager::new().await {
            let _ = nm
                .connect_by_uuid(&cfg.uuid, ConnectByUuidConfig::default())
                .await;
        }
        Ok(())
    })
}

#[cfg(test)]
#[path = "../../test/network/tests.rs"]
mod tests;
