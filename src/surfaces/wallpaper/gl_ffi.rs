//! FFI cruda de OpenGL: aliases de tipos, constantes, tabla de entry
//! points `GlApi` cargada con `dlopen` (`libGL`/`libOpenGL`).

use super::*;

// GPU palette tint — 1:1 port of `palette.frag`/`palette.vert`
// `PreserveAspectCrop`, active when `tintEnabled`).
//
// Route (GPU, approved for 165 Hz fluidity with low RAM/VRAM):
//   uridecodebin → videoconvert → RGBA capsfilter → appsink. The streaming
//   thread copies the newest frame into a shared slot and calls
//   `GLArea::queue_render`; the `render` callback (main thread, GL context
//   guaranteed current by GTK) uploads it as a texture and runs the
//   posterize shader.
//
// Memory: one video-sized RGBA texture (~8 MiB at 1080p) + one frame slot in
// RAM. With `auto_render = false` the shader only runs when a new frame
//
// GL entry points are loaded manually (dlsym over libGL/libOpenGL) instead of
// pulling a `gl`/`glow` loader dependency: the release profile uses
// `panic = "abort"`, and a loader that panics on a missing symbol would crash
// the whole shell. A missing symbol degrades gracefully to the untinted
// `gtk4paintablesink` path instead.

pub(super) type GlEnum = libc::c_uint;

pub(super) type GlInt = libc::c_int;

pub(super) type GlUInt = libc::c_uint;

pub(super) type GlFloat = libc::c_float;

/// `GLsizei` is `int` on Linux.
pub(super) type GlSize = libc::c_int;

/// `GLsizeiptr` is `ptrdiff_t`.
pub(super) type GlPtr = isize;

pub(super) const GL_TEXTURE_2D: GlEnum = 0x0DE1;

pub(super) const GL_RGBA: GlEnum = 0x1908;

pub(super) const GL_UNSIGNED_BYTE: GlEnum = 0x1401;

pub(super) const GL_TEXTURE_MIN_FILTER: GlEnum = 0x2801;

pub(super) const GL_TEXTURE_MAG_FILTER: GlEnum = 0x2800;

pub(super) const GL_TEXTURE_WRAP_S: GlEnum = 0x2802;

pub(super) const GL_TEXTURE_WRAP_T: GlEnum = 0x2803;

pub(super) const GL_NEAREST: GlInt = 0x2600;

pub(super) const GL_CLAMP_TO_EDGE: GlInt = 0x812F;

pub(super) const GL_UNPACK_ROW_LENGTH: GlEnum = 0x0CF2;

pub(super) const GL_ARRAY_BUFFER: GlEnum = 0x8892;

pub(super) const GL_STATIC_DRAW: GlEnum = 0x88E4;

pub(super) const GL_FLOAT: GlEnum = 0x1406;

pub(super) const GL_TRIANGLE_STRIP: GlEnum = 0x0005;

pub(super) const GL_VERTEX_SHADER: GlEnum = 0x8B31;

pub(super) const GL_FRAGMENT_SHADER: GlEnum = 0x8B30;

pub(super) const GL_COMPILE_STATUS: GlEnum = 0x8B81;

pub(super) const GL_LINK_STATUS: GlEnum = 0x8B82;

pub(super) const GL_COLOR_BUFFER_BIT: GlEnum = 0x00004000;

pub(super) const GL_TEXTURE0: GlEnum = 0x84C0;

pub(super) const GL_TEXTURE1: GlEnum = 0x84C1;

pub(super) type FnGenTextures = unsafe extern "system" fn(GlSize, *mut GlUInt);

pub(super) type FnGenBuffers = unsafe extern "system" fn(GlSize, *mut GlUInt);

pub(super) type FnGenVertexArrays = unsafe extern "system" fn(GlSize, *mut GlUInt);

pub(super) type FnBindTexture = unsafe extern "system" fn(GlEnum, GlUInt);

pub(super) type FnBindBuffer = unsafe extern "system" fn(GlEnum, GlUInt);

pub(super) type FnBindVertexArray = unsafe extern "system" fn(GlUInt);

pub(super) type FnTexImage2D = unsafe extern "system" fn(
    GlEnum,
    GlInt,
    GlInt,
    GlSize,
    GlSize,
    GlInt,
    GlEnum,
    GlEnum,
    *const c_void,
);

pub(super) type FnTexSubImage2D = unsafe extern "system" fn(
    GlEnum,
    GlInt,
    GlInt,
    GlInt,
    GlSize,
    GlSize,
    GlEnum,
    GlEnum,
    *const c_void,
);

pub(super) type FnTexParameteri = unsafe extern "system" fn(GlEnum, GlEnum, GlInt);

pub(super) type FnPixelStorei = unsafe extern "system" fn(GlEnum, GlInt);

pub(super) type FnBufferData = unsafe extern "system" fn(GlEnum, GlPtr, *const c_void, GlEnum);

pub(super) type FnCreateProgram = unsafe extern "system" fn() -> GlUInt;

pub(super) type FnDeleteProgram = unsafe extern "system" fn(GlUInt);

pub(super) type FnCreateShader = unsafe extern "system" fn(GlEnum) -> GlUInt;

pub(super) type FnDeleteShader = unsafe extern "system" fn(GlUInt);

pub(super) type FnShaderSource =
    unsafe extern "system" fn(GlUInt, GlSize, *const *const libc::c_char, *const GlInt);

pub(super) type FnCompileShader = unsafe extern "system" fn(GlUInt);

pub(super) type FnGetShaderiv = unsafe extern "system" fn(GlUInt, GlEnum, *mut GlInt);

pub(super) type FnGetShaderInfoLog =
    unsafe extern "system" fn(GlUInt, GlSize, *mut GlSize, *mut libc::c_char);

pub(super) type FnAttachShader = unsafe extern "system" fn(GlUInt, GlUInt);

pub(super) type FnLinkProgram = unsafe extern "system" fn(GlUInt);

pub(super) type FnGetProgramiv = unsafe extern "system" fn(GlUInt, GlEnum, *mut GlInt);

pub(super) type FnGetProgramInfoLog =
    unsafe extern "system" fn(GlUInt, GlSize, *mut GlSize, *mut libc::c_char);

pub(super) type FnUseProgram = unsafe extern "system" fn(GlUInt);

pub(super) type FnGetUniformLocation =
    unsafe extern "system" fn(GlUInt, *const libc::c_char) -> GlInt;

pub(super) type FnUniform1i = unsafe extern "system" fn(GlInt, GlInt);

pub(super) type FnUniform1f = unsafe extern "system" fn(GlInt, GlFloat);

pub(super) type FnUniform2f = unsafe extern "system" fn(GlInt, GlFloat, GlFloat);

pub(super) type FnEnableVertexAttribArray = unsafe extern "system" fn(GlUInt);

pub(super) type FnVertexAttribPointer =
    unsafe extern "system" fn(GlUInt, GlInt, GlEnum, u8, GlSize, *const c_void);

pub(super) type FnDrawArrays = unsafe extern "system" fn(GlEnum, GlInt, GlSize);

pub(super) type FnViewport = unsafe extern "system" fn(GlInt, GlInt, GlSize, GlSize);

pub(super) type FnClearColor = unsafe extern "system" fn(GlFloat, GlFloat, GlFloat, GlFloat);

pub(super) type FnClear = unsafe extern "system" fn(GlEnum);

pub(super) type FnActiveTexture = unsafe extern "system" fn(GlEnum);

pub(super) struct GlApi {
    pub(super) gen_textures: FnGenTextures,
    pub(super) gen_buffers: FnGenBuffers,
    pub(super) gen_vertex_arrays: FnGenVertexArrays,
    pub(super) bind_texture: FnBindTexture,
    pub(super) bind_buffer: FnBindBuffer,
    pub(super) bind_vertex_array: FnBindVertexArray,
    pub(super) tex_image_2d: FnTexImage2D,
    pub(super) tex_sub_image_2d: FnTexSubImage2D,
    pub(super) tex_parameter_i: FnTexParameteri,
    pub(super) pixel_store_i: FnPixelStorei,
    pub(super) buffer_data: FnBufferData,
    pub(super) create_program: FnCreateProgram,
    pub(super) delete_program: FnDeleteProgram,
    pub(super) create_shader: FnCreateShader,
    pub(super) delete_shader: FnDeleteShader,
    pub(super) shader_source: FnShaderSource,
    pub(super) compile_shader: FnCompileShader,
    pub(super) get_shader_iv: FnGetShaderiv,
    pub(super) get_shader_info_log: FnGetShaderInfoLog,
    pub(super) attach_shader: FnAttachShader,
    pub(super) link_program: FnLinkProgram,
    pub(super) get_program_iv: FnGetProgramiv,
    pub(super) get_program_info_log: FnGetProgramInfoLog,
    pub(super) use_program: FnUseProgram,
    pub(super) get_uniform_location: FnGetUniformLocation,
    pub(super) uniform_1i: FnUniform1i,
    pub(super) uniform_1f: FnUniform1f,
    pub(super) uniform_2f: FnUniform2f,
    pub(super) enable_vertex_attrib_array: FnEnableVertexAttribArray,
    pub(super) vertex_attrib_pointer: FnVertexAttribPointer,
    pub(super) draw_arrays: FnDrawArrays,
    pub(super) viewport: FnViewport,
    pub(super) clear_color: FnClearColor,
    pub(super) clear: FnClear,
    pub(super) active_texture: FnActiveTexture,
}

static GL_API: OnceLock<Option<GlApi>> = OnceLock::new();

pub(super) fn gl_api() -> Option<&'static GlApi> {
    GL_API.get_or_init(load_gl_api).as_ref()
}

fn load_gl_api() -> Option<GlApi> {
    // SAFETY: every pointer is checked for null before use; the transmutes
    // only run on pointers resolved from the loaded library.
    unsafe {
        let mut lib: *mut c_void = std::ptr::null_mut();
        let candidates: [&[u8]; 2] = [b"libGL.so.1\0", b"libOpenGL.so.0\0"];
        for name in candidates {
            let handle = libc::dlopen(
                name.as_ptr() as *const libc::c_char,
                libc::RTLD_LAZY | libc::RTLD_GLOBAL,
            );
            if !handle.is_null() {
                lib = handle;
                break;
            }
        }
        if lib.is_null() {
            return None;
        }
        macro_rules! req {
            ($name:literal, $ty:ty) => {{
                let p = libc::dlsym(lib, $name.as_ptr() as *const libc::c_char);
                if p.is_null() {
                    return None;
                }
                std::mem::transmute::<*mut c_void, $ty>(p)
            }};
        }
        Some(GlApi {
            gen_textures: req!(b"glGenTextures\0", FnGenTextures),
            gen_buffers: req!(b"glGenBuffers\0", FnGenBuffers),
            gen_vertex_arrays: req!(b"glGenVertexArrays\0", FnGenVertexArrays),
            bind_texture: req!(b"glBindTexture\0", FnBindTexture),
            bind_buffer: req!(b"glBindBuffer\0", FnBindBuffer),
            bind_vertex_array: req!(b"glBindVertexArray\0", FnBindVertexArray),
            tex_image_2d: req!(b"glTexImage2D\0", FnTexImage2D),
            tex_sub_image_2d: req!(b"glTexSubImage2D\0", FnTexSubImage2D),
            tex_parameter_i: req!(b"glTexParameteri\0", FnTexParameteri),
            pixel_store_i: req!(b"glPixelStorei\0", FnPixelStorei),
            buffer_data: req!(b"glBufferData\0", FnBufferData),
            create_program: req!(b"glCreateProgram\0", FnCreateProgram),
            delete_program: req!(b"glDeleteProgram\0", FnDeleteProgram),
            create_shader: req!(b"glCreateShader\0", FnCreateShader),
            delete_shader: req!(b"glDeleteShader\0", FnDeleteShader),
            shader_source: req!(b"glShaderSource\0", FnShaderSource),
            compile_shader: req!(b"glCompileShader\0", FnCompileShader),
            get_shader_iv: req!(b"glGetShaderiv\0", FnGetShaderiv),
            get_shader_info_log: req!(b"glGetShaderInfoLog\0", FnGetShaderInfoLog),
            attach_shader: req!(b"glAttachShader\0", FnAttachShader),
            link_program: req!(b"glLinkProgram\0", FnLinkProgram),
            get_program_iv: req!(b"glGetProgramiv\0", FnGetProgramiv),
            get_program_info_log: req!(b"glGetProgramInfoLog\0", FnGetProgramInfoLog),
            use_program: req!(b"glUseProgram\0", FnUseProgram),
            get_uniform_location: req!(b"glGetUniformLocation\0", FnGetUniformLocation),
            uniform_1i: req!(b"glUniform1i\0", FnUniform1i),
            uniform_1f: req!(b"glUniform1f\0", FnUniform1f),
            uniform_2f: req!(b"glUniform2f\0", FnUniform2f),
            enable_vertex_attrib_array: req!(
                b"glEnableVertexAttribArray\0",
                FnEnableVertexAttribArray
            ),
            vertex_attrib_pointer: req!(b"glVertexAttribPointer\0", FnVertexAttribPointer),
            draw_arrays: req!(b"glDrawArrays\0", FnDrawArrays),
            viewport: req!(b"glViewport\0", FnViewport),
            clear_color: req!(b"glClearColor\0", FnClearColor),
            clear: req!(b"glClear\0", FnClear),
            active_texture: req!(b"glActiveTexture\0", FnActiveTexture),
        })
    }
}
