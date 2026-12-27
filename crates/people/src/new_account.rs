use std::ffi::{CStr, c_char, c_int, c_ulong, c_void};
use std::ptr;

use bk::password::PasswordField;
use bk::prelude::*;
use zeroize::Zeroizing;

const LOGIN_LIMIT: usize = 32;
const SETTING_SIZE: usize = 192;
const SCRATCH_SIZE: usize = 32768;

#[link(name = "crypt")]
unsafe extern "C" {
    fn crypt_gensalt_rn(
        prefix: *const c_char,
        count: c_ulong,
        random: *const c_char,
        random_size: c_int,
        setting: *mut c_char,
        setting_size: c_int,
    ) -> *mut c_char;
    fn crypt_rn(
        phrase: *const c_char,
        setting: *const c_char,
        scratch: *mut c_void,
        scratch_size: c_int,
    ) -> *mut c_char;
}

pub fn hash(password: &str) -> Option<String> {
    if password.contains('\0') {
        return None;
    }
    let mut phrase = Zeroizing::new(Vec::with_capacity(password.len() + 1));
    phrase.extend_from_slice(password.as_bytes());
    phrase.push(0);
    let mut setting = [0 as c_char; SETTING_SIZE];
    let salted = unsafe {
        crypt_gensalt_rn(
            ptr::null(),
            0,
            ptr::null(),
            0,
            setting.as_mut_ptr(),
            SETTING_SIZE as c_int,
        )
    };
    if salted.is_null() {
        return None;
    }
    let mut scratch = Zeroizing::new(vec![0u8; SCRATCH_SIZE]);
    let hashed = unsafe {
        crypt_rn(
            phrase.as_ptr().cast(),
            setting.as_ptr(),
            scratch.as_mut_ptr().cast(),
            SCRATCH_SIZE as c_int,
        )
    };
    if hashed.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(hashed) }
        .to_str()
        .ok()
        .map(str::to_owned)
}

pub fn login_for(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|letter| match letter {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            _ => letter,
        })
        .filter(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit())
        .skip_while(char::is_ascii_digit)
        .take(LOGIN_LIMIT)
        .collect()
}

pub fn login_is_valid(login: &str) -> bool {
    login.len() <= LOGIN_LIMIT
        && login.starts_with(|first: char| first.is_ascii_lowercase() || first == '_')
        && login.chars().all(|letter| {
            letter.is_ascii_lowercase() || letter.is_ascii_digit() || "_-".contains(letter)
        })
}

pub fn typed(field: State<PasswordField>) -> bool {
    !field.read().masked().is_empty()
}

pub fn agreed(
    mut new: State<PasswordField>,
    mut verify: State<PasswordField>,
) -> Option<Zeroizing<String>> {
    let secret = new.write().take();
    let again = verify.write().take();
    new.write().reset();
    verify.write().reset();
    secret.filter(|secret| !secret.is_empty() && again.as_ref() == Some(secret))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_name_is_suggested_from_the_full_name_and_never_reads_as_an_option() {
        assert_eq!(login_for("José Núñez 2"), "josenunez2");
        assert_eq!(login_for("3 Ana"), "ana");
        assert!(login_is_valid("ana_ruiz-2"));
        for refused in ["", "-rf", "2ana", "Ana", "ana ruiz", "ana:x"] {
            assert!(!login_is_valid(refused), "{refused}");
        }
    }

    #[test]
    fn a_password_is_stored_as_a_salted_hash() {
        let (one, other) = (hash("secret").unwrap(), hash("secret").unwrap());
        assert!(one.starts_with('$') && !one.contains("secret"));
        assert_ne!(one, other);
        assert_eq!(hash("a\0b"), None);
    }
}
