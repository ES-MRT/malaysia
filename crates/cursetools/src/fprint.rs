use freya_core::prelude::spawn;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_channel::oneshot::{self, Receiver, Sender};
use futures_util::StreamExt;
use futures_util::future::{Either, select};
use zbus::blocking::Connection;
use zbus::proxy::MethodFlags;
use zbus::zvariant::OwnedObjectPath;

use crate::bus::call_authorized;

const FPRINT: &str = "net.reactivated.Fprint";
const MANAGER_PATH: &str = "/net/reactivated/Fprint/Manager";
const MANAGER: &str = "net.reactivated.Fprint.Manager";
const DEVICE: &str = "net.reactivated.Fprint.Device";
const NO_PRINTS: &str = "net.reactivated.Fprint.Error.NoEnrolledPrints";
const OWN_USER: &str = "";

pub const FINGERS: [&str; 10] = [
    "right-thumb",
    "right-index-finger",
    "right-middle-finger",
    "right-ring-finger",
    "right-little-finger",
    "left-thumb",
    "left-index-finger",
    "left-middle-finger",
    "left-ring-finger",
    "left-little-finger",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Reader {
    pub device: OwnedObjectPath,
    pub enrolled: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scan {
    Waiting,
    Passed,
    Again,
    Duplicate,
    Failed,
    Enrolled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enrollment {
    pub scan: Scan,
    pub stages: u32,
}

pub fn reader(bus: &Connection) -> zbus::Result<Reader> {
    let device: OwnedObjectPath = bus
        .call_method(
            Some(FPRINT),
            MANAGER_PATH,
            Some(MANAGER),
            "GetDefaultDevice",
            &(),
        )?
        .body()
        .deserialize()?;
    let enrolled = match bus.call_method(
        Some(FPRINT),
        &device,
        Some(DEVICE),
        "ListEnrolledFingers",
        &(OWN_USER,),
    ) {
        Ok(fingers) => fingers.body().deserialize()?,
        Err(zbus::Error::MethodError(name, ..)) if name.as_str() == NO_PRINTS => Vec::new(),
        Err(error) => return Err(error),
    };
    Ok(Reader { device, enrolled })
}

pub fn delete(bus: &Connection, device: &OwnedObjectPath, finger: &str) -> zbus::Result<()> {
    call_authorized::<_, ()>(bus, FPRINT, device, DEVICE, "Claim", &(OWN_USER,))?;
    let deleted: zbus::Result<()> = call_authorized(
        bus,
        FPRINT,
        device,
        DEVICE,
        "DeleteEnrolledFinger",
        &(finger,),
    );
    let released = call_authorized(bus, FPRINT, device, DEVICE, "Release", &());
    deleted.and(released)
}

pub fn enroll(
    device: OwnedObjectPath,
    finger: &'static str,
    mut on_scan: impl FnMut(Enrollment) + 'static,
) -> Sender<()> {
    let (sender, mut scans) = unbounded();
    let (cancel, cancelled) = oneshot::channel();
    std::thread::spawn(move || {
        if let Err(error) = async_io::block_on(follow_scans(&device, finger, &sender, cancelled)) {
            eprintln!("fingerprint enrollment: {error}");
            let _ = sender.unbounded_send(Enrollment {
                scan: Scan::Failed,
                stages: 0,
            });
        }
    });
    spawn(async move {
        while let Some(scan) = scans.next().await {
            on_scan(scan);
        }
    });
    cancel
}

async fn follow_scans(
    device: &OwnedObjectPath,
    finger: &str,
    scans: &UnboundedSender<Enrollment>,
    mut cancelled: Receiver<()>,
) -> zbus::Result<()> {
    let bus = zbus::Connection::system().await?;
    let reader: zbus::Proxy = zbus::proxy::Builder::new(&bus)
        .destination(FPRINT)?
        .path(device)?
        .interface(DEVICE)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await?;
    let asking = MethodFlags::AllowInteractiveAuth.into();
    let mut statuses = reader.receive_signal("EnrollStatus").await?;
    reader
        .call_with_flags::<_, _, ()>("Claim", asking, &(OWN_USER,))
        .await?;
    let stages = reader.get_property::<i32>("num-enroll-stages").await?;
    let stages = u32::try_from(stages).unwrap_or_default();
    reader
        .call_with_flags::<_, _, ()>("EnrollStart", asking, &(finger,))
        .await?;
    let _ = scans.unbounded_send(Enrollment {
        scan: Scan::Waiting,
        stages,
    });
    while let Either::Left((Some(status), _)) = select(statuses.next(), &mut cancelled).await {
        let (result, done): (String, bool) = status.body().deserialize()?;
        let _ = scans.unbounded_send(Enrollment {
            scan: scan(&result, done),
            stages,
        });
        if done {
            break;
        }
    }
    reader.call::<_, _, ()>("EnrollStop", &()).await?;
    reader.call("Release", &()).await
}

fn scan(status: &str, done: bool) -> Scan {
    match status {
        "enroll-completed" => Scan::Enrolled,
        "enroll-duplicate" => Scan::Duplicate,
        "enroll-stage-passed" => Scan::Passed,
        _ if done => Scan::Failed,
        _ => Scan::Again,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_status_asks_for_another_touch_until_the_reader_says_it_ended() {
        assert_eq!(scan("enroll-too-fast", false), Scan::Again);
        assert_eq!(scan("enroll-unknown-error", true), Scan::Failed);
        assert_eq!(scan("enroll-stage-passed", false), Scan::Passed);
        assert_eq!(scan("enroll-completed", true), Scan::Enrolled);
    }
}
