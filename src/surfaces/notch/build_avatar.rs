use super::*;

pub(super) struct AvatarParts {
    pub avatar_obs: Rc<dyn Fn()>,
    pub avatar_click: GestureClick,
}

pub(super) fn build_avatar(primary_rgb: (f64, f64, f64), top_row: &Box) -> AvatarParts {
    // 1. Circular Avatar (24x24)
    let avatar = DrawingArea::new();
    avatar.set_size_request(24, 24);
    avatar.set_valign(gtk4::Align::Center);
    let avatar_pb = Rc::new(RefCell::new(load_avatar_pixbuf(24)));
    {
        let pb_draw = Rc::clone(&avatar_pb);
        avatar.set_draw_func(move |_, cr, w, h| {
            let r = (w.min(h) as f64) / 2.0;
            cr.arc(w as f64 / 2.0, h as f64 / 2.0, r, 0.0, TAU);
            cr.clip();
            if let Some(ref pb) = *pb_draw.borrow() {
                let wf = f64::from(w);
                let hf = f64::from(h);
                let pw = f64::from(pb.width());
                let ph = f64::from(pb.height());
                let scale = (wf / pw).max(hf / ph);
                let dx = (wf - pw * scale) * 0.5;
                let dy = (hf - ph * scale) * 0.5;
                let _ = cr.save();
                cr.translate(dx, dy);
                cr.scale(scale, scale);
                cr.set_source_pixbuf(pb, 0.0, 0.0);
                let _ = cr.paint();
                let _ = cr.restore();
            } else {
                cr.set_source_rgb(primary_rgb.0, primary_rgb.1, primary_rgb.2);
                let _ = cr.paint();
            }
        });
    }
    let avatar_obs: Rc<dyn Fn()> = {
        let av_w = avatar.downgrade();
        let pb_w = Rc::downgrade(&avatar_pb);
        Rc::new(move || {
            if let Some(pb_rc) = pb_w.upgrade() {
                *pb_rc.borrow_mut() = load_avatar_pixbuf(24);
            }
            if let Some(av) = av_w.upgrade() {
                av.queue_draw();
            }
        })
    };
    crate::shell::global_states::GlobalStatesCoordinator::shared()
        .subscribe_avatar_updated(&avatar_obs);
    let avatar_click = GestureClick::new();
    avatar.set_cursor_from_name(Some("pointer"));
    avatar.add_controller(avatar_click.clone());
    top_row.append(&avatar);

    let sep1 = Box::new(Orientation::Vertical, 0);
    sep1.add_css_class("notch-sep");
    sep1.set_valign(gtk4::Align::Center);
    top_row.append(&sep1);

    AvatarParts {
        avatar_obs,
        avatar_click,
    }
}
