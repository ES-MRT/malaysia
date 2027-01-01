use std::fs::OpenOptions;
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use ctappearance::replace_file;
use freya_core::prelude::Bytes;
use futures_channel::mpsc::UnboundedSender;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

use crate::bus::{Feed, Live, Properties, call_authorized, follow, get, properties};
use crate::groups;

const ACCOUNTS: &str = "org.freedesktop.Accounts";
const ACCOUNTS_PATH: &str = "/org/freedesktop/Accounts";
const USER: &str = "org.freedesktop.Accounts.User";
const NAMES_A_GROUP: &str = "a group has that account name";
const ADMINISTRATOR: i32 = 1;
const PASSWORD_NONE: i32 = 2;
const PICTURE_LIMIT: u64 = 1 << 23;
const DISPLAY_MANAGER: &str = "/etc/systemd/system/display-manager.service";
const AUTOMATIC: [&str; 3] = ["gdm.service", "gdm3.service", "lightdm.service"];

#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub path: OwnedObjectPath,
    pub id: u64,
    pub login: String,
    pub name: String,
    pub administrator: bool,
    pub signs_in_automatically: bool,
    pub has_password: bool,
    pub shell: String,
    pub home: String,
    pub email: String,
    pub language: String,
    pub location: String,
    pub picture: Option<Bytes>,
}

pub fn watch(sender: UnboundedSender<Feed<Vec<User>>>) {
    follow(ACCOUNTS, |bus, _| read_users(bus), sender);
}

pub fn own(users: Live<Vec<User>>) -> Option<User> {
    let id = own_id().map(u64::from);
    match &*users.feed.read() {
        Feed::Ready(users) => users.iter().find(|user| Some(user.id) == id).cloned(),
        _ => None,
    }
}

pub fn own_id() -> Option<u32> {
    std::fs::metadata("/proc/self").map(|own| own.uid()).ok()
}

pub fn read_users(bus: &Connection) -> zbus::Result<Vec<User>> {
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
        shell: get(&user, "Shell").unwrap_or_default(),
        home: get(&user, "HomeDirectory").unwrap_or_default(),
        email: get(&user, "Email").unwrap_or_default(),
        language: get(&user, "Language").unwrap_or_default(),
        location: get(&user, "Location").unwrap_or_default(),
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
    hint: &str,
) -> zbus::Result<OwnedObjectPath> {
    if groups::read().iter().any(|group| group.name == login) {
        return Err(zbus::Error::Failure(NAMES_A_GROUP.to_owned()));
    }
    let user: OwnedObjectPath = call_authorized(
        bus,
        ACCOUNTS,
        ACCOUNTS_PATH,
        ACCOUNTS,
        "CreateUser",
        &(login, name, i32::from(administrator)),
    )?;
    if let Err(refused) = set_password(bus, &user, password_hash, hint) {
        let mut users = read_users(bus).into_iter().flatten();
        if let Some(made) = users.find(|made| made.path == user) {
            let _ = delete(bus, made.id, false);
        }
        return Err(refused);
    }
    Ok(user)
}

pub fn set_password(
    bus: &Connection,
    user: &OwnedObjectPath,
    hash: &str,
    hint: &str,
) -> zbus::Result<()> {
    change(bus, user, "SetPassword", &(hash, hint))
}

pub fn set_shell(bus: &Connection, user: &OwnedObjectPath, shell: &str) -> zbus::Result<()> {
    change(bus, user, "SetShell", &(shell,))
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

pub fn set_email(bus: &Connection, user: &OwnedObjectPath, email: &str) -> zbus::Result<()> {
    change(bus, user, "SetEmail", &(email,))
}

pub fn set_language(bus: &Connection, user: &OwnedObjectPath, locale: &str) -> zbus::Result<()> {
    change(bus, user, "SetLanguage", &(locale,))
}

pub fn set_location(bus: &Connection, user: &OwnedObjectPath, location: &str) -> zbus::Result<()> {
    change(bus, user, "SetLocation", &(location,))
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

pub fn copy_to_home(home: &Path, before: Option<&[u8]>, picture: &[u8]) -> io::Result<()> {
    let declared =
        |face: &Path| std::fs::read_link(face).is_ok_and(|target| target.starts_with("/nix/store"));
    let differs = |face: &Path, from: Option<&[u8]>| {
        face.symlink_metadata().is_ok()
            && !std::fs::read(face).is_ok_and(|now| Some(&now[..]) == from)
    };
    let (face, sddm_face) = (home.join(".face"), home.join(".face.icon"));
    if declared(&face) {
        return Ok(());
    }
    if differs(&face, before) {
        set_aside(&face)?;
    }
    replace_file(&face, picture, 0o644)?;
    match differs(&sddm_face, Some(picture)) && !declared(&sddm_face) {
        true => set_aside(&sddm_face),
        false => Ok(()),
    }
}

pub fn set_aside(face: &Path) -> io::Result<()> {
    let mut free = face.with_added_extension("bak");
    let mut taken = 1;
    while free.symlink_metadata().is_ok() {
        taken += 1;
        free = face.with_added_extension(format!("bak{taken}"));
    }
    std::fs::rename(face, free)
}

pub fn set_automatic_login(bus: &Connection, user: &OwnedObjectPath, on: bool) -> zbus::Result<()> {
    change(bus, user, "SetAutomaticLogin", &(on,))
}

pub fn has_login_screen() -> bool {
    Path::new(DISPLAY_MANAGER).exists()
}

pub fn automatic_login_supported() -> bool {
    std::fs::read_link(DISPLAY_MANAGER)
        .is_ok_and(|unit| AUTOMATIC.iter().any(|manager| unit.ends_with(manager)))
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
    let name = match error {
        zbus::Error::Failure(reason) if reason == NAMES_A_GROUP => return Refusal::LoginTaken,
        zbus::Error::MethodError(name, ..) => name,
        _ => return Refusal::Other,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_name_a_group_already_has_reads_as_taken() {
        let refused = zbus::Error::Failure(NAMES_A_GROUP.to_owned());
        assert_eq!(refusal(&refused), Refusal::LoginTaken);
        let other = zbus::Error::Failure("no answer".to_owned());
        assert_eq!(refusal(&other), Refusal::Other);
    }

    #[test]
    fn a_picture_copied_to_the_home_sets_aside_the_files_of_the_person_and_keeps_what_nix_declares()
    {
        let home = std::env::temp_dir().join(format!("malaysia-face-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let read = |name: &str| std::fs::read_to_string(home.join(name)).unwrap_or_default();
        std::fs::write(home.join("photo"), "photo").unwrap();
        std::os::unix::fs::symlink("photo", home.join(".face")).unwrap();
        copy_to_home(&home, None, b"first").unwrap();
        assert_eq!(
            [read(".face"), read(".face.bak"), read("photo")],
            ["first", "photo", "photo"]
        );

        std::fs::write(home.join(".face.icon"), "old").unwrap();
        copy_to_home(&home, Some(b"first"), b"second").unwrap();
        assert_eq!([read(".face"), read(".face.bak")], ["second", "photo"]);
        assert_eq!([read(".face.icon"), read(".face.icon.bak")], ["", "old"]);

        std::os::unix::fs::symlink(".face", home.join(".face.icon")).unwrap();
        copy_to_home(&home, Some(b"second"), b"third").unwrap();
        assert_eq!(read(".face.icon"), "third");

        std::fs::write(home.join(".face"), "another program").unwrap();
        copy_to_home(&home, Some(b"third"), b"fourth").unwrap();
        assert_eq!(
            [read(".face.bak"), read(".face.bak2")],
            ["photo", "another program"]
        );

        std::fs::remove_file(home.join(".face")).unwrap();
        std::os::unix::fs::symlink("/nix/store/declared-face", home.join(".face")).unwrap();
        copy_to_home(&home, Some(b"fourth"), b"fifth").unwrap();
        assert_eq!(
            std::fs::read_link(home.join(".face")).unwrap(),
            Path::new("/nix/store/declared-face")
        );
        std::fs::remove_dir_all(home).unwrap();
    }
}
