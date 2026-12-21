use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use zbus::interface;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TrayPixmap {
    pub width: i32,
    pub height: i32,
    /// Premultiplied/unpremultiplied straight RGBA8 bytes (`width * height * 4`).
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TrayEntry {
    pub id: String,
    pub title: String,
    pub icon_name: String,
    pub icon_theme_path: String,
    pub icon_pixmap: Option<TrayPixmap>,
    pub tooltip: String,
    pub tooltip_description: String,
    pub bus_name: String,
    pub object_path: String,
    pub menu_path: String,
    pub has_menu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TrayMenuNode {
    pub id: i32,
    pub label: String,
    pub icon_name: String,
    pub icon_data_png: Vec<u8>,
    pub is_separator: bool,
    pub has_submenu: bool,
    pub enabled: bool,
    pub visible: bool,
    pub button_type: i32,
    /// `0` = unchecked (`Qt.Unchecked`), `1` = partial (`Qt.PartiallyChecked`), `2` = checked (`Qt.Checked`).
    pub check_state: i32,
    pub children: Vec<TrayMenuNode>,
}

pub fn clean_systray_menu_text(raw: &str) -> String {
    let mut s = raw;
    if let Some(rest) = s.strip_prefix(":/// ") {
        s = rest;
    }
    s.replace('_', "").trim().to_owned()
}

pub fn systray_menu_is_image_icon(icon_source: &str) -> bool {
    icon_source.contains('/') || icon_source.contains('.')
}

pub fn systray_menu_chevron(expanded: bool) -> &'static str {
    if expanded { "\u{25BE}" } else { "\u{25B8}" }
}

enum TrayDbusCmd {
    Activate {
        bus_name: String,
        object_path: String,
    },
    FetchMenu {
        bus_name: String,
        menu_path: String,
        parent_id: i32,
        reply: tokio::sync::oneshot::Sender<Vec<TrayMenuNode>>,
    },
    TriggerMenuItem {
        bus_name: String,
        menu_path: String,
        item_id: i32,
    },
}

static TRAY_DBUS_TX: OnceLock<tokio::sync::mpsc::UnboundedSender<TrayDbusCmd>> = OnceLock::new();

#[derive(Clone, Debug, PartialEq, Eq)]
struct SniRegistration {
    raw: String,
    bus_name: String,
    object_path: String,
}

pub fn dedup_tray_entries(raw: &[TrayEntry]) -> Vec<TrayEntry> {
    let mut seen_ids = HashSet::new();
    let mut seen_apps = HashSet::new();
    let mut unique = Vec::with_capacity(raw.len());

    for item in raw {
        let app_key = if !item.id.is_empty() {
            item.id.clone()
        } else {
            format!("{}::{}", item.title, item.icon_name)
        };
        if !item.id.is_empty() && seen_ids.contains(&item.id) {
            continue;
        }
        let identity_key = if !item.title.is_empty() && !item.icon_name.is_empty() {
            format!("{}::{}", item.title, item.icon_name)
        } else {
            app_key
        };
        if seen_apps.contains(&identity_key) {
            continue;
        }
        if !item.id.is_empty() {
            seen_ids.insert(item.id.clone());
        }
        seen_apps.insert(identity_key);
        unique.push(item.clone());
    }
    unique
}

pub fn is_item_hidden(item: &TrayEntry, hidden_ids: &[String]) -> bool {
    hidden_ids.contains(&item.id) || (!item.title.is_empty() && hidden_ids.contains(&item.title))
}

pub fn split_systray_items<'a>(
    items: &'a [TrayEntry],
    hidden_ids: &[String],
) -> (Vec<&'a TrayEntry>, Vec<&'a TrayEntry>) {
    let mut visible = Vec::new();
    let mut overflow = Vec::new();
    for item in items {
        if is_item_hidden(item, hidden_ids) {
            overflow.push(item);
        } else {
            visible.push(item);
        }
    }
    (visible, overflow)
}

/// items; the user asked for drag-reordering inside the expanded overflow
/// popup. Pure logic, unit-tested (`reorder_*` tests).
///
/// Moves `dragged` into the slot `target` occupied, symmetrically for left
/// and right drags. Unknown targets append `dragged` at the end. Returns false
/// when nothing changes (empty/same id, or a dragged id that is not part of
/// the order yet).
pub fn reorder_systray_ids(order: &mut Vec<String>, dragged: &str, target: &str) -> bool {
    if dragged.is_empty() || dragged == target {
        return false;
    }
    let Some(from) = order.iter().position(|id| id == dragged) else {
        return false;
    };
    // Capture the target's index BEFORE removing `dragged`. When the target
    // sat after `dragged` the removal shifts it one slot left, so inserting at
    // this ORIGINAL index lands `dragged` exactly where the target was. (The
    // old "insert at the post-removal position" snapped a rightward drag back
    // onto its own start — a no-op for adjacent items.)
    let target_at = order.iter().position(|id| id == target);
    order.remove(from);
    match target_at {
        Some(to) => {
            order.insert(to, dragged.to_owned());
            true
        }
        None => {
            order.push(dragged.to_owned());
            true
        }
    }
}

/// Applies the persisted order to an overflow list: ids present in `order`
/// follow it; ids absent from `order` keep their original relative order at
/// the end (stable sort, first element breaks ties on position only).
pub fn order_systray_overflow<T, F>(overflow: Vec<T>, order: &[String], id_of: F) -> Vec<T>
where
    F: Fn(&T) -> &str,
{
    let mut indexed: Vec<(usize, T)> = overflow.into_iter().enumerate().collect();
    indexed.sort_by_key(|(_, entry)| {
        order
            .iter()
            .position(|id| id == id_of(entry))
            .unwrap_or(usize::MAX)
    });
    indexed.into_iter().map(|(_, entry)| entry).collect()
}

pub fn resolve_tray_icon_name(icon_name: &str) -> String {
    if icon_name.contains("spotify") {
        "spotify-client".to_owned()
    } else {
        icon_name.to_owned()
    }
}

pub fn format_tray_tooltip(tooltip_title: &str, title: &str, description: &str) -> String {
    let primary = if !tooltip_title.is_empty() {
        tooltip_title
    } else {
        title
    };
    if primary.is_empty() {
        description.to_owned()
    } else if description.is_empty() {
        primary.to_owned()
    } else {
        format!("{primary}\n{description}")
    }
}

pub fn parse_sni_target(raw: &str, sender: Option<&str>) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('/') {
        let bus = sender?.trim();
        if bus.is_empty() {
            return None;
        }
        return Some((bus.to_owned(), trimmed.to_owned()));
    }
    if let Some((bus, rest)) = trimmed.split_once('/') {
        if bus.is_empty() {
            return None;
        }
        return Some((bus.to_owned(), format!("/{rest}")));
    }
    Some((trimmed.to_owned(), "/StatusNotifierItem".to_owned()))
}

/// Converts network-order ARGB32 SNI `IconPixmap` entries, choosing the largest size.
pub fn decode_largest_argb32_pixmap(pixmaps: &[(i32, i32, Vec<u8>)]) -> Option<TrayPixmap> {
    let best = pixmaps
        .iter()
        .filter(|(w, h, bytes)| {
            *w > 0
                && *h > 0
                && usize::try_from(*w)
                    .ok()
                    .and_then(|uw| uw.checked_mul(*h as usize))
                    .and_then(|px| px.checked_mul(4))
                    == Some(bytes.len())
        })
        .max_by_key(|(w, h, _)| i64::from(*w) * i64::from(*h))?;

    let mut rgba = Vec::with_capacity(best.2.len());
    for argb in best.2.chunks_exact(4) {
        rgba.push(argb[1]);
        rgba.push(argb[2]);
        rgba.push(argb[3]);
        rgba.push(argb[0]);
    }
    Some(TrayPixmap {
        width: best.0,
        height: best.1,
        rgba,
    })
}

fn unwrap_variant<'a>(v: &'a Value<'a>) -> &'a Value<'a> {
    let mut cur = v;
    while let Value::Value(inner) = cur {
        cur = inner;
    }
    cur
}

fn val_str(v: &Value<'_>) -> Option<String> {
    match unwrap_variant(v) {
        Value::Str(s) => Some(s.as_str().to_owned()),
        _ => None,
    }
}

fn val_bool(v: &Value<'_>) -> Option<bool> {
    match unwrap_variant(v) {
        Value::Bool(b) => Some(*b),
        _ => None,
    }
}

fn val_i32(v: &Value<'_>) -> Option<i32> {
    match unwrap_variant(v) {
        Value::I32(n) => Some(*n),
        Value::U32(n) => i32::try_from(*n).ok(),
        Value::I64(n) => i32::try_from(*n).ok(),
        _ => None,
    }
}

fn val_bytes(v: &Value<'_>) -> Vec<u8> {
    match unwrap_variant(v) {
        Value::Array(arr) => arr
            .iter()
            .filter_map(|el| match unwrap_variant(el) {
                Value::U8(b) => Some(*b),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

pub fn parse_dbusmenu_node(value: &Value<'_>) -> Option<TrayMenuNode> {
    let st = match unwrap_variant(value) {
        Value::Structure(s) => s,
        _ => return None,
    };
    let fields = st.fields();
    if fields.len() < 3 {
        return None;
    }
    let id = val_i32(&fields[0])?;

    let mut label = String::new();
    let mut icon_name = String::new();
    let mut icon_data_png = Vec::new();
    let mut is_separator = false;
    let mut has_submenu = false;
    let mut enabled = true;
    let mut visible = true;
    let mut button_type = 0;
    let mut check_state = 0;

    if let Value::Dict(dict) = unwrap_variant(&fields[1]) {
        for (k_val, v_val) in dict.iter() {
            let Some(k) = val_str(k_val) else {
                continue;
            };
            match k.as_str() {
                "label" => label = val_str(v_val).unwrap_or_default(),
                "icon-name" => icon_name = val_str(v_val).unwrap_or_default(),
                "icon-data" => icon_data_png = val_bytes(v_val),
                "type" => is_separator = val_str(v_val).as_deref() == Some("separator"),
                "children-display" => {
                    has_submenu = val_str(v_val).as_deref() == Some("submenu");
                }
                "enabled" => enabled = val_bool(v_val).unwrap_or(true),
                "visible" => visible = val_bool(v_val).unwrap_or(true),
                "toggle-type" => {
                    button_type = match val_str(v_val).as_deref() {
                        Some("checkmark") => 1,
                        Some("radio") => 2,
                        _ => 0,
                    };
                }
                "toggle-state" => {
                    check_state = match val_i32(v_val).unwrap_or(0) {
                        1 => 2,
                        v if v < 0 => 1,
                        _ => 0,
                    };
                }
                _ => {}
            }
        }
    }

    let mut children = Vec::new();
    if let Value::Array(arr) = unwrap_variant(&fields[2]) {
        for child_val in arr.iter() {
            if let Some(child) = parse_dbusmenu_node(child_val) {
                children.push(child);
            }
        }
    }
    if !children.is_empty() {
        has_submenu = true;
    }

    Some(TrayMenuNode {
        id,
        label,
        icon_name,
        icon_data_png,
        is_separator,
        has_submenu,
        enabled,
        visible,
        button_type,
        check_state,
        children,
    })
}

async fn query_sni_entry(conn: &zbus::Connection, reg: &SniRegistration) -> Option<TrayEntry> {
    let proxy = zbus::Proxy::new(
        conn,
        reg.bus_name.as_str(),
        reg.object_path.as_str(),
        "org.freedesktop.DBus.Properties",
    )
    .await
    .ok()?;
    let props: HashMap<String, OwnedValue> = proxy
        .call_method("GetAll", &("org.kde.StatusNotifierItem",))
        .await
        .ok()?
        .body()
        .deserialize()
        .ok()?;

    let id = props
        .get("Id")
        .and_then(|v| String::try_from(v.clone()).ok())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| reg.raw.clone());
    let title = props
        .get("Title")
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default();
    let icon_name = props
        .get("IconName")
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default();
    let icon_theme_path = props
        .get("IconThemePath")
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default();
    let pixmaps: Vec<(i32, i32, Vec<u8>)> = props
        .get("IconPixmap")
        .and_then(|v| Vec::<(i32, i32, Vec<u8>)>::try_from(v.clone()).ok())
        .unwrap_or_default();
    let icon_pixmap = decode_largest_argb32_pixmap(&pixmaps);

    let (tt_title, tt_desc) = props
        .get("ToolTip")
        .and_then(|v| {
            <(String, Vec<(i32, i32, Vec<u8>)>, String, String)>::try_from(v.clone()).ok()
        })
        .map(|(_, _, t, d)| (t, d))
        .unwrap_or_default();

    let menu_path = props
        .get("Menu")
        .and_then(|v| OwnedObjectPath::try_from(v.clone()).ok())
        .map(|p| p.to_string())
        .unwrap_or_default();
    let has_menu = !menu_path.is_empty() && menu_path != "/";

    let fallback = build_entries(std::slice::from_ref(&reg.raw), &[])
        .into_iter()
        .next();
    let resolved_icon = if !icon_name.is_empty() {
        icon_name
    } else if icon_pixmap.is_none() {
        fallback
            .as_ref()
            .map(|e| e.icon_name.clone())
            .unwrap_or_default()
    } else {
        String::new()
    };
    let resolved_title = if !title.is_empty() {
        title
    } else {
        fallback.map(|e| e.tooltip).unwrap_or_else(|| id.clone())
    };
    let tooltip = if !tt_title.is_empty() {
        tt_title
    } else {
        resolved_title.clone()
    };

    Some(TrayEntry {
        id,
        title: resolved_title,
        icon_name: resolved_icon,
        icon_theme_path,
        icon_pixmap,
        tooltip,
        tooltip_description: tt_desc,
        bus_name: reg.bus_name.clone(),
        object_path: reg.object_path.clone(),
        menu_path,
        has_menu,
    })
}

type RawDbusMenuRoot = (u32, (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>));

fn parse_dbusmenu_root_children(raw_children: Vec<OwnedValue>) -> Vec<TrayMenuNode> {
    raw_children
        .into_iter()
        .filter_map(|child| {
            let val: Value<'_> = child.into();
            parse_dbusmenu_node(&val)
        })
        .collect()
}

async fn query_dbusmenu_children(
    conn: &zbus::Connection,
    bus_name: &str,
    menu_path: &str,
    parent_id: i32,
) -> Vec<TrayMenuNode> {
    let Ok(Ok(proxy)) = tokio::time::timeout(
        std::time::Duration::from_millis(800),
        zbus::Proxy::new(conn, bus_name, menu_path, "com.canonical.dbusmenu"),
    )
    .await
    else {
        return Vec::new();
    };
    let _ = tokio::time::timeout(
        std::time::Duration::from_millis(400),
        proxy.call_method("AboutToShow", &(parent_id,)),
    )
    .await;
    let Ok(Ok(reply)) = tokio::time::timeout(
        std::time::Duration::from_millis(800),
        proxy.call_method("GetLayout", &(parent_id, -1i32, Vec::<String>::new())),
    )
    .await
    else {
        return Vec::new();
    };
    if let Ok((_, (_, _, raw_children))) = reply.body().deserialize::<RawDbusMenuRoot>() {
        return parse_dbusmenu_root_children(raw_children);
    }
    if let Ok((_, root_ov)) = reply.body().deserialize::<(u32, OwnedValue)>() {
        return parse_dbusmenu_node(&root_ov)
            .map(|node| node.children)
            .unwrap_or_default();
    }
    Vec::new()
}

struct StatusNotifierWatcher {
    items: Arc<Mutex<Vec<SniRegistration>>>,
    refresh_tx: tokio::sync::mpsc::UnboundedSender<()>,
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl StatusNotifierWatcher {
    async fn register_status_notifier_item(
        &mut self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        service: &str,
    ) {
        let sender = header.sender().map(|s| s.as_str());
        let Some((bus_name, object_path)) = parse_sni_target(service, sender) else {
            return;
        };
        let raw = if service.starts_with('/') {
            format!("{bus_name}{object_path}")
        } else {
            service.trim().to_owned()
        };
        if let Ok(mut list) = self.items.lock()
            && !list
                .iter()
                .any(|e| e.bus_name == bus_name && e.object_path == object_path)
        {
            list.push(SniRegistration {
                raw,
                bus_name,
                object_path,
            });
        }
        let _ = self.refresh_tx.send(());
    }

    async fn register_status_notifier_host(&mut self, _service: &str) {}

    #[zbus(property)]
    async fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items
            .lock()
            .map(|l| l.iter().map(|e| e.raw.clone()).collect())
            .unwrap_or_default()
    }

    #[zbus(property)]
    async fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn protocol_version(&self) -> i32 {
        0
    }
}

pub fn activate_item(bus_name: &str, object_path: &str) {
    if bus_name.is_empty() || object_path.is_empty() {
        return;
    }
    if let Some(tx) = TRAY_DBUS_TX.get() {
        let _ = tx.send(TrayDbusCmd::Activate {
            bus_name: bus_name.to_owned(),
            object_path: object_path.to_owned(),
        });
    }
}

pub fn fetch_dbusmenu(
    bus_name: &str,
    menu_path: &str,
    parent_id: i32,
) -> tokio::sync::oneshot::Receiver<Vec<TrayMenuNode>> {
    let (reply, rx) = tokio::sync::oneshot::channel();
    if bus_name.is_empty() || menu_path.is_empty() {
        let _ = reply.send(Vec::new());
        return rx;
    }
    if let Some(tx) = TRAY_DBUS_TX.get() {
        let _ = tx.send(TrayDbusCmd::FetchMenu {
            bus_name: bus_name.to_owned(),
            menu_path: menu_path.to_owned(),
            parent_id,
            reply,
        });
    } else {
        let _ = reply.send(Vec::new());
    }
    rx
}

pub fn trigger_dbusmenu_item(bus_name: &str, menu_path: &str, item_id: i32) {
    if bus_name.is_empty() || menu_path.is_empty() {
        return;
    }
    if let Some(tx) = TRAY_DBUS_TX.get() {
        let _ = tx.send(TrayDbusCmd::TriggerMenuItem {
            bus_name: bus_name.to_owned(),
            menu_path: menu_path.to_owned(),
            item_id,
        });
    }
}

pub fn build_entries(sni_services: &[String], running_classes: &[String]) -> Vec<TrayEntry> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();

    for svc in sni_services {
        let lower = svc.to_lowercase();
        let (icon, tip) = if lower.contains("keepass") {
            ("org.keepassxc.KeePassXC", "KeePassXC")
        } else if lower.contains("steam") {
            ("steam", "Steam")
        } else if lower.contains("disc") || lower.contains("vesk") {
            ("discord", "Discord")
        } else if lower.contains("telegr") {
            ("telegram", "Telegram")
        } else if lower.contains("tailscale") {
            ("network-vpn-symbolic", "Tailscale")
        } else {
            ("application-x-executable", svc.as_str())
        };
        if seen.insert(tip.to_string()) {
            entries.push(TrayEntry {
                id: svc.clone(),
                title: tip.to_string(),
                icon_name: icon.to_string(),
                tooltip: tip.to_string(),
                ..TrayEntry::default()
            });
        }
    }

    let known = [
        ("keepass", "org.keepassxc.KeePassXC", "KeePassXC"),
        ("steam", "steam", "Steam"),
        ("disc", "discord", "Discord"),
        ("telegr", "telegram", "Telegram"),
    ];
    for cls in running_classes {
        let low = cls.to_lowercase();
        for (needle, icon, tip) in known {
            if low.contains(needle) && seen.insert(tip.to_string()) {
                entries.push(TrayEntry {
                    id: tip.to_lowercase(),
                    title: tip.to_string(),
                    icon_name: icon.to_string(),
                    tooltip: tip.to_string(),
                    ..TrayEntry::default()
                });
            }
        }
    }

    if std::path::Path::new("/sys/class/net/tailscale0").exists()
        && seen.insert("Tailscale".to_string())
    {
        entries.push(TrayEntry {
            id: "tailscale".to_string(),
            title: "Tailscale".to_string(),
            icon_name: "network-vpn-symbolic".to_string(),
            tooltip: "Tailscale Active".to_string(),
            ..TrayEntry::default()
        });
    }

    entries
}

pub fn start_sni_watcher(wake: crate::shell::event_pipe::EventPipe) -> Receiver<Vec<TrayEntry>> {
    let (tx, rx) = mpsc::channel();
    let tx_bg = tx;
    let (dbus_tx, mut dbus_rx) = tokio::sync::mpsc::unbounded_channel();
    let _ = TRAY_DBUS_TX.set(dbus_tx);

    thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };

        rt.block_on(async move {
            let items = Arc::new(Mutex::new(Vec::<SniRegistration>::new()));
            let (refresh_tx, mut refresh_rx) = tokio::sync::mpsc::unbounded_channel();
            let watcher = StatusNotifierWatcher {
                items: Arc::clone(&items),
                refresh_tx: refresh_tx.clone(),
            };

            let Ok(conn) = crate::shared::dbus::session_connection().await else {
                return;
            };
            if conn
                .object_server()
                .at("/StatusNotifierWatcher", watcher)
                .await
                .is_err()
            {
                return;
            }
            if conn
                .request_name("org.kde.StatusNotifierWatcher")
                .await
                .is_ok()
            {
                println!("[WiredOS] org.kde.StatusNotifierWatcher D-Bus active");
            }

            // Watch NameOwnerChanged to prune exited SNI apps
            let conn_names = conn.clone();
            let items_names = Arc::clone(&items);
            let refresh_names = refresh_tx.clone();
            tokio::spawn(async move {
                use futures_util::StreamExt;
                let Ok(rule) = zbus::MatchRule::builder()
                    .msg_type(zbus::message::Type::Signal)
                    .interface("org.freedesktop.DBus")
                    .and_then(|b| b.member("NameOwnerChanged"))
                    .map(|b| b.build())
                else {
                    return;
                };
                let Ok(mut stream) =
                    zbus::MessageStream::for_match_rule(rule, &conn_names, None).await
                else {
                    return;
                };
                while let Some(Ok(msg)) = stream.next().await {
                    if let Ok((name, old_owner, new_owner)) =
                        msg.body().deserialize::<(String, String, String)>()
                        && !old_owner.is_empty()
                        && new_owner.is_empty()
                    {
                        let removed = items_names
                            .lock()
                            .map(|mut l| {
                                let before = l.len();
                                l.retain(|r| r.bus_name != name);
                                l.len() != before
                            })
                            .unwrap_or(false);
                        if removed {
                            let _ = refresh_names.send(());
                        }
                    }
                }
            });

            // Command executor for Activate / GetLayout / Event
            let conn_cmds = conn.clone();
            tokio::spawn(async move {
                while let Some(cmd) = dbus_rx.recv().await {
                    match cmd {
                        TrayDbusCmd::Activate {
                            bus_name,
                            object_path,
                        } => {
                            if let Ok(p) = zbus::Proxy::new(
                                &conn_cmds,
                                bus_name.as_str(),
                                object_path.as_str(),
                                "org.kde.StatusNotifierItem",
                            )
                            .await
                            {
                                let _ = p.call_method("Activate", &(0i32, 0i32)).await;
                            }
                        }
                        TrayDbusCmd::FetchMenu {
                            bus_name,
                            menu_path,
                            parent_id,
                            reply,
                        } => {
                            let nodes = query_dbusmenu_children(
                                &conn_cmds, &bus_name, &menu_path, parent_id,
                            )
                            .await;
                            let _ = reply.send(nodes);
                        }
                        TrayDbusCmd::TriggerMenuItem {
                            bus_name,
                            menu_path,
                            item_id,
                        } => {
                            if let Ok(p) = zbus::Proxy::new(
                                &conn_cmds,
                                bus_name.as_str(),
                                menu_path.as_str(),
                                "com.canonical.dbusmenu",
                            )
                            .await
                            {
                                let _ = p
                                    .call_method(
                                        "Event",
                                        &(item_id, "clicked", Value::I32(0), 0u32),
                                    )
                                    .await;
                            }
                        }
                    }
                }
            });

            // Refresh loop resolving live SNI properties. Every batch wakes the
            // GLib main loop through the self-pipe so the UI pump is
            // event-driven (no idle polling).
            let _ = tx_bg.send(build_entries(&[], &[]));
            wake.notify();
            loop {
                tokio::select! {
                    Some(()) = refresh_rx.recv() => {},
                    _ = tokio::time::sleep(std::time::Duration::from_secs(5)) => {},
                }
                let regs = items.lock().map(|l| l.clone()).unwrap_or_default();
                if regs.is_empty() {
                    continue;
                }
                let mut entries = Vec::with_capacity(regs.len());
                for reg in &regs {
                    if let Some(entry) = query_sni_entry(&conn, reg).await {
                        entries.push(entry);
                    }
                }
                let _ = tx_bg.send(dedup_tray_entries(&entries));
                wake.notify();
            }
        });
    });

    rx
}

#[cfg(test)]
#[path = "../../test/tray/tests.rs"]
mod tests;
