use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs::{OpenOptions, remove_file};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::channel;

use bk::prelude::*;
use bk::symbol::icon_mode;
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use services::cups::{self, Job};

use crate::shared::base::document::first_page;

const PREVIEW_PIXELS: u32 = 128;

pub type Previews = State<HashMap<i32, Bytes>>;

fn preview(job: i32) -> Option<Vec<u8>> {
    let document = cups::document(job).ok()?;
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let file = folder.join(format!("malaysia-print-{}-{job}", std::process::id()));
    let kept = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .and_then(|mut kept| kept.write_all(&document));
    let picture = kept.ok().and_then(|()| first_page(&file, PREVIEW_PIXELS));
    let _ = remove_file(&file);
    icon_mode(&picture?, PREVIEW_PIXELS)
}

pub fn use_previews(jobs: &[Job]) -> Previews {
    let mut previews: Previews = use_state(HashMap::new);
    let (ask, asked) = use_hook(move || {
        let (ask, jobs) = channel::<i32>();
        let (told, mut made) = unbounded();
        std::thread::spawn(move || {
            for job in jobs {
                if let Some(picture) = preview(job)
                    && told.unbounded_send((job, picture)).is_err()
                {
                    return;
                }
            }
        });
        spawn(async move {
            while let Some((job, picture)) = made.next().await {
                previews.write().insert(job, picture.into());
            }
        });
        (ask, Rc::new(RefCell::new(HashSet::new())))
    });
    for job in jobs.iter().filter(|job| job.kilobytes > 0) {
        if asked.borrow_mut().insert(job.id) {
            let _ = ask.send(job.id);
        }
    }
    previews
}
