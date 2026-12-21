use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TintedConfig {
    pub active: bool,
    pub full_tint: bool,
}

impl Default for TintedConfig {
    fn default() -> Self {
        Self {
            active: crate::shell::config::WiredConfig::qml_theme_bool("tintIcons", false),
            full_tint: false,
        }
    }
}

pub fn tint_rgb_gaussian(rgb: (f64, f64, f64), palette: &[(f64, f64, f64)]) -> (f64, f64, f64) {
    let mut acc = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut total_w = 0.0_f64;
    let sharpness = 20.0_f64;
    for &(pr, pg, pb) in palette {
        let dr = rgb.0 - pr;
        let dg = rgb.1 - pg;
        let db = rgb.2 - pb;
        let dist_sq = dr * dr + dg * dg + db * db;
        let w = (-sharpness * dist_sq).exp();
        acc.0 += pr * w;
        acc.1 += pg * w;
        acc.2 += pb * w;
        total_w += w;
    }
    let denom = total_w + 0.00001;
    (
        (acc.0 / denom).clamp(0.0, 1.0),
        (acc.1 / denom).clamp(0.0, 1.0),
        (acc.2 / denom).clamp(0.0, 1.0),
    )
}

/// Recolors a `Pixbuf` using either `full_tint` (`Styling.srItem("overprimary")`) or `palette.frag` Gaussian quantization.
pub fn tint_pixbuf(src: &Pixbuf, cfg: TintedConfig, palette: &ThemePalette) -> Pixbuf {
    if !cfg.active {
        return src.clone();
    }
    tint_pixbuf_inner(
        src,
        cfg.full_tint,
        &palette.sr_item("overprimary"),
        Some(palette),
    )
}

pub fn tint_pixbuf_with_color(src: &Pixbuf, hex_color: &str) -> Pixbuf {
    tint_pixbuf_inner(src, true, hex_color, None)
}

fn tint_pixbuf_inner(
    src: &Pixbuf,
    full_tint: bool,
    solid_hex: &str,
    palette: Option<&ThemePalette>,
) -> Pixbuf {
    let w = src.width();
    let h = src.height();
    let n_ch = src.n_channels().max(3) as usize;
    let has_alpha = src.has_alpha();
    let stride = src.rowstride() as usize;
    let src_bytes = src.read_pixel_bytes();
    let raw = src_bytes.as_ref();

    let pal_rgb = palette.map(ThemePalette::optimized_tint_palette);
    let full_rgb = parse_hex_rgb(solid_hex);
    let out_stride = (w as usize) * n_ch;
    let mut out = vec![0_u8; (h as usize) * out_stride];

    for y in 0..h as usize {
        for x in 0..w as usize {
            let si = y * stride + x * n_ch;
            let di = y * out_stride + x * n_ch;
            if si + 2 >= raw.len() || di + 2 >= out.len() {
                continue;
            }
            let mapped = match (full_tint, pal_rgb.as_ref()) {
                (false, Some(pal)) => {
                    let rgb = (
                        f64::from(raw[si]) / 255.0,
                        f64::from(raw[si + 1]) / 255.0,
                        f64::from(raw[si + 2]) / 255.0,
                    );
                    tint_rgb_gaussian(rgb, pal)
                }
                _ => full_rgb,
            };
            out[di] = (mapped.0 * 255.0).round() as u8;
            out[di + 1] = (mapped.1 * 255.0).round() as u8;
            out[di + 2] = (mapped.2 * 255.0).round() as u8;
            if has_alpha && n_ch >= 4 {
                out[di + 3] = raw[si + 3];
            }
        }
    }

    Pixbuf::from_bytes(
        &glib::Bytes::from_owned(out),
        Colorspace::Rgb,
        has_alpha,
        8,
        w,
        h,
        out_stride as i32,
    )
}

#[derive(Clone)]
pub struct TintedImage {
    pub image: Image,
    source: Rc<RefCell<Option<Pixbuf>>>,
    config: Rc<Cell<TintedConfig>>,
}

impl TintedImage {
    pub fn new(config: TintedConfig) -> Self {
        let image = Image::new();
        Self {
            image,
            source: Rc::new(RefCell::new(None)),
            config: Rc::new(Cell::new(config)),
        }
    }

    pub fn set_pixbuf(&self, pb: Option<&Pixbuf>) {
        *self.source.borrow_mut() = pb.cloned();
        self.refresh();
    }

    pub fn set_active(&self, active: bool) {
        let mut c = self.config.get();
        c.active = active;
        self.config.set(c);
        self.refresh();
    }

    pub fn set_full_tint(&self, full_tint: bool) {
        let mut c = self.config.get();
        c.full_tint = full_tint;
        self.config.set(c);
        self.refresh();
    }

    pub fn refresh(&self) {
        let guard = self.source.borrow();
        let Some(src) = guard.as_ref() else {
            self.image.clear();
            return;
        };
        let pal = ThemePalette::load();
        let tinted = tint_pixbuf(src, self.config.get(), &pal);
        let tex = gdk::MemoryTexture::new(
            tinted.width(),
            tinted.height(),
            if tinted.has_alpha() {
                gdk::MemoryFormat::R8g8b8a8
            } else {
                gdk::MemoryFormat::R8g8b8
            },
            &tinted.read_pixel_bytes(),
            tinted.rowstride() as usize,
        );
        self.image.set_paintable(Some(&tex));
    }
}
