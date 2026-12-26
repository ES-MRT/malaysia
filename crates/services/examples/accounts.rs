use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use zbus::connection::Builder;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath};
use zbus::{Connection, DBusError, ObjectServer};

const NAME: &str = "org.freedesktop.Accounts";
const PATH: &str = "/org/freedesktop/Accounts";
const FIRST_CREATED: u64 = 2001;
const HASHED: &str = "$";
const REFUSE: &str = "refuse";

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.freedesktop.Accounts.Error")]
enum Error {
    #[zbus(error)]
    Bus(zbus::Error),
    Failed(String),
    PermissionDenied(String),
}

type Result<T> = std::result::Result<T, Error>;

fn asked(folder: &Path, change: &str) -> Result<()> {
    println!("{change}");
    match folder.join(REFUSE).exists() {
        true => Err(Error::PermissionDenied("Not authorized".into())),
        false => Ok(()),
    }
}

struct Accounts {
    folder: PathBuf,
    ids: Vec<u64>,
}

struct User {
    folder: PathBuf,
    id: u64,
    login: String,
    name: String,
    kind: i32,
    automatic: bool,
    shell: String,
    email: String,
    language: String,
    location: String,
}

fn path(id: u64) -> OwnedObjectPath {
    ObjectPath::from_string_unchecked(format!("{PATH}/User{id}")).into()
}

fn person(folder: PathBuf, id: u64, login: &str, name: &str, kind: i32) -> User {
    User {
        folder,
        id,
        login: login.to_owned(),
        name: name.to_owned(),
        kind,
        automatic: false,
        shell: "/bin/sh".to_owned(),
        email: String::new(),
        language: String::new(),
        location: String::new(),
    }
}

#[zbus::interface(name = "org.freedesktop.Accounts")]
impl Accounts {
    fn list_cached_users(&self) -> Vec<OwnedObjectPath> {
        self.ids.iter().copied().map(path).collect()
    }

    fn find_user_by_id(&self, id: i64) -> Result<OwnedObjectPath> {
        self.ids
            .iter()
            .find(|known| i64::try_from(**known) == Ok(id))
            .map(|id| path(*id))
            .ok_or_else(|| Error::Failed(format!("no user {id}")))
    }

    async fn create_user(
        &mut self,
        login: &str,
        name: &str,
        kind: i32,
        #[zbus(object_server)] server: &ObjectServer,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<OwnedObjectPath> {
        asked(&self.folder, &format!("CreateUser {login} {name} {kind}"))?;
        let id = self
            .ids
            .iter()
            .max()
            .map_or(0, |last| last + 1)
            .max(FIRST_CREATED);
        let user = person(self.folder.clone(), id, login, name, kind);
        server.at(path(id), user).await?;
        self.ids.push(id);
        emitter.user_added(path(id)).await?;
        Ok(path(id))
    }

    async fn delete_user(
        &mut self,
        id: i64,
        files_too: bool,
        #[zbus(object_server)] server: &ObjectServer,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        asked(&self.folder, &format!("DeleteUser {id} {files_too}"))?;
        let gone = self.find_user_by_id(id)?;
        self.ids.retain(|known| path(*known) != gone);
        server.remove::<User, _>(&gone).await?;
        emitter.user_deleted(gone).await?;
        Ok(())
    }

    #[zbus(signal)]
    async fn user_added(emitter: &SignalEmitter<'_>, user: OwnedObjectPath) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn user_deleted(emitter: &SignalEmitter<'_>, user: OwnedObjectPath) -> zbus::Result<()>;
}

#[zbus::interface(name = "org.freedesktop.Accounts.User")]
impl User {
    async fn set_real_name(
        &mut self,
        name: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        asked(&self.folder, &format!("SetRealName {} {name}", self.login))?;
        self.name = name;
        Ok(emitter.changed().await?)
    }

    async fn set_account_type(
        &mut self,
        kind: i32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        asked(
            &self.folder,
            &format!("SetAccountType {} {kind}", self.login),
        )?;
        self.kind = kind;
        Ok(emitter.changed().await?)
    }

    async fn set_shell(
        &mut self,
        shell: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        asked(&self.folder, &format!("SetShell {} {shell}", self.login))?;
        self.shell = shell;
        Ok(emitter.changed().await?)
    }

    async fn set_email(
        &mut self,
        email: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        asked(&self.folder, &format!("SetEmail {} {email}", self.login))?;
        self.email = email;
        Ok(emitter.changed().await?)
    }

    async fn set_language(
        &mut self,
        language: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        asked(
            &self.folder,
            &format!("SetLanguage {} {language}", self.login),
        )?;
        self.language = language;
        Ok(emitter.changed().await?)
    }

    async fn set_location(
        &mut self,
        location: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        asked(
            &self.folder,
            &format!("SetLocation {} {location}", self.login),
        )?;
        self.location = location;
        Ok(emitter.changed().await?)
    }

    async fn set_automatic_login(
        &mut self,
        on: bool,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        asked(
            &self.folder,
            &format!("SetAutomaticLogin {} {on}", self.login),
        )?;
        self.automatic = on;
        Ok(emitter.changed().await?)
    }

    async fn set_icon_file(
        &mut self,
        file: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        asked(&self.folder, &format!("SetIconFile {}", self.login))?;
        std::fs::copy(file, self.icon_file()).map_err(|error| Error::Failed(error.to_string()))?;
        Ok(emitter.changed().await?)
    }

    fn set_password(&self, password: &str, hint: &str) -> Result<()> {
        let hashed = password.starts_with(HASHED);
        asked(
            &self.folder,
            &format!("SetPassword {} hashed={hashed} hint={hint:?}", self.login),
        )
    }

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(property)]
    fn uid(&self) -> u64 {
        self.id
    }

    #[zbus(property)]
    fn user_name(&self) -> &str {
        &self.login
    }

    #[zbus(property)]
    fn real_name(&self) -> &str {
        &self.name
    }

    #[zbus(property)]
    fn account_type(&self) -> i32 {
        self.kind
    }

    #[zbus(property)]
    fn automatic_login(&self) -> bool {
        self.automatic
    }

    #[zbus(property)]
    fn shell(&self) -> &str {
        &self.shell
    }

    #[zbus(property)]
    fn email(&self) -> &str {
        &self.email
    }

    #[zbus(property)]
    fn language(&self) -> &str {
        &self.language
    }

    #[zbus(property)]
    fn location(&self) -> &str {
        &self.location
    }

    #[zbus(property)]
    fn home_directory(&self) -> String {
        format!("/home/{}", self.login)
    }

    #[zbus(property)]
    fn icon_file(&self) -> String {
        self.folder.join(&self.login).to_string_lossy().into_owned()
    }
}

fn main() -> zbus::Result<()> {
    let folder = PathBuf::from(std::env::args().nth(1).unwrap_or_default());
    let own = u64::from(std::fs::metadata(&folder)?.uid());
    let people = [
        person(folder.clone(), own, "ana", "Ana Ruiz", 1),
        person(folder.clone(), FIRST_CREATED - 1, "luis", "Luis Gil", 0),
    ];
    async_io::block_on(async {
        let accounts = Accounts {
            folder,
            ids: people.iter().map(|user| user.id).collect(),
        };
        let mut bus = Builder::system()?.serve_at(PATH, accounts)?;
        for user in people {
            bus = bus.serve_at(path(user.id), user)?;
        }
        let _connection: Connection = bus.name(NAME)?.build().await?;
        std::future::pending::<zbus::Result<()>>().await
    })
}
