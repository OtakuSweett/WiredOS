//! Lazy native Polkit authentication modal dialog styled with `StyledRect`.
//!
//! Zero widgets and 0 MB allocated when idle: the `ApplicationWindow` is
//! created only on `PolkitUiEvent::Begin` and completely destroyed on
//! `PolkitUiEvent::End` (followed by `malloc_trim(0)`).

use crate::components::StyledRect;
use crate::shell::icons;
use crate::shell::memory::trim_heap;
use crate::shell::polkit_agent::{PolkitController, PolkitUiEvent};
use crate::theme::styling_radius;
use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{Align, Application, ApplicationWindow, Box, Button, Entry, Label, Orientation};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};
use std::cell::RefCell;
use std::rc::Rc;

struct ActiveDialog {
    cookie: String,
    window: ApplicationWindow,
    prompt_label: Label,
    entry: Entry,
    feedback_label: Label,
    auth_btn: Button,
}

/// Manages the lifecycle of the lazy Polkit modal dialog.
pub struct PolkitDialogHost {
    app: Application,
    controller: PolkitController,
    current: RefCell<Option<ActiveDialog>>,
}

impl PolkitDialogHost {
    pub fn new(app: Application, controller: PolkitController) -> Rc<Self> {
        Rc::new(Self {
            app,
            controller,
            current: RefCell::new(None),
        })
    }

    pub fn handle_event(self: &Rc<Self>, event: PolkitUiEvent) {
        match event {
            PolkitUiEvent::Begin {
                cookie,
                action_id,
                message,
                username,
            } => self.open_dialog(cookie, action_id, message, username),
            PolkitUiEvent::Prompt { cookie, text, echo } => {
                if let Ok(guard) = self.current.try_borrow()
                    && let Some(dlg) = guard.as_ref()
                    && dlg.cookie == cookie
                {
                    let cleaned = text.trim();
                    if !cleaned.is_empty() {
                        dlg.prompt_label.set_text(cleaned);
                    }
                    dlg.entry.set_visibility(echo);
                    if !dlg.entry.is_sensitive() {
                        dlg.entry.set_text("");
                    }
                    dlg.entry.set_sensitive(true);
                    dlg.auth_btn.set_sensitive(true);
                    dlg.entry.grab_focus();
                }
            }
            PolkitUiEvent::Info { cookie, text } => {
                if let Ok(guard) = self.current.try_borrow()
                    && let Some(dlg) = guard.as_ref()
                    && dlg.cookie == cookie
                {
                    dlg.feedback_label.set_text(text.trim());
                    dlg.feedback_label.set_visible(true);
                }
            }
            PolkitUiEvent::Error { cookie, text } => {
                if let Ok(guard) = self.current.try_borrow()
                    && let Some(dlg) = guard.as_ref()
                    && dlg.cookie == cookie
                {
                    dlg.feedback_label.set_text(text.trim());
                    dlg.feedback_label.set_visible(true);
                    dlg.entry.set_text("");
                }
            }
            PolkitUiEvent::End { cookie } => self.close_dialog(&cookie),
        }
    }

    fn open_dialog(
        self: &Rc<Self>,
        cookie: String,
        action_id: String,
        message: String,
        username: String,
    ) {
        self.close_any();

        let window = ApplicationWindow::new(&self.app);
        window.set_title(Some("Authentication Required"));
        window.set_decorated(false);
        window.set_resizable(false);
        window.add_css_class("wiredos-polkit-window");

        window.init_layer_shell();
        window.set_namespace(Some("wiredos-polkit"));
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::Exclusive);

        let card = StyledRect::new("surface_container");
        card.set_radius(styling_radius(5));
        card.overlay.set_width_request(400);
        card.overlay.set_margin_start(8);
        card.overlay.set_margin_end(8);
        card.overlay.set_margin_top(8);
        card.overlay.set_margin_bottom(8);

        let body = Box::new(Orientation::Vertical, 12);
        body.set_margin_start(22);
        body.set_margin_end(22);
        body.set_margin_top(20);
        body.set_margin_bottom(20);

        let header = Box::new(Orientation::Horizontal, 10);
        let shield = Label::new(Some(icons::LOCK));
        shield.add_css_class("phosphor-icon");
        let title_col = Box::new(Orientation::Vertical, 2);
        let title = Label::new(Some("Authentication Required"));
        title.add_css_class("dash-card-title");
        title.set_halign(Align::Start);
        let subtitle = Label::new(Some(&format!("User: {username}")));
        subtitle.add_css_class("dash-card-sub");
        subtitle.set_halign(Align::Start);
        title_col.append(&title);
        title_col.append(&subtitle);
        header.append(&shield);
        header.append(&title_col);
        body.append(&header);

        let msg_label = Label::new(Some(&message));
        msg_label.set_wrap(true);
        msg_label.set_max_width_chars(46);
        msg_label.set_halign(Align::Start);
        body.append(&msg_label);

        if !action_id.is_empty() {
            let action_label = Label::new(Some(&action_id));
            action_label.add_css_class("dash-card-sub");
            action_label.set_halign(Align::Start);
            action_label.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            action_label.set_max_width_chars(48);
            body.append(&action_label);
        }

        let prompt_label = Label::new(Some("Password:"));
        prompt_label.add_css_class("dash-card-sub");
        prompt_label.set_halign(Align::Start);
        body.append(&prompt_label);

        let entry = Entry::new();
        entry.set_visibility(false);
        entry.set_input_purpose(gtk4::InputPurpose::Password);
        entry.set_hexpand(true);
        entry.set_placeholder_text(Some("Password"));
        body.append(&entry);

        let feedback_label = Label::new(None);
        feedback_label.add_css_class("dash-card-sub");
        feedback_label.set_halign(Align::Start);
        feedback_label.set_wrap(true);
        feedback_label.set_visible(false);
        body.append(&feedback_label);

        let actions = Box::new(Orientation::Horizontal, 8);
        actions.set_halign(Align::End);

        let cancel_btn = Button::with_label("Cancel");
        let auth_btn = Button::with_label("Authenticate");
        auth_btn.add_css_class("suggested-action");
        actions.append(&cancel_btn);
        actions.append(&auth_btn);
        body.append(&actions);

        card.set_child(&body);
        window.set_child(Some(&card.overlay));

        // Submit handler (Enter or Authenticate button)
        let ctrl_submit = self.controller.clone();
        let cookie_submit = cookie.clone();
        let entry_submit = entry.clone();
        let auth_submit = auth_btn.clone();
        let submit = Rc::new(move || {
            let pwd = entry_submit.text().to_string();
            entry_submit.set_text("");
            entry_submit.set_sensitive(false);
            auth_submit.set_sensitive(false);
            ctrl_submit.submit_response(&cookie_submit, pwd);
        });

        let submit_btn = Rc::clone(&submit);
        auth_btn.connect_clicked(move |_| submit_btn());
        let submit_entry = Rc::clone(&submit);
        entry.connect_activate(move |_| submit_entry());

        // Cancel handler (Esc or Cancel button)
        let ctrl_cancel = self.controller.clone();
        let cookie_cancel = cookie.clone();
        let host_cancel = Rc::downgrade(self);
        let cancel = Rc::new(move || {
            ctrl_cancel.cancel(&cookie_cancel);
            if let Some(host) = host_cancel.upgrade() {
                host.close_dialog(&cookie_cancel);
            }
        });

        let cancel_btn_cb = Rc::clone(&cancel);
        cancel_btn.connect_clicked(move |_| cancel_btn_cb());

        let key_ctrl = gtk4::EventControllerKey::new();
        let cancel_key = Rc::clone(&cancel);
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                cancel_key();
                gtk4::glib::Propagation::Stop
            } else {
                gtk4::glib::Propagation::Proceed
            }
        });
        window.add_controller(key_ctrl);

        window.present();
        entry.grab_focus();

        if let Ok(mut guard) = self.current.try_borrow_mut() {
            *guard = Some(ActiveDialog {
                cookie,
                window,
                prompt_label,
                entry,
                feedback_label,
                auth_btn,
            });
        }
    }

    fn close_dialog(&self, cookie: &str) {
        let should_close = self
            .current
            .try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|d| d.cookie == cookie))
            .unwrap_or(false);
        if should_close {
            self.close_any();
        }
    }

    fn close_any(&self) {
        let taken = self
            .current
            .try_borrow_mut()
            .ok()
            .and_then(|mut g| g.take());
        if let Some(dlg) = taken {
            dlg.window.close();
            dlg.window.destroy();
            drop(dlg);
            trim_heap();
        }
    }
}
