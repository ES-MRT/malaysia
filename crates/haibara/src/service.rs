use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use zbus::message::Header;
use zbus::names::{BusName, OwnedUniqueName};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection, ObjectServer, fdo};

use crate::index::{ContentStatus, Index, Match, Prepared, Query, State};
use crate::system::lock;

const NAME: &str = "org.malaysia.Haibara1";
const PATH: &str = "/org/malaysia/Haibara1";
const BATCH: usize = 200;
const MAX_ROWS: usize = 10_000;
const MAX_QUERIES: usize = 64;
const SETTLE: Duration = Duration::from_millis(250);
const KINDS: [&str; 4] = ["file", "folder", "link", "other"];

type Found = (&'static str, u64, i64, u32);
type Row = (Vec<u8>, &'static str, u64, i64);
type Queries = Arc<Mutex<HashMap<OwnedObjectPath, Live>>>;

struct Live {
    owner: OwnedUniqueName,
    query: Arc<Prepared>,
    scope: Option<PathBuf>,
    rows: HashMap<Vec<u8>, Found>,
    gathered: bool,
}

pub enum Update {
    All,
    Fresh(OwnedObjectPath),
    Stop(OwnedObjectPath),
    Departed(OwnedUniqueName),
}

struct Search {
    index: Arc<Index>,
    queries: Queries,
    updates: Sender<Update>,
    next: AtomicU64,
}

struct QueryObject {
    owner: OwnedUniqueName,
    updates: Sender<Update>,
}

#[zbus::interface(name = "org.malaysia.Haibara1")]
impl Search {
    async fn create_query(
        &self,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> fdo::Result<OwnedObjectPath> {
        let owner = admit(connection, &header).await?;
        if lock(&self.queries)
            .values()
            .filter(|live| live.owner == owner)
            .count()
            >= MAX_QUERIES
        {
            return Err(fdo::Error::LimitsExceeded("too many queries".into()));
        }
        let query = query(&options)?;
        let prepared = Prepared::new(&query).map_err(fdo::Error::InvalidArgs)?;
        if let Some(scope) = &query.scope {
            self.index.add_root(scope);
        }
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let path = OwnedObjectPath::try_from(format!("{PATH}/Query/{number}"))
            .map_err(|error| fdo::Error::Failed(error.to_string()))?;
        let object = QueryObject {
            owner: owner.clone(),
            updates: self.updates.clone(),
        };
        server.at(&path, object).await?;
        lock(&self.queries).insert(
            path.clone(),
            Live {
                owner: owner.clone(),
                query: Arc::new(prepared),
                scope: query.scope,
                rows: HashMap::new(),
                gathered: false,
            },
        );
        let _ = self.updates.send(Update::Fresh(path.clone()));
        let present = fdo::DBusProxy::new(connection)
            .await?
            .name_has_owner(BusName::from(owner.as_ref()))
            .await?;
        if !present {
            let _ = self.updates.send(Update::Departed(owner));
        }
        Ok(path)
    }

    async fn tags(
        &self,
        scope: Vec<u8>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<(bool, Vec<String>)> {
        admit(connection, &header).await?;
        if scope.is_empty() {
            return Ok((true, self.index.known_tags()));
        }
        let scope = folder(scope)?;
        self.index.add_root(&scope);
        Ok(self
            .index
            .tags_within(&scope)
            .map_or((false, Vec::new()), |tags| (true, tags)))
    }

    async fn folder_sizes(
        &self,
        folders: Vec<Vec<u8>>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<Vec<(Vec<u8>, u64, u64, u64)>> {
        admit(connection, &header).await?;
        let mut sizes = Vec::new();
        for bytes in folders {
            let path = folder(bytes.clone())?;
            self.index.add_root(&path);
            if let Some((size, disk, items)) = self.index.measure(&path) {
                sizes.push((bytes, size, disk, items));
            }
        }
        Ok(sizes)
    }

    async fn rebuild(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        admit(connection, &header).await?;
        self.index.rebuild();
        Ok(())
    }

    #[zbus(property)]
    fn state(&self) -> &str {
        self.index.status().0.name()
    }

    #[zbus(property)]
    fn indexed(&self) -> u64 {
        self.index.status().1
    }

    #[zbus(property)]
    fn pending(&self) -> u64 {
        self.index.status().2
    }

    #[zbus(property)]
    fn content_state(&self) -> &str {
        self.index.content_status().state.name()
    }

    #[zbus(property)]
    fn content_indexed(&self) -> u64 {
        self.index.content_status().files
    }

    #[zbus(property)]
    fn content_pending(&self) -> u64 {
        self.index.content_status().pending
    }

    #[zbus(property)]
    fn content_quarantined(&self) -> u64 {
        self.index.content_status().quarantined
    }

    #[zbus(property)]
    fn sandbox(&self) -> &str {
        self.index.content_status().sandbox.name()
    }
}

#[zbus::interface(name = "org.malaysia.Haibara1.Query")]
impl QueryObject {
    fn stop(&self, #[zbus(header)] header: Header<'_>) -> fdo::Result<()> {
        if header.sender() != Some(&*self.owner) {
            return Err(fdo::Error::AccessDenied("not the query's owner".into()));
        }
        let path = header
            .path()
            .ok_or_else(|| fdo::Error::Failed("no object path".into()))?;
        let _ = self.updates.send(Update::Stop(path.to_owned().into()));
        Ok(())
    }

    #[zbus(signal)]
    async fn added(emitter: &SignalEmitter<'_>, rows: &[Row]) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, rows: &[Row]) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn removed(emitter: &SignalEmitter<'_>, paths: &[Vec<u8>]) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn gathered(emitter: &SignalEmitter<'_>, total: u64, complete: bool) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn failed(emitter: &SignalEmitter<'_>, name: &str, message: &str) -> zbus::Result<()>;
}

async fn admit(connection: &Connection, header: &Header<'_>) -> fdo::Result<OwnedUniqueName> {
    let sender = header
        .sender()
        .ok_or_else(|| fdo::Error::AccessDenied("no sender".into()))?;
    let credentials = fdo::DBusProxy::new(connection)
        .await?
        .get_connection_credentials(BusName::from(sender.to_owned()))
        .await?;
    match credentials.process_id() {
        Some(pid) if !sandboxed(pid) => Ok(sender.to_owned().into()),
        _ => Err(fdo::Error::AccessDenied(
            "sandboxed apps search through the file chooser portal".into(),
        )),
    }
}

fn sandboxed(pid: u32) -> bool {
    match std::fs::symlink_metadata(format!("/proc/{pid}/root/.flatpak-info")) {
        Ok(_) => true,
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}

fn folder(bytes: Vec<u8>) -> fdo::Result<PathBuf> {
    let path = PathBuf::from(OsString::from_vec(bytes));
    let parent = path
        .components()
        .any(|part| part == std::path::Component::ParentDir);
    match path.is_absolute() && !parent && !path.as_os_str().as_bytes().contains(&0) {
        true => Ok(path),
        false => Err(fdo::Error::InvalidArgs(
            "a path is absolute, without .. and NUL".into(),
        )),
    }
}

fn query(options: &HashMap<String, OwnedValue>) -> fdo::Result<Query> {
    let invalid = |key: &str| fdo::Error::InvalidArgs(format!("invalid \"{key}\""));
    let mut query = Query::default();
    for (key, value) in options {
        let value = value.try_clone().map_err(|_| invalid(key))?;
        match key.as_str() {
            "text" => query.text = String::try_from(value).map_err(|_| invalid(key))?,
            "mode" => {
                query.mode = match String::try_from(value).as_deref() {
                    Ok("contains") => Match::Contains,
                    Ok("prefix") => Match::Prefix,
                    _ => return Err(invalid(key)),
                }
            }
            "kinds" => {
                for kind in Vec::<String>::try_from(value).map_err(|_| invalid(key))? {
                    let at = KINDS.iter().position(|name| *name == kind);
                    query.kinds |= 1 << at.ok_or_else(|| invalid(key))?;
                }
            }
            "tag" => query.tag = Some(String::try_from(value).map_err(|_| invalid(key))?),
            "predicate" => {
                let text = String::try_from(value).map_err(|_| invalid(key))?;
                let predicate = ctappearance::query::parse(&text)
                    .map_err(|error| fdo::Error::InvalidArgs(format!("predicate: {error}")))?;
                query.predicate = Some(predicate);
            }
            "scope" => {
                let bytes = Vec::<u8>::try_from(value).map_err(|_| invalid(key))?;
                query.scope = Some(folder(bytes)?);
            }
            _ => return Err(fdo::Error::InvalidArgs(format!("unknown \"{key}\""))),
        }
    }
    Ok(query)
}

fn diff(
    old: &HashMap<Vec<u8>, Found>,
    new: &HashMap<Vec<u8>, Found>,
) -> (Vec<Row>, Vec<Row>, Vec<Vec<u8>>) {
    let (mut added, mut changed) = (Vec::new(), Vec::new());
    for (path, &found) in new {
        let (kind, size, stamp, _) = found;
        match old.get(path) {
            None => added.push((path.clone(), kind, size, stamp)),
            Some(kept) if *kept != found => changed.push((path.clone(), kind, size, stamp)),
            Some(_) => {}
        }
    }
    let removed = old
        .keys()
        .filter(|path| !new.contains_key(*path))
        .cloned()
        .collect();
    (added, changed, removed)
}

pub fn serve(
    index: Arc<Index>,
    updates: Sender<Update>,
) -> zbus::Result<zbus::blocking::Connection> {
    let search = Search {
        index,
        queries: Queries::default(),
        updates,
        next: AtomicU64::new(0),
    };
    zbus::blocking::connection::Builder::session()?
        .name(NAME)?
        .serve_at(PATH, search)?
        .build()
}

pub fn watch_departures(connection: zbus::blocking::Connection, updates: Sender<Update>) {
    let Ok(proxy) = zbus::blocking::fdo::DBusProxy::new(&connection) else {
        return;
    };
    let Ok(changes) = proxy.receive_name_owner_changed() else {
        return;
    };
    for change in changes {
        let Ok(change) = change.args() else { continue };
        if let (BusName::Unique(name), None) = (change.name(), change.new_owner().as_ref())
            && updates
                .send(Update::Departed(name.to_owned().into()))
                .is_err()
        {
            return;
        }
    }
}

pub fn run(connection: zbus::blocking::Connection, updates: Receiver<Update>) {
    let Ok(search) = connection.object_server().interface::<_, Search>(PATH) else {
        return;
    };
    let (index, queries) = {
        let search = search.get();
        (Arc::clone(&search.index), Arc::clone(&search.queries))
    };
    let connection = connection.into_inner();
    let mut status = index.status();
    let mut content = index.content_status();
    while let Ok(update) = updates.recv() {
        let mut all = false;
        let mut fresh = Vec::new();
        for update in [update].into_iter().chain(updates.try_iter()) {
            match update {
                Update::All => all = true,
                Update::Fresh(path) => fresh.push(path),
                Update::Stop(path) => forget(&connection, &queries, |at, _| *at == path),
                Update::Departed(name) => {
                    forget(&connection, &queries, |_, live| live.owner == name)
                }
            }
        }
        for path in fresh {
            async_io::block_on(refresh(&connection, &index, &queries, path));
        }
        if all {
            std::thread::sleep(SETTLE);
            for update in updates.try_iter() {
                match update {
                    Update::Stop(path) => forget(&connection, &queries, |at, _| *at == path),
                    Update::Departed(name) => {
                        forget(&connection, &queries, |_, live| live.owner == name)
                    }
                    Update::All | Update::Fresh(_) => {}
                }
            }
            let every: Vec<OwnedObjectPath> = lock(&queries).keys().cloned().collect();
            for path in every {
                async_io::block_on(refresh(&connection, &index, &queries, path));
            }
        }
        let now_content = index.content_status();
        if now_content != content {
            async_io::block_on(announce_content(
                search.signal_emitter(),
                &search.get(),
                now_content,
                content,
            ));
            content = now_content;
        }
        let now = index.status();
        if now != status {
            async_io::block_on(announce(
                search.signal_emitter(),
                &search.get(),
                now,
                status,
            ));
            status = now;
        }
    }
}

fn forget(
    connection: &Connection,
    queries: &Queries,
    gone: impl Fn(&OwnedObjectPath, &Live) -> bool,
) {
    let paths: Vec<OwnedObjectPath> = {
        let mut queries = lock(queries);
        let paths: Vec<OwnedObjectPath> = queries
            .iter()
            .filter(|(path, live)| gone(path, live))
            .map(|(path, _)| path.clone())
            .collect();
        for path in &paths {
            queries.remove(path);
        }
        paths
    };
    for path in paths {
        let _ = async_io::block_on(connection.object_server().remove::<QueryObject, _>(&path));
    }
}

async fn refresh(connection: &Connection, index: &Index, queries: &Queries, path: OwnedObjectPath) {
    let Some((owner, query, scope, gathered)) = lock(queries).get(&path).map(|live| {
        let (query, scope) = (Arc::clone(&live.query), live.scope.clone());
        (live.owner.clone(), query, scope, live.gathered)
    }) else {
        return;
    };
    let Ok(emitter) = SignalEmitter::new(connection, path.clone()) else {
        return;
    };
    let emitter = emitter.set_destination(owner.into());
    if scope.as_ref().is_some_and(|scope| !scope.is_dir()) {
        forget(connection, queries, |at, _| *at == path);
        let _ = QueryObject::failed(
            &emitter,
            "org.freedesktop.DBus.Error.FileNotFound",
            "the query's scope is gone",
        )
        .await;
        return;
    }
    let (mut hits, complete) = index.hits(&query, scope.as_deref());
    let complete = complete && hits.len() <= MAX_ROWS;
    if hits.len() > MAX_ROWS {
        hits.select_nth_unstable_by(MAX_ROWS, |one, other| one.path.cmp(&other.path));
        hits.truncate(MAX_ROWS);
    }
    let rows: HashMap<Vec<u8>, Found> = hits
        .into_iter()
        .map(|hit| {
            let found = (KINDS[hit.kind as usize], hit.size, hit.stamp, hit.tagged);
            (hit.path.into_os_string().into_vec(), found)
        })
        .collect();
    let total = rows.len() as u64;
    let (added, changed, removed) = {
        let mut queries = lock(queries);
        let Some(live) = queries.get_mut(&path) else {
            return;
        };
        let changes = diff(&live.rows, &rows);
        live.rows = rows;
        live.gathered = true;
        changes
    };
    for rows in added.chunks(BATCH) {
        let _ = QueryObject::added(&emitter, rows).await;
    }
    for rows in changed.chunks(BATCH) {
        let _ = QueryObject::changed(&emitter, rows).await;
    }
    for paths in removed.chunks(BATCH) {
        let _ = QueryObject::removed(&emitter, paths).await;
    }
    if !gathered {
        let _ = QueryObject::gathered(&emitter, total, complete).await;
    }
}

async fn announce(
    emitter: &SignalEmitter<'static>,
    search: &Search,
    now: (State, u64, u64),
    before: (State, u64, u64),
) {
    if now.0 != before.0 {
        let _ = search.state_changed(emitter).await;
    }
    if now.1 != before.1 {
        let _ = search.indexed_changed(emitter).await;
    }
    if now.2 != before.2 {
        let _ = search.pending_changed(emitter).await;
    }
}

async fn announce_content(
    emitter: &SignalEmitter<'static>,
    search: &Search,
    now: ContentStatus,
    before: ContentStatus,
) {
    if now.state != before.state {
        let _ = search.content_state_changed(emitter).await;
    }
    if now.files != before.files {
        let _ = search.content_indexed_changed(emitter).await;
    }
    if now.pending != before.pending {
        let _ = search.content_pending_changed(emitter).await;
    }
    if now.quarantined != before.quarantined {
        let _ = search.content_quarantined_changed(emitter).await;
    }
    if now.sandbox != before.sandbox {
        let _ = search.sandbox_changed(emitter).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refresh_reports_new_changed_and_gone_rows_once() {
        let old = HashMap::from([
            (b"/a".to_vec(), ("file", 1, 1, 0)),
            (b"/b".to_vec(), ("file", 2, 2, 0)),
            (b"/c".to_vec(), ("folder", 0, 3, 0)),
            (b"/e".to_vec(), ("file", 7, 7, 0)),
        ]);
        let new = HashMap::from([
            (b"/a".to_vec(), ("file", 1, 1, 0)),
            (b"/b".to_vec(), ("file", 5, 4, 0)),
            (b"/d".to_vec(), ("link", 0, 6, 0)),
            (b"/e".to_vec(), ("file", 7, 7, 9)),
        ]);
        let (mut added, mut changed, removed) = diff(&old, &new);
        added.sort();
        changed.sort();
        assert_eq!(added, [(b"/d".to_vec(), "link", 0, 6)]);
        assert_eq!(
            changed,
            [
                (b"/b".to_vec(), "file", 5, 4),
                (b"/e".to_vec(), "file", 7, 7)
            ]
        );
        assert_eq!(removed, [b"/c".to_vec()]);
        assert_eq!(diff(&new, &new), (Vec::new(), Vec::new(), Vec::new()));
    }
}
