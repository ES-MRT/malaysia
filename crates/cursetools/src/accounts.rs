use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use freya_core::prelude::Bytes;
use futures_channel::mpsc::UnboundedSender;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

use crate::bus::{Feed, Properties, call_authorized, follow, get, properties};

const ACCOUNTS: &str = "org.freedesktop.Accounts";
const ACCOUNTS_PATH: &str = "/org/freedesktop/Accounts";
const USER: &str = "org.freedesktop.Accounts.User";
const ADMINISTRATOR: i32 = 1;
const PASSWORD_NONE: i32 = 2;
const PICTURE_LIMIT: u64 = 1 << 23;
const DISPLAY_MANAGER: &str = "/etc/systemd/system/display-manager.service";
const GDM: [&str; 2] = ["gdm.service", "gdm3.service"];

#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub path: OwnedObjectPath,
    pub id: u64,
    pub login: String,
    pub name: String,
    pub administrator: bool,
    pub signs_in_automatically: bool,
    pub has_password: bool,
    pub picture: Option<Bytes>,
}

pub fn watch(sender: UnboundedSender<Feed<Vec<User>>>) {
    follow(ACCOUNTS, |bus, _| read_users(bus), sender);
}

fn read_users(bus: &Connection) -> zbus::Result<Vec<User>> {
    let paths: Vec<OwnedObjectPath> = bus
        .call_method(
            Some(ACCOUNTS),
            ACCOUNTS_PATH,
            Some(ACCOUNTS),
            "ListCachedUsers",
            &(),
        )?
        .body()
        .deserialize()?;
    let mut users: Vec<User> = paths
        .into_iter()
        .filter_map(|path| read_user(bus, path))
        .collect();
    users.sort_by_key(|user| user.id);
    Ok(users)
}

fn read_user(bus: &Connection, path: OwnedObjectPath) -> Option<User> {
    let user = properties(bus, ACCOUNTS, &path, USER).ok()?;
    if get(&user, "SystemAccount") == Some(true) {
        return None;
    }
    let login: String = get(&user, "UserName")?;
    Some(User {
        id: get(&user, "Uid")?,
        name: get(&user, "RealName")
            .filter(|name: &String| !name.is_empty())
            .unwrap_or_else(|| login.clone()),
        login,
        administrator: get(&user, "AccountType") == Some(ADMINISTRATOR),
        signs_in_automatically: get(&user, "AutomaticLogin").unwrap_or_default(),
        has_password: get(&user, "PasswordMode") != Some(PASSWORD_NONE),
        picture: read_picture(&user),
        path,
    })
}

fn read_picture(user: &Properties) -> Option<Bytes> {
    let file: String = get(user, "IconFile")?;
    let found = std::fs::metadata(&file).ok()?;
    (found.is_file() && found.len() <= PICTURE_LIMIT)
        .then(|| std::fs::read(file).ok())
        .flatten()
        .map(Bytes::from)
}

pub fn picture(bus: &Connection, id: u32) -> Option<Bytes> {
    let path: OwnedObjectPath = bus
        .call_method(
            Some(ACCOUNTS),
            ACCOUNTS_PATH,
            Some(ACCOUNTS),
            "FindUserById",
            &(i64::from(id),),
        )
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    read_picture(&properties(bus, ACCOUNTS, &path, USER).ok()?)
}

pub fn create(
    bus: &Connection,
    login: &str,
    name: &str,
    administrator: bool,
    password_hash: &str,
) -> zbus::Result<()> {
    let user: OwnedObjectPath = call_authorized(
        bus,
        ACCOUNTS,
        ACCOUNTS_PATH,
        ACCOUNTS,
        "CreateUser",
        &(login, name, i32::from(administrator)),
    )?;
    change(bus, &user, "SetPassword", &(password_hash, ""))
}

pub fn delete(bus: &Connection, id: u64, home_too: bool) -> zbus::Result<()> {
    let id = i64::try_from(id).map_err(|error| zbus::Error::Failure(error.to_string()))?;
    call_authorized(
        bus,
        ACCOUNTS,
        ACCOUNTS_PATH,
        ACCOUNTS,
        "DeleteUser",
        &(id, home_too),
    )
}

pub fn rename(bus: &Connection, user: &OwnedObjectPath, name: &str) -> zbus::Result<()> {
    change(bus, user, "SetRealName", &(name,))
}

pub fn set_administrator(
    bus: &Connection,
    user: &OwnedObjectPath,
    administrator: bool,
) -> zbus::Result<()> {
    change(bus, user, "SetAccountType", &(i32::from(administrator),))
}

pub fn set_picture(bus: &Connection, user: &OwnedObjectPath, picture: &[u8]) -> zbus::Result<()> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let file = folder.join(format!("malaysia-picture-{}", std::process::id()));
    let set = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .and_then(|mut copy| copy.write_all(picture))
        .map_err(zbus::Error::from)
        .and_then(|()| {
            change(
                bus,
                user,
                "SetIconFile",
                &(file.to_string_lossy().as_ref(),),
            )
        });
    let _ = std::fs::remove_file(&file);
    set
}

pub fn set_automatic_login(bus: &Connection, user: &OwnedObjectPath, on: bool) -> zbus::Result<()> {
    change(bus, user, "SetAutomaticLogin", &(on,))
}

pub fn automatic_login_supported() -> bool {
    std::fs::read_link(DISPLAY_MANAGER).is_ok_and(|unit| GDM.iter().any(|gdm| unit.ends_with(gdm)))
}

fn change<B>(bus: &Connection, user: &OwnedObjectPath, method: &str, body: &B) -> zbus::Result<()>
where
    B: zbus::export::serde::Serialize + zbus::zvariant::DynamicType,
{
    call_authorized(bus, ACCOUNTS, user, USER, method, body)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    NotAllowed,
    LoginTaken,
    Other,
}

pub fn refusal(error: &zbus::Error) -> Refusal {
    let zbus::Error::MethodError(name, ..) = error else {
        return Refusal::Other;
    };
    match name
        .as_str()
        .strip_prefix("org.freedesktop.Accounts.Error.")
    {
        Some("PermissionDenied") => Refusal::NotAllowed,
        Some("UserExists") => Refusal::LoginTaken,
        _ => Refusal::Other,
    }
}
