use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io;
use std::process::{Command, Stdio};
use std::ptr::null_mut;

use crate::goa::Checked;
use crate::gpu::Library;

pub const ARGUMENT: &str = "google-account";
const CHECK: &str = "--check";
const SETTINGS: &CStr = c"org.malaysia.Settings";
const BACKEND: [&CStr; 1] = [c"libgoa-backend-1.0.so.2"];

type Object = *mut c_void;
type Callback = unsafe extern "C" fn(Object, Object, Object);
type Finish = unsafe extern "C" fn(Object, Object, *mut *mut Failure) -> Object;

#[repr(C)]
struct Failure {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

struct Asked {
    finish: Finish,
    refresh: bool,
    accepted: Option<bool>,
}

pub fn is_available() -> bool {
    run(&[CHECK]).unwrap_or_default()
}

pub fn sign_in(renewed: Option<String>) -> zbus::Result<Checked> {
    let arguments: Vec<&str> = renewed.iter().map(String::as_str).collect();
    Ok(match run(&arguments)? {
        true => Checked::Accepted,
        false => Checked::Unanswered,
    })
}

fn run(arguments: &[&str]) -> io::Result<bool> {
    let status = Command::new(std::env::current_exe()?)
        .arg(ARGUMENT)
        .args(arguments)
        .stdin(Stdio::null())
        .status()?;
    Ok(status.success())
}

pub fn open(arguments: &[String]) -> i32 {
    let done = match arguments.first().map(String::as_str) {
        Some(CHECK) => unsafe { provider() }.map(|_| true),
        renewed => unsafe { ask(renewed) },
    };
    i32::from(done != Some(true))
}

unsafe fn provider() -> Option<(Library, Object)> {
    let library = Library::open(&BACKEND)?;
    let provider = unsafe {
        let of_type: unsafe extern "C" fn(*const c_char) -> Object =
            library.function(c"goa_provider_get_for_provider_type")?;
        of_type(c"google".as_ptr())
    };
    (!provider.is_null()).then_some((library, provider))
}

unsafe fn ask(renewed: Option<&str>) -> Option<bool> {
    unsafe {
        let (library, provider) = provider()?;
        let name: unsafe extern "C" fn(*const c_char) = library.function(c"g_set_prgname")?;
        let start: unsafe extern "C" fn() -> c_int = library.function(c"gtk_init_check")?;
        let start_adwaita: unsafe extern "C" fn() = library.function(c"adw_init")?;
        let client: unsafe extern "C" fn(Object, Object) -> Object =
            library.function(c"goa_client_new_sync")?;
        let wait: unsafe extern "C" fn(Object, c_int) -> c_int =
            library.function(c"g_main_context_iteration")?;
        name(SETTINGS.as_ptr());
        if start() == 0 {
            return None;
        }
        start_adwaita();
        let client = client(null_mut(), null_mut());
        if client.is_null() {
            return None;
        }
        let mut asked = Asked {
            finish: library.function(match renewed {
                Some(_) => c"goa_provider_refresh_account_finish",
                None => c"goa_provider_add_account_finish",
            })?,
            refresh: renewed.is_some(),
            accepted: None,
        };
        let data: *mut Asked = &mut asked;
        match renewed {
            Some(id) => {
                let look_up: unsafe extern "C" fn(Object, *const c_char) -> Object =
                    library.function(c"goa_client_lookup_by_id")?;
                let refresh: unsafe extern "C" fn(
                    Object,
                    Object,
                    Object,
                    Object,
                    Object,
                    Callback,
                    Object,
                ) = library.function(c"goa_provider_refresh_account")?;
                let account = look_up(client, CString::new(id).ok()?.as_ptr());
                if account.is_null() {
                    return None;
                }
                refresh(
                    provider,
                    client,
                    account,
                    null_mut(),
                    null_mut(),
                    answered,
                    data.cast(),
                );
            }
            None => {
                let add: unsafe extern "C" fn(Object, Object, Object, Object, Callback, Object) =
                    library.function(c"goa_provider_add_account")?;
                add(
                    provider,
                    client,
                    null_mut(),
                    null_mut(),
                    answered,
                    data.cast(),
                );
            }
        }
        while (*data).accepted.is_none() {
            wait(null_mut(), 1);
        }
        (*data).accepted
    }
}

unsafe extern "C" fn answered(provider: Object, result: Object, data: Object) {
    let mut failure: *mut Failure = null_mut();
    unsafe {
        let asked = &mut *data.cast::<Asked>();
        (asked.finish)(provider, result, &mut failure);
        if let Some(failure) = failure.as_ref() {
            eprintln!(
                "the account of Google was not {}: {}",
                match asked.refresh {
                    true => "renewed",
                    false => "added",
                },
                CStr::from_ptr(failure.message).to_string_lossy()
            );
        }
        asked.accepted = Some(failure.is_null());
    }
}
