//! panel (title, bypassed status, open/refresh actions, bypass toggle) +
//! loading, 10 s poll while available).
//!
//! Backend: daemon RPC `easyeffects.state` / `easyeffects.refresh` /
//! `easyeffects.bypass.set` / `easyeffects.preset.load` / `easyeffects.open`
//! over the existing `crate::backend` bridge (native `src/easyeffects.rs`
//! service on the daemon side — D-Bus + `GSettings` + rc file + preset dirs,
//! zero third-party CLI). `easyeffects.state` is broadcast by the daemon on
//! every mutation and pushed on subscribe, mirroring `NetworkService`.

use crate::shell::icons;
use crate::surfaces::network::wifi::{ActionButton, ToggleSwitch};
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Box, FlowBox, Label, Orientation, ScrolledWindow};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// Shared panel state — the Rust counterpart of the `EasyEffectsService`
#[derive(Default)]
struct EfUi {
    /// `EasyEffectsService.available`
    available: bool,
    /// `EasyEffectsService.bypassed`
    bypassed: bool,
    /// Set once the first `easyeffects.state` payload arrived; drives the
    /// toggle snap-vs-animate contract in `render`.
    loaded: bool,
    /// `EasyEffectsService.outputPresets`
    output_presets: Vec<String>,
    /// `EasyEffectsService.inputPresets`
    input_presets: Vec<String>,
    /// `EasyEffectsService.activeOutputPreset`
    active_output: String,
    /// `EasyEffectsService.activeInputPreset`
    active_input: String,
}

/// Long-lived handles shared by the render function and every async callback.
struct PanelHandles {
    ui: Rc<RefCell<EfUi>>,
    /// Presets column (`presetsColumn`, spacing 12) — rebuilt on render.
    content: Box,
    /// Titlebar status text (`bypassed ? effects.bypassed : ""`).
    status_label: Label,
    toggle: Rc<ToggleSwitch>,
    open: Rc<ActionButton>,
    refresh: Rc<ActionButton>,
    /// `EasyEffectsService.pollTimer` — 10 s poll while available
    /// (0 Hz at rest / when unavailable).
    poll: Rc<RefCell<Option<glib::SourceId>>>,
}

/// Applies an `easyeffects.state` / `easyeffects.refresh` / mutation response
/// payload (`EasyEffectsService` fields the panel binds to).
fn apply_state(ui: &mut EfUi, state: &serde_json::Value) {
    let bool_field = |key: &str| {
        state
            .get(key)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };
    let str_field = |key: &str| {
        state
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let list_field = |key: &str| {
        state
            .get(key)
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .filter(|name| !name.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<String>>()
            })
            .unwrap_or_default()
    };
    ui.available = bool_field("available");
    ui.bypassed = bool_field("bypassed");
    ui.loaded = true;
    ui.output_presets = list_field("outputPresets");
    ui.input_presets = list_field("inputPresets");
    ui.active_output = str_field("activeOutputPreset");
    ui.active_input = str_field("activeInputPreset");
}

/// `EasyEffectsService.initialize` — fetch the current state.
fn fetch_state(p: &Rc<PanelHandles>) {
    let p = Rc::clone(p);
    crate::shell::backend::async_call("easyeffects.state", serde_json::json!({}), move |result| {
        if let Ok(state) = result {
            apply_state(&mut p.ui.borrow_mut(), &state);
            render(&p);
        }
    });
}

/// `EasyEffectsService.setBypass` via `easyeffects.bypass.set`; the daemon
/// broadcasts the new state to every subscriber.
fn set_bypass(p: &Rc<PanelHandles>, enabled: bool) {
    let p = Rc::clone(p);
    crate::shell::backend::async_call(
        "easyeffects.bypass.set",
        serde_json::json!({ "enabled": enabled }),
        move |result| {
            if let Ok(state) = result {
                apply_state(&mut p.ui.borrow_mut(), &state);
                render(&p);
            }
        },
    );
}

/// `EasyEffectsService.loadOutputPreset` / `loadInputPreset` — optimistic
/// then the daemon response/broadcast confirms.
fn load_preset(p: &Rc<PanelHandles>, name: &str, preset_type: &str) {
    let name = name.to_string();
    let preset_type = preset_type.to_string();
    {
        let mut ui = p.ui.borrow_mut();
        if preset_type == "input" {
            name.clone_into(&mut ui.active_input);
        } else {
            name.clone_into(&mut ui.active_output);
        }
    }
    render(p);
    let p = Rc::clone(p);
    crate::shell::backend::async_call(
        "easyeffects.preset.load",
        serde_json::json!({ "name": name, "presetType": preset_type }),
        move |result| {
            if let Ok(state) = result {
                apply_state(&mut p.ui.borrow_mut(), &state);
                render(&p);
            }
        },
    );
}

/// `EasyEffectsService.pollTimer` — re-poll every 10 s while `EasyEffects`
/// is available; the callback re-arms itself, so the poll is 0 Hz at rest.
fn start_poll(p: &Rc<PanelHandles>) {
    if p.poll.borrow().is_some() {
        return;
    }
    let p2 = Rc::clone(p);
    let id = glib::timeout_add_local(Duration::from_secs(10), move || {
        if !p2.ui.borrow().available {
            *p2.poll.borrow_mut() = None;
            return glib::ControlFlow::Break;
        }
        fetch_state(&p2);
        glib::ControlFlow::Continue
    });
    *p.poll.borrow_mut() = Some(id);
}

fn render(p: &Rc<PanelHandles>) {
    let ui = p.ui.borrow();
    // "bypassed" text, hidden otherwise.
    let bypassed = ui.bypassed;
    let status_text = if bypassed {
        crate::shell::i18n::t("effects.bypassed")
    } else {
        String::new()
    };
    p.status_label.set_text(&status_text);
    p.status_label.set_visible(bypassed);
    // available; checked = !bypassed. Snap on first render (no state yet),
    // animate afterwards — same contract as the wifi/bluetooth toggles.
    p.toggle.area.set_visible(ui.available);
    p.toggle.set_checked(!ui.bypassed, ui.loaded);
    p.open.rect.overlay.set_visible(ui.available);
    p.refresh.rect.overlay.set_visible(ui.available);
    // Poll lifecycle (`EasyEffectsService.pollTimer`).
    let available = ui.available;
    let output_presets = ui.output_presets.clone();
    let input_presets = ui.input_presets.clone();
    let active_output = ui.active_output.clone();
    let active_input = ui.active_input.clone();
    drop(ui);
    if available {
        start_poll(p);
    } else if let Some(id) = p.poll.borrow_mut().take() {
        id.remove();
    }

    while let Some(child) = p.content.first_child() {
        p.content.remove(&child);
    }
    if !available {
        let missing = Label::new(Some(&crate::shell::i18n::t("effects.not_installed")));
        missing.add_css_class("ef-panel-empty");
        missing.set_halign(gtk4::Align::Center);
        missing.set_margin_top(32);
        p.content.append(&missing);
        return;
    }
    if !output_presets.is_empty() {
        p.content
            .append(&preset_section(&output_presets, "output", p));
    }
    if !input_presets.is_empty() {
        p.content
            .append(&preset_section(&input_presets, "input", p));
    }
    if output_presets.is_empty() && input_presets.is_empty() {
        let empty = Label::new(Some(&crate::shell::i18n::t("presets.no_presets")));
        empty.add_css_class("ef-panel-empty");
        empty.set_halign(gtk4::Align::Center);
        empty.set_margin_top(16);
        p.content.append(&empty);
    }
    if !active_output.is_empty() || !active_input.is_empty() {
        p.content
            .append(&active_section(&active_output, &active_input));
    }
}

/// (output/input sections are structurally identical).
fn preset_section(presets: &[String], preset_type: &str, p: &Rc<PanelHandles>) -> Box {
    let section = Box::new(Orientation::Vertical, 4);
    let label = Label::new(Some(&crate::shell::i18n::t(if preset_type == "input" {
        "effects.input_presets"
    } else {
        "effects.output_presets"
    })));
    label.add_css_class("ef-section-label");
    label.set_halign(gtk4::Align::Start);
    section.append(&label);

    // `Flow { spacing: 6 }` → FlowBox (no selection).
    let flow = FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_max_children_per_line(100);
    flow.set_row_spacing(6);
    flow.set_column_spacing(6);
    let active = if preset_type == "input" {
        p.ui.borrow().active_input.clone()
    } else {
        p.ui.borrow().active_output.clone()
    };
    for name in presets {
        let button = preset_button(p, name, &active, preset_type);
        flow.insert(&button, -1);
    }
    section.append(&flow);
    section
}

/// `radius(-4)`, sparkle reveal and bold text; inactive → common/focus hover
/// with `radius(4)`.
fn preset_button(
    p: &Rc<PanelHandles>,
    name: &str,
    active_preset: &str,
    preset_type: &str,
) -> gtk4::Button {
    let active = name == active_preset;
    let button = gtk4::Button::new();
    button.add_css_class("ef-preset");
    if active {
        button.add_css_class("active");
    }

    // `contentItem: Row { spacing: isActive ? 6 : 0; padding 12/12/6/6 }`.
    let row = Box::new(Orientation::Horizontal, if active { 6 } else { 0 });
    row.set_margin_start(12);
    row.set_margin_end(12);
    row.set_margin_top(6);
    row.set_margin_bottom(6);

    // width+opacity over `animDuration/3`; the GTK render rebuilds the row,
    // so the reveal is instant (documented deviation) with a CSS opacity
    // transition on the icon.
    let sparkle = Label::new(Some(icons::SPARKLE));
    sparkle.add_css_class("phosphor-icon");
    sparkle.add_css_class("ef-preset-icon");
    sparkle.set_visible(active);
    row.append(&sparkle);

    let text = Label::new(Some(name));
    text.add_css_class("ef-preset-text");
    text.set_ellipsize(pango::EllipsizeMode::End);
    row.append(&text);

    button.set_child(Some(&row));
    {
        let p = Rc::clone(p);
        let name = name.to_string();
        let preset_type = preset_type.to_string();
        button.connect_clicked(move |_| load_preset(&p, &name, &preset_type));
    }
    button
}

fn active_section(active_output: &str, active_input: &str) -> Box {
    let section = Box::new(Orientation::Vertical, 4);
    section.set_margin_top(16);
    let label = Label::new(Some(&crate::shell::i18n::t("common.active")));
    label.add_css_class("ef-section-label");
    label.set_halign(gtk4::Align::Start);
    section.append(&label);

    if !active_output.is_empty() {
        section.append(&active_row(icons::SPEAKER_HIGH, active_output));
    }
    if !active_input.is_empty() {
        section.append(&active_row(icons::MIC, active_input));
    }
    section
}

/// (spacing 16, icon 14px `overprimary`).
fn active_row(icon_glyph: &str, preset_name: &str) -> Box {
    let row = Box::new(Orientation::Horizontal, 16);
    let icon = Label::new(Some(icon_glyph));
    icon.add_css_class("phosphor-icon");
    icon.add_css_class("ef-active-icon");
    icon.set_halign(gtk4::Align::Center);
    row.append(&icon);
    let name = Label::new(Some(preset_name));
    name.add_css_class("ef-active-name");
    name.set_halign(gtk4::Align::Start);
    name.set_ellipsize(pango::EllipsizeMode::End);
    row.append(&name);
    row
}

/// (480 in settings; `QuickControls` overrides it with the loader width).
pub fn build_effects_panel(max_content_width: i32) -> Box {
    let root = Box::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let ui: Rc<RefCell<EfUi>> = Rc::new(RefCell::new(EfUi::default()));

    let titlebar = Box::new(Orientation::Horizontal, 8);
    // Fills `contentWidth` (capped by scroller); not a fixed 480 min (which
    // would force the settings Stack wide and clip right-edge controls).
    titlebar.set_size_request(-1, -1);
    titlebar.set_hexpand(true);

    let title = Label::new(Some(&crate::shell::i18n::t("effects.title")));
    title.add_css_class("ef-panel-title");
    title.set_halign(gtk4::Align::Start);
    titlebar.append(&title);

    let status_label = Label::new(Some(""));
    status_label.add_css_class("ef-panel-status");
    status_label.set_halign(gtk4::Align::Start);
    status_label.set_visible(false);
    titlebar.append(&status_label);

    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    titlebar.append(&spacer);

    let handles_cell: Rc<RefCell<Option<Rc<PanelHandles>>>> = Rc::new(RefCell::new(None));

    // launches it via the accepted user-initiated app precedent).
    let open = ActionButton::new(
        icons::POP_OPEN,
        "effects.open",
        Rc::new(|| {
            crate::shell::backend::async_call("easyeffects.open", serde_json::json!({}), |_| {});
        }),
    );
    titlebar.append(&open.rect.overlay);

    let refresh = {
        let cell = Rc::clone(&handles_cell);
        ActionButton::new(
            icons::SYNC,
            "effects.refresh",
            Rc::new(move || {
                if let Some(h) = cell.borrow().as_ref() {
                    fetch_state(h);
                }
            }),
        )
    };
    titlebar.append(&refresh.rect.overlay);

    // !bypassed; toggling sets bypass to !checked.
    let toggle = ToggleSwitch::new();
    {
        let cell = Rc::clone(&handles_cell);
        let cb: Rc<dyn Fn(bool)> = Rc::new(move |checked| {
            let handles = cell.borrow();
            if let Some(h) = handles.as_ref() {
                set_bypass(h, !checked);
            }
        });
        *toggle.on_change.borrow_mut() = Some(cb);
    }
    titlebar.append(&toggle.area);

    let scroller = ScrolledWindow::new();
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_max_content_width(max_content_width);
    // header (:35-72) AND the content wrapper, so the titlebar scrolls with
    // the content (it is NOT pinned). `render()` only manages `content`, so
    // the titlebar stays a permanent sibling inside the scroller.
    let main_column = Box::new(Orientation::Vertical, 8);
    main_column.append(&titlebar);
    scroller.set_child(Some(&main_column));
    let content = Box::new(Orientation::Vertical, 12);
    content.set_hexpand(true);
    content.set_size_request(-1, -1);
    main_column.append(&content);
    root.append(&scroller);

    let handles = Rc::new(PanelHandles {
        ui,
        content: content.clone(),
        status_label: status_label.clone(),
        toggle: Rc::clone(&toggle),
        open: Rc::clone(&open),
        refresh: Rc::clone(&refresh),
        poll: Rc::new(RefCell::new(None)),
    });
    *handles_cell.borrow_mut() = Some(Rc::clone(&handles));

    // Keep the `easyeffects.state` subscription alive with the panel; stop it
    // on destroy (daemon pushes initial state on subscribe).
    let sub = crate::shell::backend::add_subscription(vec!["easyeffects".to_string()], {
        let p = Rc::clone(&handles);
        move |svc, data| {
            if svc != "easyeffects.state" {
                return;
            }
            apply_state(&mut p.ui.borrow_mut(), &data);
            render(&p);
        }
    });
    {
        let cell: Rc<RefCell<Option<crate::shell::backend::SubscriptionHandle>>> =
            Rc::new(RefCell::new(Some(sub)));
        let poll = Rc::clone(&handles.poll);
        root.connect_destroy(move |_widget| {
            if let Some(id) = poll.borrow_mut().take() {
                id.remove();
            }
            cell.borrow_mut().take();
        });
    }

    fetch_state(&handles);
    render(&handles);
    root
}

#[cfg(test)]
#[path = "../../../test/surfaces/effects/effects_panel/tests.rs"]
mod tests;
