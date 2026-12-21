//! Autenticación PAM: bindings FFI de libpam (conversation, mensajes,
//! respuestas), verificación de credenciales y zeroize de secretos.

use super::*;

#[repr(C)]
pub(super) struct PamMessage {
    pub(super) style: c_int,
    pub(super) message: *const c_char,
}

#[repr(C)]
pub(super) struct PamResponse {
    pub(super) response: *mut c_char,
    pub(super) return_code: c_int,
}

type PamConversationFn = unsafe extern "C" fn(
    c_int,
    *mut *const PamMessage,
    *mut *mut PamResponse,
    *mut c_void,
) -> c_int;

#[repr(C)]
struct PamConversation {
    conversation: Option<PamConversationFn>,
    app_data: *mut c_void,
}

pub(super) struct PamCredentials {
    pub(super) user: CString,
    pub(super) password: Vec<u8>,
}

pub(super) const PAM_SUCCESS: c_int = 0;

pub(super) const PAM_PROMPT_ECHO_OFF: c_int = 1;

const PAM_PROMPT_ECHO_ON: c_int = 2;

const PAM_ERROR_MSG: c_int = 3;

const PAM_TEXT_INFO: c_int = 4;

const PAM_BUF_ERR: c_int = 5;

const PAM_CONV_ERR: c_int = 19;

#[link(name = ":libpam.so.0")]
unsafe extern "C" {
    fn pam_start_confdir(
        service: *const c_char,
        user: *const c_char,
        conversation: *const PamConversation,
        config_dir: *const c_char,
        handle: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(handle: *mut c_void, status: c_int) -> c_int;
}

pub(super) fn pam_config_dir() -> Option<PathBuf> {
    let candidates = [
        std::env::var_os("WIREDOS_SHELL")
            .map(PathBuf::from)
            .map(|root| root.join("config/pam")),
        Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/config/pam")),
        Some(PathBuf::from("/usr/share/wiredos/resources/config/pam")),
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|path| path.join("password.conf").is_file())
}

pub(super) fn verify_pam(user: &str, password: &str) -> bool {
    if password.is_empty() {
        return false;
    }
    let Ok(user) = CString::new(user) else {
        return false;
    };
    let Some(config_dir) = pam_config_dir() else {
        return false;
    };
    let Ok(config_dir) = CString::new(config_dir.as_os_str().as_bytes()) else {
        return false;
    };
    let Ok(service) = CString::new("password.conf") else {
        return false;
    };
    let mut password = password.as_bytes().to_vec();
    password.push(0);
    let mut credentials = PamCredentials { user, password };
    let conversation = PamConversation {
        conversation: Some(pam_conversation),
        app_data: (&mut credentials as *mut PamCredentials).cast(),
    };
    let mut handle = std::ptr::null_mut();
    let mut status = unsafe {
        pam_start_confdir(
            service.as_ptr(),
            credentials.user.as_ptr(),
            &conversation,
            config_dir.as_ptr(),
            &mut handle,
        )
    };
    if status == PAM_SUCCESS && !handle.is_null() {
        status = unsafe { pam_authenticate(handle, 0) };
    }
    let authenticated = status == PAM_SUCCESS;
    if !handle.is_null() {
        unsafe {
            let _ = pam_end(handle, status);
        }
    }
    zeroize(&mut credentials.password);
    authenticated
}

pub(super) unsafe extern "C" fn pam_conversation(
    count: c_int,
    messages: *mut *const PamMessage,
    responses: *mut *mut PamResponse,
    app_data: *mut c_void,
) -> c_int {
    unsafe {
        if count <= 0 || messages.is_null() || responses.is_null() || app_data.is_null() {
            return PAM_CONV_ERR;
        }
        *responses = std::ptr::null_mut();
        let credentials = &*(app_data.cast::<PamCredentials>());
        let size = count as usize;
        let allocation =
            libc::calloc(size, std::mem::size_of::<PamResponse>()).cast::<PamResponse>();
        if allocation.is_null() {
            return PAM_BUF_ERR;
        }
        for index in 0..size {
            let message = *messages.add(index);
            if message.is_null() {
                free_pam_responses(allocation, size);
                return PAM_CONV_ERR;
            }
            let response = &mut *allocation.add(index);
            match (*message).style {
                PAM_PROMPT_ECHO_OFF => {
                    response.response = copy_secret(&credentials.password);
                    if response.response.is_null() {
                        free_pam_responses(allocation, size);
                        return PAM_BUF_ERR;
                    }
                }
                PAM_PROMPT_ECHO_ON => {
                    response.response = copy_secret(credentials.user.as_bytes_with_nul());
                    if response.response.is_null() {
                        free_pam_responses(allocation, size);
                        return PAM_BUF_ERR;
                    }
                }
                PAM_ERROR_MSG | PAM_TEXT_INFO => {}
                _ => {
                    free_pam_responses(allocation, size);
                    return PAM_CONV_ERR;
                }
            }
        }
        *responses = allocation;
        PAM_SUCCESS
    }
}

unsafe fn copy_secret(value: &[u8]) -> *mut c_char {
    unsafe {
        let allocation = libc::malloc(value.len()).cast::<u8>();
        if !allocation.is_null() {
            std::ptr::copy_nonoverlapping(value.as_ptr(), allocation, value.len());
        }
        allocation.cast()
    }
}

pub(super) unsafe fn free_pam_responses(responses: *mut PamResponse, count: usize) {
    unsafe {
        for index in 0..count {
            libc::free((*responses.add(index)).response.cast());
        }
        libc::free(responses.cast());
    }
}

pub fn zeroize(bytes: &mut [u8]) {
    for byte in bytes {
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}
