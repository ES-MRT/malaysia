use std::time::Duration;

use freya_core::prelude::*;
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;

pub fn use_polled<T: Send + PartialEq + 'static>(
    every: Duration,
    first: impl FnOnce() -> T,
    read: impl FnMut() -> T + Send + 'static,
) -> State<T> {
    let mut latest = use_state(first);
    use_hook(move || {
        let mut read = read;
        let (sender, mut readings) = unbounded();
        std::thread::spawn(move || {
            while sender.unbounded_send(read()).is_ok() {
                std::thread::sleep(every);
            }
        });
        spawn(async move {
            while let Some(reading) = readings.next().await {
                latest.set_if_modified(reading);
            }
        });
    });
    latest
}
