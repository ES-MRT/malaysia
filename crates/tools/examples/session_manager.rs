use zbus::blocking::connection::Builder;

struct Manager {
    environment: Vec<String>,
}

#[zbus::interface(name = "org.freedesktop.systemd1.Manager")]
impl Manager {
    #[zbus(property)]
    fn environment(&self) -> Vec<String> {
        self.environment.clone()
    }
}

fn main() -> zbus::Result<()> {
    let environment = std::env::args().skip(1).collect();
    let _served = Builder::session()?
        .name("org.freedesktop.systemd1")?
        .serve_at("/org/freedesktop/systemd1", Manager { environment })?
        .build()?;
    loop {
        std::thread::park();
    }
}
