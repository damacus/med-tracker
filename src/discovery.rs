use url::Url;

pub struct DiscoveryRecord {
    pub name: String,
    pub port: u16,
    pub properties: [(&'static str, String); 2],
}

impl DiscoveryRecord {
    pub const SERVICE: &str = "_medtracker._tcp.local.";

    pub fn new(enabled: bool, name: &str, origin: &Url) -> Option<Self> {
        let name = name.trim();
        if !enabled
            || name.is_empty()
            || name.len() > 63
            || name.chars().any(char::is_control)
            || origin.scheme() != "https"
            || origin.host().is_none()
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
        {
            return None;
        }
        let port = origin.port_or_known_default().filter(|port| *port != 0)?;
        let address = origin.origin().ascii_serialization();
        if address.len() + "origin=".len() > 255 {
            return None;
        }
        Some(Self {
            name: name.to_owned(),
            port,
            properties: [("v", "1".to_owned()), ("origin", address)],
        })
    }
}

fn service(
    web: bool,
    settings: Option<&serde_json::Value>,
    origin: &Url,
) -> Option<mdns_sd::ServiceInfo> {
    use crate::models::settings::{flag, text};

    let enabled = web && flag(settings, &["discovery", "enabled"]) == Some(true);
    let name = text(settings, &["discovery", "name"]).unwrap_or("MedTracker");
    let record = DiscoveryRecord::new(enabled, name, origin)?;
    let hostname = format!("medtracker-{}.local.", uuid::Uuid::new_v4().simple());
    mdns_sd::ServiceInfo::new(
        DiscoveryRecord::SERVICE,
        &record.name,
        &hostname,
        "",
        record.port,
        &record.properties[..],
    )
    .ok()
    .map(mdns_sd::ServiceInfo::enable_addr_auto)
}

struct Advertisement {
    daemon: mdns_sd::ServiceDaemon,
    fullname: String,
}

impl Advertisement {
    fn register(info: mdns_sd::ServiceInfo) -> mdns_sd::Result<Self> {
        let daemon = mdns_sd::ServiceDaemon::new()?;
        let fullname = info.get_fullname().to_owned();
        if let Err(error) = daemon.register(info) {
            let _ = daemon.shutdown();
            return Err(error);
        }
        Ok(Self { daemon, fullname })
    }
}

impl Drop for Advertisement {
    fn drop(&mut self) {
        if let Ok(done) = self.daemon.unregister(&self.fullname) {
            let _ = done.recv_timeout(std::time::Duration::from_secs(1));
        }
        if let Ok(done) = self.daemon.shutdown() {
            let _ = done.recv_timeout(std::time::Duration::from_secs(1));
        }
    }
}

pub(crate) async fn start(boot: &loco_rs::boot::BootResult) {
    let ctx = &boot.app_context;
    let settings = ctx.config.settings.as_ref();
    if boot.router.is_none()
        || crate::models::settings::flag(settings, &["discovery", "enabled"]) != Some(true)
    {
        return;
    }
    let Some(info) = crate::models::settings::public_origin(ctx)
        .ok()
        .and_then(|origin| service(boot.router.is_some(), settings, &origin))
    else {
        tracing::warn!("Skipping Bonjour because the HTTPS origin or service name is invalid");
        return;
    };
    match tokio::task::spawn_blocking(move || Advertisement::register(info)).await {
        Ok(Ok(advertisement)) => ctx.shared_store.insert(advertisement),
        _ => tracing::warn!("Bonjour registration failed, continuing without local discovery"),
    }
}

pub(crate) async fn stop(ctx: &loco_rs::app::AppContext) {
    if let Some(advertisement) = ctx.shared_store.remove::<Advertisement>() {
        let _ = tokio::task::spawn_blocking(move || drop(advertisement)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_builds_only_opted_in_web_services() {
        let origin = Url::parse("https://proxy.example:8443").unwrap();
        let settings = serde_json::json!({"discovery": {"enabled": true, "name": "Home"}});
        assert!(service(false, Some(&settings), &origin).is_none());
        assert!(service(true, None, &origin).is_none());
        let info = service(true, Some(&settings), &origin).unwrap();
        assert_eq!(info.get_fullname(), "Home._medtracker._tcp.local.");
        assert_eq!(info.get_port(), 8443);
        assert_eq!(info.get_property_val_str("v"), Some("1"));
        assert_eq!(
            info.get_property_val_str("origin"),
            Some("https://proxy.example:8443")
        );
        assert!(info.is_addr_auto());
    }

    #[test]
    fn discovery_requires_opt_in_and_https() {
        let origin = Url::parse("https://proxy.example:8443/").unwrap();
        assert!(DiscoveryRecord::new(false, "Home", &origin).is_none());
        assert!(DiscoveryRecord::new(true, "", &origin).is_none());
        for invalid in [
            "http://proxy.example/",
            "https://user@proxy.example/",
            "https://proxy.example/?token=private",
            "https://proxy.example:0/",
        ] {
            assert!(DiscoveryRecord::new(true, "Home", &Url::parse(invalid).unwrap()).is_none());
        }
        let record = DiscoveryRecord::new(true, "Home", &origin).unwrap();
        assert_eq!(record.port, 8443);
        assert_eq!(record.properties[0], ("v", "1".to_owned()));
        assert_eq!(record.properties[1].0, "origin");
        assert_eq!(record.properties[1].1, "https://proxy.example:8443");
    }
}
