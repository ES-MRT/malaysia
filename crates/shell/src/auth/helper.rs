use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

use zeroize::Zeroizing;

const SOCKET: &str = "/run/polkit/agent-helper.socket";
const MOST_REPLY_BYTES: usize = 511;

#[derive(Debug, PartialEq)]
pub enum Answer {
    Authenticated,
    Failed(Option<String>),
}

pub fn authenticate(login: &str, cookie: &str, password: Zeroizing<String>) -> Answer {
    if password.len() > MOST_REPLY_BYTES || password.contains('\n') {
        return Answer::Failed(None);
    }
    match UnixStream::connect(SOCKET) {
        Ok(helper) => converse(helper, login, cookie, &password),
        Err(error) => Answer::Failed(Some(error.to_string())),
    }
}

fn converse(helper: UnixStream, login: &str, cookie: &str, password: &str) -> Answer {
    let mut said = None;
    let mut reply = &helper;
    if writeln!(reply, "{login}\n{cookie}").is_err() {
        return Answer::Failed(None);
    }
    for line in BufReader::new(&helper).lines() {
        let Ok(line) = line else { break };
        let (kind, text) = line.split_once(' ').unwrap_or((&line, ""));
        match kind {
            "PAM_PROMPT_ECHO_OFF" | "PAM_PROMPT_ECHO_ON" => {
                let sent = reply
                    .write_all(password.as_bytes())
                    .and_then(|()| reply.write_all(b"\n"));
                if sent.is_err() {
                    break;
                }
            }
            "PAM_ERROR_MSG" | "PAM_TEXT_INFO" => said = Some(unescape(text)),
            "SUCCESS" => return Answer::Authenticated,
            _ => break,
        }
    }
    Answer::Failed(said)
}

fn unescape(text: &str) -> String {
    let mut plain = Vec::with_capacity(text.len());
    let mut bytes = text.bytes().peekable();
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            plain.push(byte);
            continue;
        }
        match bytes.next() {
            Some(b'n') => plain.push(b'\n'),
            Some(b't') => plain.push(b'\t'),
            Some(b'r') => plain.push(b'\r'),
            Some(b'b') => plain.push(0x08),
            Some(b'f') => plain.push(0x0c),
            Some(b'v') => plain.push(0x0b),
            Some(digit @ b'0'..=b'7') => {
                let mut value = u32::from(digit - b'0');
                for _ in 0..2 {
                    match bytes.peek() {
                        Some(next @ b'0'..=b'7') => {
                            value = value * 8 + u32::from(next - b'0');
                            bytes.next();
                        }
                        _ => break,
                    }
                }
                plain.push(value as u8);
            }
            Some(other) => plain.push(other),
            None => {}
        }
    }
    String::from_utf8_lossy(&plain).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn helper_answering(lines: &'static str) -> (UnixStream, std::thread::JoinHandle<String>) {
        let (agent, helper) = UnixStream::pair().unwrap();
        let heard = std::thread::spawn(move || {
            let mut heard = String::new();
            let mut reader = BufReader::new(&helper);
            for _ in 0..2 {
                reader.read_line(&mut heard).unwrap();
            }
            for line in lines.lines() {
                writeln!(&helper, "{line}").unwrap();
                if line.starts_with("PAM_PROMPT") {
                    reader.read_line(&mut heard).unwrap();
                }
            }
            heard
        });
        (agent, heard)
    }

    #[test]
    fn the_helper_gets_the_user_the_cookie_and_the_password_for_each_prompt() {
        let (agent, heard) = helper_answering("PAM_PROMPT_ECHO_OFF Password: \nSUCCESS");
        assert_eq!(
            converse(agent, "ana", "c-1", "secret"),
            Answer::Authenticated
        );
        assert_eq!(heard.join().unwrap(), "ana\nc-1\nsecret\n");
    }

    #[test]
    fn a_failure_keeps_the_last_message_pam_gave() {
        let (agent, _) = helper_answering(
            "PAM_PROMPT_ECHO_OFF Password: \nPAM_ERROR_MSG Account\\040locked\\n\nFAILURE",
        );
        assert_eq!(
            converse(agent, "ana", "c-1", "wrong"),
            Answer::Failed(Some("Account locked\n".to_owned()))
        );
    }

    #[test]
    fn a_helper_that_hangs_up_is_a_failure() {
        let (agent, _) = helper_answering("");
        assert_eq!(
            converse(agent, "ana", "c-1", "secret"),
            Answer::Failed(None)
        );
    }
}
