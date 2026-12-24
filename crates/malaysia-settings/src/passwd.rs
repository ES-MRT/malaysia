use std::ffi::{CStr, c_char, c_int, c_ulong, c_void};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::ptr;

use zeroize::Zeroizing;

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    WrongPassword,
    NewNotAccepted,
    Failed,
}

pub fn change_own(old: &str, new: &str) -> Result<(), Refusal> {
    let failed = |error: std::io::Error| {
        eprintln!("passwd did not run: {error}");
        Refusal::Failed
    };
    let (output, passwd_output) = std::io::pipe().map_err(failed)?;
    let mut passwd = Command::new("passwd")
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(passwd_output.try_clone().map_err(failed)?)
        .stderr(passwd_output)
        .spawn()
        .map_err(failed)?;
    let asked_for_new = match passwd.stdin.take() {
        Some(input) => answer(output, input, old, new),
        None => false,
    };
    let changed = passwd.wait().map_err(failed)?.success();
    match (changed, asked_for_new) {
        (true, _) => Ok(()),
        (false, true) => Err(Refusal::NewNotAccepted),
        (false, false) => Err(Refusal::WrongPassword),
    }
}

fn answer(mut output: impl Read, input: impl Write, old: &str, new: &str) -> bool {
    let mut input = Some(input);
    let mut answers = vec![new, new];
    let mut old = Some(old);
    let mut line = Vec::new();
    let mut chunk = [0; 256];
    while let Ok(read @ 1..) = output.read(&mut chunk) {
        line.extend_from_slice(&chunk[..read]);
        if let Some(end) = line.iter().rposition(|byte| *byte == b'\n') {
            line.drain(..=end);
        }
        let prompt = String::from_utf8_lossy(&line).trim_end().to_lowercase();
        if !prompt.ends_with(':') {
            continue;
        }
        line.clear();
        let secret = match prompt.contains("current") || prompt.contains("old") {
            true => old.take(),
            false => answers.pop(),
        };
        let sent = secret
            .zip(input.as_mut())
            .is_some_and(|(secret, input)| send(input, secret).is_ok());
        if !sent {
            input = None;
        }
    }
    answers.len() < 2
}

fn send(input: &mut impl Write, secret: &str) -> std::io::Result<()> {
    let mut line = Zeroizing::new(Vec::with_capacity(secret.len() + 1));
    line.extend_from_slice(secret.as_bytes());
    line.push(b'\n');
    input.write_all(&line)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Said(Vec<&'static str>);

    impl Read for Said {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() {
                return Ok(0);
            }
            let text = self.0.remove(0).as_bytes();
            buffer[..text.len()].copy_from_slice(text);
            Ok(text.len())
        }
    }

    fn answered(said: &[&'static str]) -> (bool, String) {
        let mut input = Vec::new();
        let asked = answer(Said(said.to_vec()), &mut input, "before", "after");
        (asked, String::from_utf8(input).unwrap())
    }

    #[test]
    fn passwd_hears_the_old_password_once_and_the_new_one_twice() {
        let said = [
            "Changing password for ana.\nCurrent password: ",
            "New password: ",
            "Retype new password:",
            " ",
            "passwd: password updated successfully\n",
        ];
        assert_eq!(answered(&said), (true, "before\nafter\nafter\n".into()));
    }

    #[test]
    fn a_wrong_password_and_a_weak_one_are_not_repeated() {
        let wrong = [
            "Current password: ",
            "passwd: Authentication token manipulation error\n",
        ];
        assert_eq!(answered(&wrong), (false, "before\n".into()));
        let weak = [
            "Current password: ",
            "New password: ",
            "BAD PASSWORD: it is too short\nNew password: ",
            "BAD PASSWORD: it is too short\nNew password: ",
        ];
        assert_eq!(answered(&weak), (true, "before\nafter\nafter\n".into()));
    }

    #[test]
    fn a_password_is_stored_as_a_salted_hash() {
        let (one, other) = (hash("secret").unwrap(), hash("secret").unwrap());
        assert!(one.starts_with('$') && !one.contains("secret"));
        assert_ne!(one, other);
        assert_eq!(hash("a\0b"), None);
    }
}
