use zbus::blocking::Connection;

const PATH: &str = "/org/malaysia/Activity";

#[derive(Default)]
struct Activity {
    client: String,
    accessed: Vec<String>,
}

#[zbus::interface(name = "org.malaysia.Activity1")]
impl Activity {
    #[zbus(property)]
    fn client(&self) -> String {
        self.client.clone()
    }

    #[zbus(property)]
    fn accessed(&self) -> Vec<String> {
        self.accessed.clone()
    }
}

pub fn serve(bus: &Connection) -> zbus::Result<()> {
    bus.object_server().at(PATH, Activity::default())?;
    bus.request_name(format!("org.malaysia.Mcp.p{}", std::process::id()))
}

pub fn record(bus: &Connection, client: &str, app_id: &str) {
    let Ok(activity) = bus.object_server().interface::<_, Activity>(PATH) else {
        return;
    };
    if activity
        .get()
        .accessed
        .last()
        .is_some_and(|last| last == app_id)
    {
        return;
    }
    {
        let mut activity = activity.get_mut();
        activity.client = client.to_owned();
        activity.accessed.retain(|app| app != app_id);
        activity.accessed.push(app_id.to_owned());
    }
    let told = zbus::block_on(activity.get().accessed_changed(activity.signal_emitter()));
    if let Err(error) = told {
        eprintln!("the activity indicator was not told: {error}");
    }
}
