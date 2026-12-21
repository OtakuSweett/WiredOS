//! Construcción del launcher: ventana, widgets, carga inicial de apps del
//! daemon y cableado de las búsquedas.

use super::*;

impl LauncherSurface {
    pub fn new(app: &gtk4::Application) -> Self {
        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("wiredos-launcher"));
        window.set_keyboard_mode(gtk4_layer_shell::KeyboardMode::Exclusive);
        window.set_exclusive_zone(-1);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, true);

        let root_box = Box::new(Orientation::Vertical, 0);
        root_box.set_valign(gtk4::Align::Center);
        root_box.set_halign(gtk4::Align::Center);
        root_box.set_size_request(COMPACT_WIDTH, COMPACT_HEIGHT);
        // Opaque island fill: global CSS makes `window.background` transparent
        // for layer-shell surfaces, so without this the panel shows the
        root_box.add_css_class("launcher-panel");

        let stack = Stack::new();
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        stack.set_hexpand(true);
        stack.set_vexpand(true);

        let app_page = Box::new(Orientation::Vertical, 8);
        let (app_search_box, app_entry) = build_search_box(None, &i18n::t("launcher.search"));
        app_page.append(&app_search_box);

        let scrolled = ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_hscrollbar_policy(gtk4::PolicyType::Never);
        scrolled.set_propagate_natural_width(false);
        scrolled.set_propagate_natural_height(false);

        let app_list = ListBox::new();
        app_list.set_selection_mode(gtk4::SelectionMode::None);
        scrolled.set_child(Some(&app_list));
        app_page.append(&scrolled);
        stack.add_named(&app_page, Some("tab-0"));

        // ClipboardTab, 900×392 expanded variant, leftPanelWidth 300). The
        // full port is mounted once `inner` exists so callbacks stay weak.
        let clip_placeholder = Box::new(Orientation::Vertical, 0);
        stack.add_named(&clip_placeholder, Some("tab-1"));

        // Tab 2: Emoji (mounted once `inner` exists so callbacks stay weak/cycle-free)
        let emoji_placeholder = Box::new(Orientation::Vertical, 0);
        stack.add_named(&emoji_placeholder, Some("tab-2"));

        let tmux_page = Box::new(Orientation::Vertical, 0);
        tmux_page.set_focusable(true);
        stack.add_named(&tmux_page, Some("tab-3"));

        // Tab 4: Notes (mounted once `inner` exists so callbacks stay
        let notes_placeholder = Box::new(Orientation::Vertical, 0);
        stack.add_named(&notes_placeholder, Some("tab-4"));

        stack.set_visible_child_name("tab-0");
        root_box.append(&stack);
        window.set_child(Some(&root_box));
        window.set_visible(false);

        let window_weak = window.downgrade();
        let initial_apps = scan_desktop_apps();
        let inner = Rc::new(RefCell::new(LauncherInner {
            window_weak,
            root_box,
            stack,
            scrolled,
            app_entry: app_entry.clone(),
            app_list,
            clip_entry: Entry::new(),
            clip_tab: None,
            emoji_tab: None,
            notes_tab: None,
            all_apps: initial_apps.clone(),
            filtered_apps: initial_apps,
            rendered_rows: Vec::new(),
            loaded_count: 0,
            batch_timer: None,
            batch_gen: 0,
            prefixes: PrefixSet::load(),
            current_tab: 0,
            prefix_disabled: false,
            nav: NavState {
                selected_index: -1,
                expanded_item_index: -1,
                selected_option_index: 0,
            },
            focus_retry_timer: None,
        }));

        let weak_dismiss = Rc::downgrade(&inner);
        let weak_back = Rc::downgrade(&inner);

        // `prefixIcon: Icons.clipboard`, `onBackspaceOnEmpty` returns to the
        // app entry with the prefix; Escape is handled inside the view while
        // it is busy (delete/alias/expand/clear-confirm), otherwise dismissed.
        let weak_clip_back = Rc::downgrade(&inner);
        let weak_clip_dismiss = Rc::downgrade(&inner);
        let clip_tab = ClipboardTabView::new(
            crate::surfaces::clipboard_tab::LEFT_PANEL_WIDTH,
            icons::CLIPBOARD,
            Rc::new(move || {
                if let Some(inner) = weak_clip_back.upgrade() {
                    Self::return_from_prefix_tab(&inner, 1);
                }
            }),
            Rc::new(move || {
                if let Some(inner) = weak_clip_dismiss.upgrade() {
                    Self::dismiss(&inner);
                }
            }),
        );
        clip_placeholder.append(&clip_tab.root);
        inner.borrow_mut().clip_entry = clip_tab.entry();
        inner.borrow_mut().clip_tab = Some(clip_tab);

        let emoji_tab = EmojiTabView::new(
            Rc::new(move || {
                if let Some(inner) = weak_dismiss.upgrade() {
                    Self::dismiss(&inner);
                }
            }),
            Rc::new(move || {
                if let Some(inner) = weak_back.upgrade() {
                    Self::return_from_prefix_tab(&inner, 2);
                }
            }),
        );
        emoji_placeholder.append(&emoji_tab.root);
        inner.borrow_mut().emoji_tab = Some(emoji_tab);

        // `root.leftPanelWidth` (300 — the launcher's notes tab is the
        // expanded variant), `prefixIcon: Icons.note`. `onBackspaceOnEmpty`
        // returns to the app entry with the prefix; Escape dismisses when no
        // delete/rename mode is active (the tab handles modes internally).
        let weak_notes_back = Rc::downgrade(&inner);
        let weak_notes_dismiss = Rc::downgrade(&inner);
        let notes_tab = NotesTabView::new(
            crate::surfaces::notes_tab::LEFT_PANEL_WIDTH_EXPANDED,
            icons::NOTE,
            Rc::new(move || {
                if let Some(inner) = weak_notes_back.upgrade() {
                    Self::return_from_prefix_tab(&inner, 4);
                }
            }),
            Rc::new(move || {
                if let Some(inner) = weak_notes_dismiss.upgrade() {
                    Self::dismiss(&inner);
                }
            }),
        );
        notes_placeholder.append(&notes_tab.root);
        inner.borrow_mut().notes_tab = Some(notes_tab);

        Self::wire_app_entry(&app_entry, &inner);
        Self::wire_window_keys(&window, &inner);

        Self::rebuild_app_model(&inner);
        Self::fetch_daemon_apps(&inner);

        Self {
            window,
            entry: app_entry,
            inner,
        }
    }

    pub(super) fn fetch_daemon_apps(inner: &Rc<RefCell<LauncherInner>>) {
        let weak = Rc::downgrade(inner);
        crate::shell::backend::async_call("apps.list", serde_json::json!({}), move |res| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let Ok(value) = res else {
                return;
            };
            let Ok(apps) = serde_json::from_value::<Vec<DesktopApp>>(value) else {
                return;
            };
            if apps.is_empty() {
                return;
            }
            {
                let mut state = inner.borrow_mut();
                state.all_apps = apps;
                let query = state.app_entry.text().to_string();
                state.filtered_apps = fuzzy_query_apps(&state.all_apps, &query);
            }
            Self::rebuild_app_model(&inner);
        });
    }

    /// Applies one app-search text change. Returns `false` when the state
    /// cell was temporarily borrowed by a re-entrant signal path so the
    /// caller can defer to the next idle tick instead of panicking (zero
    /// `BorrowMutError` rule). Borrows are synchronous, so one tick suffices.
    fn apply_app_search(inner: &Rc<RefCell<LauncherInner>>, text: &str) -> bool {
        let switch_to = {
            let Ok(mut state) = inner.try_borrow_mut() else {
                return false;
            };
            let s = &mut *state;
            let tab = detect_prefix(text, &s.prefixes, &mut s.prefix_disabled);
            if tab != s.current_tab && tab != 0 {
                Some((tab, String::new()))
            } else {
                s.nav.expanded_item_index = -1;
                s.nav.selected_option_index = 0;
                s.nav.selected_index = if text.is_empty() { -1 } else { 0 };
                s.filtered_apps = fuzzy_query_apps(&s.all_apps, text);
                None
            }
        };
        if let Some((tab, remaining)) = switch_to {
            Self::switch_tab(inner, tab, Some(&remaining));
        } else {
            Self::rebuild_app_model(inner);
        }
        true
    }

    fn wire_app_entry(entry: &Entry, inner: &Rc<RefCell<LauncherInner>>) {
        let weak_changed = Rc::downgrade(inner);
        entry.connect_changed(move |e| {
            let text = e.text().to_string();
            let Some(inner) = weak_changed.upgrade() else {
                return;
            };
            if !Self::apply_app_search(&inner, &text) {
                let weak_retry = Rc::downgrade(&inner);
                glib::idle_add_local_once(move || {
                    if let Some(inner) = weak_retry.upgrade() {
                        Self::apply_app_search(&inner, &text);
                    }
                });
            }
        });

        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak_keys = Rc::downgrade(inner);
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let Some(inner) = weak_keys.upgrade() else {
                return glib::Propagation::Proceed;
            };
            Self::handle_app_key(&inner, key, mods)
        });
        entry.add_controller(key_ctrl);
    }
}
