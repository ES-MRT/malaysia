use std::ffi::{CString, c_char, c_int, c_void};
use std::ptr;

use zeroize::Zeroizing;

const SERVICE: &std::ffi::CStr = c"malaysia-lock";
const PAM_SUCCESS: c_int = 0;
const PAM_BUF_ERR: c_int = 5;
const PAM_CONV_ERR: c_int = 19;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_AUTHTOK: c_int = 6;

#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}

#[repr(C)]
struct Reply {
    text: *mut c_char,
    retcode: c_int,
}

#[repr(C)]
struct Conversation {
    answer: unsafe extern "C" fn(c_int, *mut *const Message, *mut *mut Reply, *mut c_void) -> c_int,
    password: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conversation: *const Conversation,
        handle: *mut *mut c_void,
    ) -> c_int;
    fn pam_set_item(handle: *mut c_void, item: c_int, value: *const c_void) -> c_int;
    fn pam_authenticate(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_acct_mgmt(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(handle: *mut c_void, status: c_int) -> c_int;
}

unsafe extern "C" {
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn strdup(text: *const c_char) -> *mut c_char;
}

unsafe extern "C" fn answer(
    count: c_int,
    messages: *mut *const Message,
    replies: *mut *mut Reply,
    password: *mut c_void,
) -> c_int {
    let Ok(count) = usize::try_from(count) else {
        return PAM_CONV_ERR;
    };
    let answers = unsafe { calloc(count, size_of::<Reply>()) }.cast::<Reply>();
    if answers.is_null() {
        return PAM_BUF_ERR;
    }
    for index in 0..count {
        let style = unsafe { (**messages.add(index)).style };
        if matches!(style, PAM_PROMPT_ECHO_OFF | PAM_PROMPT_ECHO_ON) {
            let text = unsafe { strdup(password.cast::<c_char>()) };
            unsafe { (*answers.add(index)).text = text };
        }
    }
    unsafe { *replies = answers };
    PAM_SUCCESS
}

pub fn authenticate(user: &str, password: Zeroizing<String>) -> bool {
    let Ok(user) = CString::new(user) else {
        return false;
    };
    let mut terminated = Zeroizing::new(Vec::with_capacity(password.len() + 1));
    terminated.extend_from_slice(password.as_bytes());
    terminated.push(0);
    let conversation = Conversation {
        answer,
        password: terminated.as_mut_ptr().cast(),
    };
    let mut handle = ptr::null_mut();
    if unsafe { pam_start(SERVICE.as_ptr(), user.as_ptr(), &conversation, &mut handle) }
        != PAM_SUCCESS
    {
        return false;
    }
    unsafe { pam_set_item(handle, PAM_AUTHTOK, terminated.as_ptr().cast()) };
    let mut status = unsafe { pam_authenticate(handle, 0) };
    if status == PAM_SUCCESS {
        status = unsafe { pam_acct_mgmt(handle, 0) };
    }
    unsafe { pam_end(handle, status) };
    status == PAM_SUCCESS
}
