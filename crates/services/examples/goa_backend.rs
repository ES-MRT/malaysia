use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{dangling_mut, null_mut};
use std::sync::Mutex;
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::zvariant::Value;

const GOA: &str = "org.gnome.OnlineAccounts";
const SIGNING_IN: Duration = Duration::from_secs(3);

type Object = *mut c_void;
type Callback = unsafe extern "C" fn(Object, Object, Object);

#[repr(C)]
struct Failure {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

struct Asked {
    callback: Callback,
    data: usize,
}

static ASKED: Mutex<Option<Asked>> = Mutex::new(None);

fn sign_in(callback: Callback, data: Object) {
    let data = data as usize;
    *ASKED.lock().unwrap() = Some(Asked { callback, data });
}

fn finish(failure: *mut *mut Failure) -> Object {
    let is_offline = std::env::var("LAB_STATE").is_ok_and(|state| state == "offline");
    if is_offline {
        let message: &CStr = c"the lab has no network";
        let told = Failure {
            domain: 1,
            code: 1,
            message: message.as_ptr(),
        };
        unsafe { *failure = Box::into_raw(Box::new(told)) };
        return null_mut();
    }
    let nothing = HashMap::<&str, Value>::new();
    let details = HashMap::<&str, &str>::new();
    let person = "ana@gmail.example.org";
    let stored = Connection::session().and_then(|bus| {
        bus.call_method(
            Some(GOA),
            "/org/gnome/OnlineAccounts/Manager",
            Some("org.gnome.OnlineAccounts.Manager"),
            "AddAccount",
            &("google", person, person, nothing, details),
        )
    });
    eprintln!("Google in the lab: {:?}", stored.map(drop));
    dangling_mut()
}

#[unsafe(no_mangle)]
extern "C" fn g_set_prgname(_name: *const c_char) {}

#[unsafe(no_mangle)]
extern "C" fn gtk_init_check() -> c_int {
    1
}

#[unsafe(no_mangle)]
extern "C" fn adw_init() {}

#[unsafe(no_mangle)]
extern "C" fn goa_client_new_sync(_cancellable: Object, _failure: Object) -> Object {
    dangling_mut()
}

#[unsafe(no_mangle)]
extern "C" fn goa_client_lookup_by_id(_client: Object, _id: *const c_char) -> Object {
    dangling_mut()
}

#[unsafe(no_mangle)]
extern "C" fn goa_provider_get_for_provider_type(_provider: *const c_char) -> Object {
    dangling_mut()
}

#[unsafe(no_mangle)]
extern "C" fn g_main_context_iteration(_context: Object, _wait: c_int) -> c_int {
    std::thread::sleep(SIGNING_IN);
    if let Some(asked) = ASKED.lock().unwrap().take() {
        unsafe { (asked.callback)(null_mut(), null_mut(), asked.data as Object) };
    }
    1
}

#[unsafe(no_mangle)]
extern "C" fn goa_provider_add_account(
    _provider: Object,
    _client: Object,
    _parent: Object,
    _cancellable: Object,
    callback: Callback,
    data: Object,
) {
    sign_in(callback, data);
}

#[unsafe(no_mangle)]
extern "C" fn goa_provider_add_account_finish(
    _provider: Object,
    _result: Object,
    failure: *mut *mut Failure,
) -> Object {
    finish(failure)
}
