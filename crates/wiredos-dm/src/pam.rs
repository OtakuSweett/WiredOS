//! Minimal safe wrapper around `libpam.so.0` for `wiredos-dm`.
//! Zero external PAM crate needed; links directly to the system `libpam.so.0`.

use crate::proto::zeroize;
use std::ffi::{CStr, CString, c_char, c_int, c_void};

#[repr(C)]
struct PamMessage {
    style: c_int,
    message: *const c_char,
}

#[repr(C)]
struct PamResponse {
    response: *mut c_char,
    return_code: c_int,
}

type PamConvFn = unsafe extern "C" fn(
    c_int,
    *mut *const PamMessage,
    *mut *mut PamResponse,
    *mut c_void,
) -> c_int;

#[repr(C)]
struct PamConversation {
    conversation: Option<PamConvFn>,
    app_data: *mut c_void,
}

const PAM_SUCCESS: c_int = 0;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_ERROR_MSG: c_int = 3;
const PAM_TEXT_INFO: c_int = 4;
const PAM_BUF_ERR: c_int = 5;
const PAM_CONV_ERR: c_int = 19;
const PAM_ESTABLISH_CRED: c_int = 0x0002;
const PAM_DELETE_CRED: c_int = 0x0004;

#[link(name = ":libpam.so.0")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conv: *const PamConversation,
        pamh: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_acct_mgmt(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_open_session(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_close_session(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_putenv(pamh: *mut c_void, name_value: *const c_char) -> c_int;
    fn pam_getenvlist(pamh: *mut c_void) -> *mut *mut c_char;
    fn pam_strerror(pamh: *mut c_void, errnum: c_int) -> *const c_char;
    fn pam_end(pamh: *mut c_void, pam_status: c_int) -> c_int;
}

struct ConvData {
    user: CString,
    password: Vec<u8>, // NUL-terminated
}

impl Drop for ConvData {
    fn drop(&mut self) {
        zeroize(&mut self.password);
    }
}

unsafe extern "C" fn pam_conversation(
    count: c_int,
    messages: *mut *const PamMessage,
    responses: *mut *mut PamResponse,
    app_data: *mut c_void,
) -> c_int {
    // SAFETY: pointers are supplied by libpam according to the PAM conversation contract.
    unsafe {
        if count <= 0 || messages.is_null() || responses.is_null() || app_data.is_null() {
            return PAM_CONV_ERR;
        }
        *responses = std::ptr::null_mut();
        let data = &*(app_data.cast::<ConvData>());
        let n = count as usize;
        let alloc = libc::calloc(n, std::mem::size_of::<PamResponse>()).cast::<PamResponse>();
        if alloc.is_null() {
            return PAM_BUF_ERR;
        }
        for i in 0..n {
            let msg = *messages.add(i);
            if msg.is_null() {
                free_responses(alloc, n);
                return PAM_CONV_ERR;
            }
            let resp = &mut *alloc.add(i);
            match (*msg).style {
                PAM_PROMPT_ECHO_OFF => {
                    resp.response = copy_secret(&data.password);
                    if resp.response.is_null() {
                        free_responses(alloc, n);
                        return PAM_BUF_ERR;
                    }
                }
                PAM_PROMPT_ECHO_ON => {
                    resp.response = copy_secret(data.user.as_bytes_with_nul());
                    if resp.response.is_null() {
                        free_responses(alloc, n);
                        return PAM_BUF_ERR;
                    }
                }
                PAM_ERROR_MSG | PAM_TEXT_INFO => {}
                _ => {
                    free_responses(alloc, n);
                    return PAM_CONV_ERR;
                }
            }
        }
        *responses = alloc;
        PAM_SUCCESS
    }
}

unsafe fn copy_secret(bytes: &[u8]) -> *mut c_char {
    // SAFETY: malloc/copy_nonoverlapping with exact slice length.
    unsafe {
        let ptr = libc::malloc(bytes.len()).cast::<u8>();
        if !ptr.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        }
        ptr.cast()
    }
}

unsafe fn free_responses(responses: *mut PamResponse, count: usize) {
    // SAFETY: frees buffers allocated by `copy_secret` and `calloc`.
    unsafe {
        for i in 0..count {
            let p = (*responses.add(i)).response;
            if !p.is_null() {
                let len = libc::strlen(p);
                let slice = std::slice::from_raw_parts_mut(p.cast::<u8>(), len);
                zeroize(slice);
                libc::free(p.cast());
            }
        }
        libc::free(responses.cast());
    }
}

/// Active PAM transaction kept open for the lifetime of the authenticated user session.
pub struct PamSession {
    handle: *mut c_void,
    last_status: c_int,
    cred_established: bool,
    session_opened: bool,
}

impl PamSession {
    /// Opens a passwordless PAM session for the isolated `_wiredos` greeter so
    /// `systemd-logind` / `libseat` grants DRM master access to the ephemeral
    /// Wayland compositor.
    pub fn start_greeter(service: &str, user: &str) -> Result<Self, String> {
        let service_c = CString::new(service).map_err(|_| "invalid PAM service".to_string())?;
        let user_c = CString::new(user).map_err(|_| "invalid greeter username".to_string())?;
        let mut conv_data = ConvData {
            user: user_c,
            password: vec![0u8],
        };
        let conv = PamConversation {
            conversation: Some(pam_conversation),
            app_data: (&mut conv_data as *mut ConvData).cast(),
        };
        let mut handle: *mut c_void = std::ptr::null_mut();
        // SAFETY: valid C strings and stack-pinned conversation struct.
        let start_status = unsafe {
            pam_start(
                service_c.as_ptr(),
                conv_data.user.as_ptr(),
                &conv,
                &mut handle,
            )
        };
        if start_status != PAM_SUCCESS || handle.is_null() {
            let msg = pam_err_str(handle, start_status);
            if !handle.is_null() {
                unsafe {
                    let _ = pam_end(handle, start_status);
                }
            }
            return Err(msg);
        }
        Ok(Self {
            handle,
            last_status: PAM_SUCCESS,
            cred_established: false,
            session_opened: false,
        })
    }

    pub fn authenticate(service: &str, user: &str, password: &[u8]) -> Result<Self, String> {
        let service_c = CString::new(service).map_err(|_| "invalid PAM service".to_string())?;
        let user_c = CString::new(user).map_err(|_| "invalid username".to_string())?;
        let mut pw_nul = Vec::with_capacity(password.len() + 1);
        pw_nul.extend_from_slice(password);
        pw_nul.push(0);

        let mut conv_data = ConvData {
            user: user_c,
            password: pw_nul,
        };
        let conv = PamConversation {
            conversation: Some(pam_conversation),
            app_data: (&mut conv_data as *mut ConvData).cast(),
        };

        let mut handle: *mut c_void = std::ptr::null_mut();
        // SAFETY: valid C strings and stack-pinned conversation struct for the duration of auth.
        let start_status = unsafe {
            pam_start(
                service_c.as_ptr(),
                conv_data.user.as_ptr(),
                &conv,
                &mut handle,
            )
        };
        if start_status != PAM_SUCCESS || handle.is_null() {
            let msg = pam_err_str(handle, start_status);
            if !handle.is_null() {
                unsafe {
                    let _ = pam_end(handle, start_status);
                }
            }
            return Err(msg);
        }

        let auth_status = unsafe { pam_authenticate(handle, 0) };
        zeroize(&mut conv_data.password);
        if auth_status != PAM_SUCCESS {
            let msg = pam_err_str(handle, auth_status);
            unsafe {
                let _ = pam_end(handle, auth_status);
            }
            return Err(msg);
        }

        let acct_status = unsafe { pam_acct_mgmt(handle, 0) };
        if acct_status != PAM_SUCCESS {
            let msg = pam_err_str(handle, acct_status);
            unsafe {
                let _ = pam_end(handle, acct_status);
            }
            return Err(msg);
        }

        Ok(Self {
            handle,
            last_status: PAM_SUCCESS,
            cred_established: false,
            session_opened: false,
        })
    }

    pub fn put_env(&mut self, key: &str, value: &str) {
        if let Ok(entry) = CString::new(format!("{key}={value}")) {
            // SAFETY: valid handle and NUL-terminated `KEY=VALUE`.
            let _ = unsafe { pam_putenv(self.handle, entry.as_ptr()) };
        }
    }

    pub fn open_session(&mut self) -> Result<(), String> {
        // SAFETY: valid authenticated PAM handle.
        let cred_status = unsafe { pam_setcred(self.handle, PAM_ESTABLISH_CRED) };
        if cred_status != PAM_SUCCESS {
            self.last_status = cred_status;
            return Err(pam_err_str(self.handle, cred_status));
        }
        self.cred_established = true;

        let sess_status = unsafe { pam_open_session(self.handle, 0) };
        if sess_status != PAM_SUCCESS {
            self.last_status = sess_status;
            return Err(pam_err_str(self.handle, sess_status));
        }
        self.session_opened = true;
        Ok(())
    }

    pub fn env_list(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        // SAFETY: libpam returns a NULL-terminated array of malloc'd C strings.
        unsafe {
            let list = pam_getenvlist(self.handle);
            if list.is_null() {
                return out;
            }
            let mut idx = 0usize;
            loop {
                let ptr = *list.add(idx);
                if ptr.is_null() {
                    break;
                }
                if let Ok(s) = CStr::from_ptr(ptr).to_str()
                    && let Some((k, v)) = s.split_once('=')
                {
                    out.push((k.to_string(), v.to_string()));
                }
                libc::free(ptr.cast());
                idx += 1;
            }
            libc::free(list.cast());
        }
        out
    }
}

impl Drop for PamSession {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: closing in reverse order of setup on a valid handle.
            unsafe {
                if self.session_opened {
                    let _ = pam_close_session(self.handle, 0);
                }
                if self.cred_established {
                    let _ = pam_setcred(self.handle, PAM_DELETE_CRED);
                }
                let _ = pam_end(self.handle, self.last_status);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

fn pam_err_str(handle: *mut c_void, status: c_int) -> String {
    // SAFETY: pam_strerror returns a static/handle-owned C string.
    unsafe {
        let p = pam_strerror(handle, status);
        if p.is_null() {
            return format!("PAM error {status}");
        }
        CStr::from_ptr(p)
            .to_str()
            .unwrap_or("Authentication failed")
            .to_string()
    }
}
