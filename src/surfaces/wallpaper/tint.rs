//! Pipeline de tint GL del wallpaper: shaders port de `palette.frag`,
//! construcción de programa, subida de frames y render con recorte
//! cover (`VideoOutput.PreserveAspectCrop`).

use super::gl_ffi::*;
use super::*;

// (`qt_Matrix`) is the identity here; crop is applied in the fragment stage.
static TINT_VERT_SRC: &[u8] = b"#version 330 core
layout(location = 0) in vec2 aPos;
layout(location = 1) in vec2 aUV;
out vec2 vUV;
void main() {
    vUV = aUV;
    gl_Position = vec4(aPos, 0.0, 1.0);
}
\0";

// palette.frag port (sharpness 20, loop 128 with break, exp(-k*d^2),
// normalize +0.00001, premultiplied alpha). UBO fields replaced by loose
// uniforms; `uVScale`/`uVOffset` carry the `PreserveAspectCrop` window.
static TINT_FRAG_SRC: &[u8] = b"#version 330 core
in vec2 vUV;
out vec4 fragColor;

uniform sampler2D source;
uniform sampler2D paletteTexture;
uniform float paletteSize;
uniform vec2 uVScale;
uniform vec2 uVOffset;

void main() {
    vec4 tex = texture(source, vUV * uVScale + uVOffset);
    vec3 color = tex.rgb;

    vec3 accumulatedColor = vec3(0.0);
    float totalWeight = 0.0;

    int size = int(paletteSize);

    float distributionSharpness = 20.0;

    for (int i = 0; i < 128; i++) {
        if (i >= size) break;

        float u = (float(i) + 0.5) / paletteSize;
        vec3 pColor = texture(paletteTexture, vec2(u, 0.5)).rgb;

        vec3 diff = color - pColor;
        // Euclidean squared distance
        float distSq = dot(diff, diff);

        // Gaussian Weighting function: e^(-k * d^2)
        float weight = exp(-distributionSharpness * distSq);

        accumulatedColor += pColor * weight;
        totalWeight += weight;
    }

    vec3 finalColor = accumulatedColor / (totalWeight + 0.00001);

    fragColor = vec4(finalColor * tex.a, tex.a);
}
\0";

/// Latest decoded frame, owned by the decoder streaming thread until the
/// render callback takes it.
pub(super) struct TintFrame {
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) stride: i32,
    pub(super) rgba: Vec<u8>,
}

pub(super) struct TintGl {
    program: GlUInt,
    vao: GlUInt,
    palette_tex: GlUInt,
    video_tex: GlUInt,
    u_source: GlInt,
    u_palette: GlInt,
    u_palette_size: GlInt,
    u_v_scale: GlInt,
    u_v_offset: GlInt,
    palette_size: f32,
    video_w: i32,
    video_h: i32,
    tex_allocated: bool,
}

/// Main-thread state shared with the GLArea closures; the decoder streaming
/// thread only touches `frame_slot`/`frame_gen`.
pub(super) struct TintState {
    pub(super) gl: RefCell<Option<TintGl>>,
    pub(super) failed: Cell<bool>,
    pub(super) frame_slot: Arc<Mutex<Option<TintFrame>>>,
    pub(super) frame_gen: Arc<AtomicU64>,
    pub(super) last_seen_gen: Cell<u64>,
}

/// returns (scale, offset) in texture coordinates for the given widget and
/// video aspect ratios. Pure so it can be unit-tested.
pub(super) fn tint_cover_crop_uv(
    widget_w: f64,
    widget_h: f64,
    video_w: f64,
    video_h: f64,
) -> ([f32; 2], [f32; 2]) {
    let cover = (widget_w / video_w).max(widget_h / video_h);
    let disp_w = video_w * cover;
    let disp_h = video_h * cover;
    (
        [(widget_w / disp_w) as f32, (widget_h / disp_h) as f32],
        [
            (((disp_w - widget_w) / 2.0) / disp_w) as f32,
            (((disp_h - widget_h) / 2.0) / disp_h) as f32,
        ],
    )
}

unsafe fn tint_shader_info_log(api: &GlApi, shader: GlUInt) -> String {
    unsafe {
        let mut buf = [0i8; 1024];
        let mut len: GlSize = 0;
        (api.get_shader_info_log)(shader, buf.len() as GlSize, &mut len, buf.as_mut_ptr());
        let n = len.max(0).min(buf.len() as GlSize) as usize;
        String::from_utf8_lossy(std::slice::from_raw_parts(buf.as_ptr() as *const u8, n))
            .into_owned()
    }
}

unsafe fn tint_program_info_log(api: &GlApi, program: GlUInt) -> String {
    unsafe {
        let mut buf = [0i8; 1024];
        let mut len: GlSize = 0;
        (api.get_program_info_log)(program, buf.len() as GlSize, &mut len, buf.as_mut_ptr());
        let n = len.max(0).min(buf.len() as GlSize) as usize;
        String::from_utf8_lossy(std::slice::from_raw_parts(buf.as_ptr() as *const u8, n))
            .into_owned()
    }
}

unsafe fn tint_texture_params(api: &GlApi) {
    unsafe {
        (api.tex_parameter_i)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
        (api.tex_parameter_i)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
        (api.tex_parameter_i)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
        (api.tex_parameter_i)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    }
}

/// Builds the posterize program, the fullscreen-quad VAO and the 26x1 palette
/// texture. Must run with the GLArea context current (first `render`).
fn build_tint_gl(api: &GlApi) -> Result<TintGl, String> {
    // SAFETY: all objects are created/linked through the loaded entry points;
    // error paths delete the partially built program/shaders.
    unsafe {
        let program = (api.create_program)();
        if program == 0 {
            return Err("glCreateProgram returned 0".to_string());
        }
        let vert = (api.create_shader)(GL_VERTEX_SHADER);
        (api.shader_source)(
            vert,
            1,
            [TINT_VERT_SRC.as_ptr() as *const libc::c_char].as_ptr(),
            std::ptr::null(),
        );
        (api.compile_shader)(vert);
        let mut ok: GlInt = 0;
        (api.get_shader_iv)(vert, GL_COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let log = tint_shader_info_log(api, vert);
            (api.delete_shader)(vert);
            return Err(log);
        }
        let frag = (api.create_shader)(GL_FRAGMENT_SHADER);
        (api.shader_source)(
            frag,
            1,
            [TINT_FRAG_SRC.as_ptr() as *const libc::c_char].as_ptr(),
            std::ptr::null(),
        );
        (api.compile_shader)(frag);
        (api.get_shader_iv)(frag, GL_COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let log = tint_shader_info_log(api, frag);
            (api.delete_shader)(frag);
            (api.delete_shader)(vert);
            return Err(log);
        }
        (api.attach_shader)(program, vert);
        (api.attach_shader)(program, frag);
        (api.link_program)(program);
        (api.delete_shader)(vert);
        (api.delete_shader)(frag);
        (api.get_program_iv)(program, GL_LINK_STATUS, &mut ok);
        if ok == 0 {
            let log = tint_program_info_log(api, program);
            (api.delete_program)(program);
            return Err(log);
        }

        // Fullscreen quad. UVs are oriented so v=0 is the widget TOP: appsink
        // rows keep row 0 at texture v=0, while GL clip y=-1 is the widget
        // bottom (VideoOutput fills the item top-down).
        const QUAD: [GlFloat; 16] = [
            -1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0,
        ];
        let mut vao = 0;
        let mut vbo = 0;
        (api.gen_vertex_arrays)(1, &mut vao);
        (api.gen_buffers)(1, &mut vbo);
        (api.bind_vertex_array)(vao);
        (api.bind_buffer)(GL_ARRAY_BUFFER, vbo);
        (api.buffer_data)(
            GL_ARRAY_BUFFER,
            (QUAD.len() * 4) as GlPtr,
            QUAD.as_ptr() as *const c_void,
            GL_STATIC_DRAW,
        );
        (api.enable_vertex_attrib_array)(0);
        (api.vertex_attrib_pointer)(0, 2, GL_FLOAT, 0, 16, std::ptr::null());
        (api.enable_vertex_attrib_array)(1);
        (api.vertex_attrib_pointer)(1, 2, GL_FLOAT, 0, 16, 8usize as *const c_void);
        (api.bind_vertex_array)(0);

        // Palette texture: 26x1 RGBA, same source as the CPU tint
        // `optimizedPalette`).
        let palette = crate::theme::ThemePalette::load().optimized_tint_palette();
        let palette_size = palette.len() as f32;
        let mut px: Vec<u8> = Vec::with_capacity(palette.len() * 4);
        for (r, g, b) in &palette {
            px.push((r.clamp(0.0, 1.0) * 255.0).round() as u8);
            px.push((g.clamp(0.0, 1.0) * 255.0).round() as u8);
            px.push((b.clamp(0.0, 1.0) * 255.0).round() as u8);
            px.push(255);
        }
        let mut palette_tex = 0;
        let mut video_tex = 0;
        (api.gen_textures)(1, &mut palette_tex);
        (api.bind_texture)(GL_TEXTURE_2D, palette_tex);
        (api.tex_image_2d)(
            GL_TEXTURE_2D,
            0,
            GL_RGBA as GlInt,
            palette.len() as GlSize,
            1,
            0,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            px.as_ptr() as *const c_void,
        );
        tint_texture_params(api);
        (api.gen_textures)(1, &mut video_tex);
        (api.bind_texture)(GL_TEXTURE_2D, video_tex);
        tint_texture_params(api);

        let loc =
            |name: &[u8]| (api.get_uniform_location)(program, name.as_ptr() as *const libc::c_char);
        Ok(TintGl {
            program,
            vao,
            palette_tex,
            video_tex,
            u_source: loc(b"source\0"),
            u_palette: loc(b"paletteTexture\0"),
            u_palette_size: loc(b"paletteSize\0"),
            u_v_scale: loc(b"uVScale\0"),
            u_v_offset: loc(b"uVOffset\0"),
            palette_size,
            video_w: 0,
            video_h: 0,
            tex_allocated: false,
        })
    }
}

/// Uploads one decoded frame into the video texture (allocating/reallocating
/// on size changes; honoring the GStreamer stride via `UNPACK_ROW_LENGTH`).
fn tint_upload_frame(api: &GlApi, gl: &mut TintGl, frame: &TintFrame) {
    // SAFETY: texture handles come from `build_tint_gl`; the pixel slice is
    // `stride * height` bytes as required by the UNPACK_ROW_LENGTH setting.
    unsafe {
        (api.bind_texture)(GL_TEXTURE_2D, gl.video_tex);
        let padded = frame.stride != frame.width * 4;
        if padded {
            (api.pixel_store_i)(GL_UNPACK_ROW_LENGTH, frame.stride / 4);
        }
        if !gl.tex_allocated || gl.video_w != frame.width || gl.video_h != frame.height {
            (api.tex_image_2d)(
                GL_TEXTURE_2D,
                0,
                GL_RGBA as GlInt,
                frame.width,
                frame.height,
                0,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                frame.rgba.as_ptr() as *const c_void,
            );
            gl.video_w = frame.width;
            gl.video_h = frame.height;
            gl.tex_allocated = true;
        } else {
            (api.tex_sub_image_2d)(
                GL_TEXTURE_2D,
                0,
                0,
                0,
                frame.width,
                frame.height,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                frame.rgba.as_ptr() as *const c_void,
            );
        }
        if padded {
            (api.pixel_store_i)(GL_UNPACK_ROW_LENGTH, 0);
        }
    }
}

/// `render` handler: lazily builds GL resources, uploads the newest frame and
/// draws the posterized quad. GTK guarantees the context is current here.
pub(super) fn tint_render(area: &GLArea, st: &TintState) {
    let (aw, ah) = (area.width(), area.height());
    if aw <= 0 || ah <= 0 {
        return;
    }
    let Some(api) = gl_api() else {
        return;
    };
    if st.failed.get() {
        return;
    }
    if st.gl.borrow().is_none() {
        match build_tint_gl(api) {
            Ok(gl) => *st.gl.borrow_mut() = Some(gl),
            Err(e) => {
                st.failed.set(true);
                crate::shell::backend::async_call(
                    "notification.send",
                    serde_json::json!({
                        "app": "WiredOS",
                        "summary": "Video wallpaper tint unavailable",
                        "body": format!("GPU palette tint failed to initialize: {e}")
                    }),
                    |_| {},
                );
                return;
            }
        }
    }
    // Take the newest frame produced by the decoder streaming thread.
    if let Ok(mut slot) = st.frame_slot.lock()
        && let Some(frame) = slot.take()
        && let Some(gl) = st.gl.borrow_mut().as_mut()
    {
        tint_upload_frame(api, gl, &frame);
    }
    let mut gl_borrow = st.gl.borrow_mut();
    let Some(gl) = gl_borrow.as_mut() else {
        return;
    };
    if !gl.tex_allocated || gl.video_w <= 0 || gl.video_h <= 0 {
        return;
    }
    let (scale, offset) =
        tint_cover_crop_uv(aw as f64, ah as f64, gl.video_w as f64, gl.video_h as f64);
    // SAFETY: program/textures/VAO owned by `TintGl` built above.
    unsafe {
        (api.use_program)(gl.program);
        // GLArea framebuffers are sized in PHYSICAL pixels
        // (gtk_gl_area_allocate_buffers); the viewport must match.
        let pixel_scale = area.scale_factor().max(1);
        (api.viewport)(
            0,
            0,
            aw.saturating_mul(pixel_scale),
            ah.saturating_mul(pixel_scale),
        );
        (api.clear_color)(0.0, 0.0, 0.0, 1.0);
        (api.clear)(GL_COLOR_BUFFER_BIT);
        (api.active_texture)(GL_TEXTURE0);
        (api.bind_texture)(GL_TEXTURE_2D, gl.video_tex);
        (api.active_texture)(GL_TEXTURE1);
        (api.bind_texture)(GL_TEXTURE_2D, gl.palette_tex);
        (api.uniform_1i)(gl.u_source, 0);
        (api.uniform_1i)(gl.u_palette, 1);
        (api.uniform_1f)(gl.u_palette_size, gl.palette_size);
        (api.uniform_2f)(gl.u_v_scale, scale[0], scale[1]);
        (api.uniform_2f)(gl.u_v_offset, offset[0], offset[1]);
        (api.bind_vertex_array)(gl.vao);
        (api.draw_arrays)(GL_TRIANGLE_STRIP, 0, 4);
    }
}
