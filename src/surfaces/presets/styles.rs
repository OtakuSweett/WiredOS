//! Estilos — `refresh_styles`: overlay update, selección y estados de fila.

use super::*;

impl PresetsSurface {
    pub(super) fn refresh_styles(inner: &Rc<RefCell<PresetsInner>>) {
        let s = inner.borrow();
        s.update_overlay.set_visible(s.mode == ActiveMode::Update);

        for (idx, rw) in s.rows.iter().enumerate() {
            let idx_i32 = idx as i32;
            for cls in [
                "selected",
                "expanded",
                "delete-mode",
                "rename-mode",
                "update-mode",
            ] {
                rw.outer_box.remove_css_class(cls);
            }
            match &rw.entry {
                ListEntry::CreateNew { label } | ListEntry::CreateSpecific { label, .. } => {
                    rw.icon_lbl.set_text(icons::PLUS);
                    rw.title_lbl.set_text(label);
                    rw.sub_lbl.set_text(&i18n::t("presets.tap_to_create"));
                    rw.sub_lbl.set_visible(true);
                    if s.mode == ActiveMode::Normal && idx_i32 == s.selected_index {
                        rw.outer_box.add_css_class("selected");
                        rw.bg_variant.set("primary");
                    } else {
                        rw.bg_variant.set("transparent");
                    }
                    rw.bg_draw.queue_draw();
                }
                ListEntry::PresetItem(p) => {
                    let is_active = p.name == s.active_preset;
                    let is_target = p.name == s.target_preset;
                    let in_delete = s.mode == ActiveMode::Delete && is_target;
                    let in_rename = s.mode == ActiveMode::Rename && is_target;
                    let in_update = s.mode == ActiveMode::Update && is_target;
                    let is_exp = s.mode == ActiveMode::Normal && idx_i32 == s.expanded_item_index;
                    let is_sel = s.mode == ActiveMode::Normal && idx_i32 == s.selected_index;

                    if in_delete {
                        rw.outer_box.add_css_class("delete-mode");
                        rw.bg_variant.set("error");
                        rw.icon_lbl.set_text(icons::ALERT);
                        rw.title_lbl
                            .set_text(&format_i18n_arg("presets.confirm_delete", &p.name));
                    } else if in_rename {
                        rw.outer_box.add_css_class("rename-mode");
                        rw.bg_variant.set("secondary");
                        rw.icon_lbl.set_text(icons::EDIT);
                    } else if in_update {
                        rw.outer_box.add_css_class("update-mode");
                        rw.bg_variant.set("tertiary");
                        rw.icon_lbl.set_text(icons::ARROW_COUNTER_CLOCKWISE);
                        rw.title_lbl
                            .set_text(&format_i18n_arg("presets.update_title", &p.name));
                    } else {
                        if is_exp {
                            rw.outer_box.add_css_class("expanded");
                            rw.bg_variant.set("surface");
                        } else if is_sel {
                            rw.outer_box.add_css_class("selected");
                            rw.bg_variant.set("primary");
                        } else {
                            rw.bg_variant.set("transparent");
                        }
                        rw.icon_lbl.set_text(if is_active {
                            icons::ACCEPT
                        } else {
                            icons::MAGIC_WAND
                        });
                        rw.title_lbl.set_text(&p.name);
                    }
                    rw.bg_draw.queue_draw();

                    rw.title_lbl.set_visible(!in_rename);
                    if let Some(re) = &rw.rename_entry {
                        re.set_visible(in_rename);
                    }
                    // and the tab only falls back to `presets.unknown_author`
                    // "Unknown" must NOT be localized.
                    let author = if p.author.is_empty() {
                        i18n::t("presets.unknown_author")
                    } else {
                        p.author.clone()
                    };
                    rw.sub_lbl.set_text(&author);
                    rw.sub_lbl.set_visible(!in_rename && !in_update);

                    let show_badges = !in_delete && !in_rename && !in_update;
                    if let Some(ob) = &rw.official_badge {
                        ob.set_visible(show_badges && p.official);
                    }
                    if let Some(ab) = &rw.active_badge {
                        ab.set_visible(show_badges && is_active);
                    }
                    if let Some(ia) = &rw.inline_actions {
                        ia.set_visible(in_rename || in_delete);
                    }
                    if let Some(cb) = &rw.cancel_btn {
                        if (in_rename || in_delete) && s.mode_button_index == 0 {
                            cb.add_css_class("active");
                        } else {
                            cb.remove_css_class("active");
                        }
                    }
                    if let Some(okb) = &rw.confirm_btn {
                        if (in_rename || in_delete) && s.mode_button_index == 1 {
                            okb.add_css_class("active");
                        } else {
                            okb.remove_css_class("active");
                        }
                    }

                    rw.revealer.set_reveal_child(is_exp);
                    for (opt_idx, opt_box) in rw.option_boxes.iter().enumerate() {
                        for cls in [
                            "opt-primary",
                            "opt-secondary",
                            "opt-tertiary",
                            "opt-error",
                            "active",
                        ] {
                            opt_box.remove_css_class(cls);
                        }
                        if is_exp && opt_idx as i32 == s.selected_option_index {
                            opt_box.add_css_class(rw.option_defs[opt_idx].variant_css);
                            opt_box.add_css_class("active");
                        }
                    }
                }
            }
        }
    }
}
