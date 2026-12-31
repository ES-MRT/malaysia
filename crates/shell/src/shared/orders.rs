use std::collections::HashMap;

use zbus::zvariant::Value;

use crate::shared::base::bus::session;

pub const FDO_NAME: &str = "org.freedesktop.Notifications";
pub const FDO_PATH: &str = "/org/freedesktop/Notifications";

pub(crate) fn notify(app: &str, icon: &str, summary: &str, body: &str) -> zbus::Result<()> {
    session()?
        .call_method(
            Some(FDO_NAME),
            FDO_PATH,
            Some(FDO_NAME),
            "Notify",
            &(
                app,
                0u32,
                icon,
                summary,
                body,
                Vec::<&str>::new(),
                HashMap::<&str, Value>::new(),
                -1i32,
            ),
        )
        .map(drop)
}
