use super::*;

static PLAYER_MENU_OPEN: AtomicBool = AtomicBool::new(false);

pub fn set_player_menu_open(open: bool) {
    PLAYER_MENU_OPEN.store(open, Ordering::Relaxed);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextMenuConfig {
    pub menu_width: i32,
    pub item_height: i32,
    pub menu_type: String,
}

impl Default for ContextMenuConfig {
    fn default() -> Self {
        Self {
            menu_width: 160,
            item_height: 32,
            menu_type: String::new(),
        }
    }
}

#[derive(Clone)]
pub struct ContextMenuItem {
    pub text: String,
    pub icon: String,
    pub is_image_icon: bool,
    pub enabled: bool,
    pub is_separator: bool,
    pub highlight_color: Option<String>,
    pub text_color: Option<String>,
    pub on_triggered: Option<Rc<dyn Fn()>>,
}

impl Default for ContextMenuItem {
    fn default() -> Self {
        Self {
            text: String::new(),
            icon: String::new(),
            is_image_icon: false,
            enabled: true,
            is_separator: false,
            highlight_color: None,
            text_color: None,
            on_triggered: None,
        }
    }
}

impl ContextMenuItem {
    pub fn separator() -> Self {
        Self {
            enabled: false,
            is_separator: true,
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub fn action(text: impl Into<String>, on_triggered: impl Fn() + 'static) -> Self {
        Self {
            text: text.into(),
            on_triggered: Some(Rc::new(on_triggered)),
            ..Self::default()
        }
    }
}

#[cfg(test)]
pub fn clean_context_menu_text(raw: &str) -> String {
    let trimmed = raw.strip_prefix(":/// ").unwrap_or(raw);
    trimmed.trim().to_owned()
}

#[cfg(test)]
pub fn context_menu_is_valid_icon(icon: &str) -> bool {
    !icon.is_empty()
        && icon.chars().count() <= 4
        && !icon.contains('/')
        && !icon.contains('.')
        && !icon.contains(':')
}

#[cfg(test)]
pub fn context_menu_is_image_icon(icon: &str) -> bool {
    !icon.is_empty()
        && (icon.contains('/')
            || icon.contains('.')
            || icon.starts_with("file://")
            || icon.starts_with("http")
            || icon.chars().count() > 10)
}

#[cfg(test)]
pub fn build_context_menu_items_from_tray<F>(
    nodes: &[TrayMenuNode],
    on_activate_id: F,
) -> Vec<ContextMenuItem>
where
    F: Fn(i32) + 'static,
{
    let activate_cb = Rc::new(on_activate_id);
    let mut out = Vec::new();
    for entry in nodes {
        if !entry.visible {
            continue;
        }
        if entry.is_separator {
            out.push(ContextMenuItem::separator());
            continue;
        }
        let clean_text = clean_context_menu_text(&entry.label);
        let (icon_to_use, use_image) = if context_menu_is_valid_icon(&entry.icon_name) {
            (entry.icon_name.clone(), false)
        } else if context_menu_is_image_icon(&entry.icon_name) {
            (entry.icon_name.clone(), true)
        } else {
            (String::new(), false)
        };
        if clean_text.is_empty() && icon_to_use.is_empty() {
            continue;
        }
        let id = entry.id;
        let cb = Rc::clone(&activate_cb);
        out.push(ContextMenuItem {
            text: clean_text,
            icon: icon_to_use,
            is_image_icon: use_image,
            enabled: entry.enabled,
            is_separator: false,
            highlight_color: None,
            text_color: None,
            on_triggered: Some(Rc::new(move || cb(id))),
        });
    }
    out
}

struct ContextMenuInner {
    window: ApplicationWindow,
    fixed: Fixed,
    options: OptionsMenu,
    config: RefCell<ContextMenuConfig>,
}

impl ContextMenuInner {
    fn rebuild_rows(self: &Rc<Self>, items: &[ContextMenuItem]) {
        let cfg = self.config.borrow().clone();
        self.options.set_dimensions(cfg.menu_width, cfg.item_height);
        let inner_w = Rc::downgrade(self);
        self.options.set_items_with_before_trigger(items, move || {
            if let Some(inner) = inner_w.upgrade() {
                inner.close();
            }
        });
    }

    fn show_at_cursor(&self) {
        let (cx, cy) = HyprIpc::new()
            .and_then(|ipc| ipc.query_cursor_pos())
            .unwrap_or((100, 100));
        self.fixed
            .move_(&self.options.overlay, f64::from(cx), f64::from(cy));
        self.window.set_keyboard_mode(KeyboardMode::Exclusive);
        self.window.set_visible(true);
    }

    fn close(&self) {
        self.options.reset_hover();
        self.window.set_visible(false);
        self.window.set_keyboard_mode(KeyboardMode::None);
        if self.config.borrow().menu_type == "player" {
            set_player_menu_open(false);
        }
        self.config.borrow_mut().menu_type.clear();
        self.options.clear();
    }
}

#[derive(Clone)]
pub struct ContextMenu {
    inner: Rc<ContextMenuInner>,
}

impl ContextMenu {
    pub fn new(app: &Application, config: ContextMenuConfig) -> Self {
        let window = ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(0);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, true);
        window.set_visible(false);

        let fixed = Fixed::new();
        fixed.set_hexpand(true);
        fixed.set_vexpand(true);

        let opts_cfg = OptionsMenuConfig {
            menu_width: config.menu_width,
            item_height: config.item_height,
            ..OptionsMenuConfig::default()
        };
        let options = OptionsMenu::new(opts_cfg);
        fixed.put(&options.overlay, 0.0, 0.0);
        window.set_child(Some(&fixed));

        let card_w = options.overlay.downgrade();
        let inner = Rc::new(ContextMenuInner {
            window: window.clone(),
            fixed: fixed.clone(),
            options,
            config: RefCell::new(config),
        });

        let click_outside = GestureClick::new();
        let click_w = Rc::downgrade(&inner);
        click_outside.connect_pressed(move |_, _, x, y| {
            let (Some(inner), Some(card)) = (click_w.upgrade(), card_w.upgrade()) else {
                return;
            };
            let alloc = card.allocation();
            let inside = x >= f64::from(alloc.x())
                && x <= f64::from(alloc.x() + alloc.width())
                && y >= f64::from(alloc.y())
                && y <= f64::from(alloc.y() + alloc.height());
            if !inside {
                inner.close();
            }
        });
        fixed.add_controller(click_outside);

        let key_ctrl = EventControllerKey::new();
        let key_w = Rc::downgrade(&inner);
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if let Some(inner) = key_w.upgrade() {
                    inner.close();
                }
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(key_ctrl);

        Self { inner }
    }

    pub fn open_custom_menu(
        &self,
        items: &[ContextMenuItem],
        width: Option<i32>,
        height: Option<i32>,
        menu_type: &str,
    ) {
        {
            let mut cfg = self.inner.config.borrow_mut();
            if let Some(w) = width {
                cfg.menu_width = w;
            }
            if let Some(h) = height {
                cfg.item_height = h;
            }
            cfg.menu_type = menu_type.to_owned();
        }
        if menu_type == "player" {
            set_player_menu_open(true);
        }
        self.inner.rebuild_rows(items);
        self.inner.show_at_cursor();
    }
}
