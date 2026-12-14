//! Execute only a fresh fwupd upgrade for the confirmed USB connection.
use super::{
    FirmwareTarget, Row, SERVICE, TargetMatch, fwupd_target, model_guid, string, supported,
    unique_usb_model, upgrade_rows, version,
};
use crate::{
    devices::{Connections, Device},
    error::{Error, Result},
};
use rustix::{
    event::{PollFd, PollFlags, poll},
    process::{Pid, PidfdFlags, pidfd_open},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, Write},
    os::fd::{AsFd, OwnedFd},
    path::Path,
    time::{Duration, Instant},
};
use ureq::{
    Agent,
    http::Uri,
    tls::{RootCerts, TlsConfig},
};
use uuid::Uuid;
use zbus::{
    blocking::{Connection, Proxy, connection::Builder, fdo::DBusProxy},
    proxy::MethodFlags,
    zvariant::{Array, Fd},
};

const MAX_CABINET_BYTES: u64 = 256 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallResult {
    Verified,
    CheckAgain,
}

#[derive(Debug, Eq, PartialEq)]
struct Offer {
    checksum: String,
    locations: Vec<Uri>,
}

pub(crate) struct ConfirmedOffer<'a> {
    pub target_id: &'a str,
    pub checksum: &'a str,
}

struct Selection<'a> {
    installed: &'a str,
    selected: &'a str,
    checked: Option<ConfirmedOffer<'a>>,
}

pub(crate) fn install(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    installed: &str,
    selected: &str,
    checked: Option<ConfirmedOffer<'_>>,
    on_uncertain: impl Fn(),
) -> Result<InstallResult> {
    let lookup = system_connection(Duration::from_secs(3))?;
    // A client timeout cannot cancel an Install that has already reached fwupd.
    let installer = Connection::system().map_err(|_| system_unavailable())?;
    if installer.server_guid() != lookup.server_guid() {
        return Err(system_unavailable());
    }
    let bus = DBusProxy::new(&lookup).map_err(|_| system_unavailable())?;
    let service = SERVICE.try_into().expect("static fwupd bus name");
    let owner = match bus.get_name_owner(SERVICE.try_into().expect("static fwupd bus name")) {
        Ok(owner) => owner,
        Err(zbus::fdo::Error::NameHasNoOwner(_)) => {
            bus.start_service_by_name(service, 0)
                .map_err(|_| system_unavailable())?;
            bus.get_name_owner(SERVICE.try_into().expect("static fwupd bus name"))
                .map_err(|_| system_unavailable())?
        }
        Err(_) => return Err(system_unavailable()),
    };
    let process = daemon_process(&bus, &lookup, (&owner).into())?;
    let bus = FirmwareBus {
        lookup: Proxy::new(&lookup, owner.clone(), "/", SERVICE)
            .map_err(|_| system_unavailable())?,
        installer: Proxy::new(&installer, owner, "/", SERVICE).map_err(|_| system_unavailable())?,
        process: Some(&process),
        on_uncertain: &on_uncertain,
    };
    install_with(
        sysfs,
        connections,
        device,
        Selection {
            installed,
            selected,
            checked,
        },
        &bus,
        download,
    )
}

struct FirmwareBus<'a> {
    lookup: Proxy<'a>,
    installer: Proxy<'a>,
    process: Option<&'a OwnedFd>,
    on_uncertain: &'a dyn Fn(),
}

fn daemon_process(
    bus: &DBusProxy<'_>,
    connection: &Connection,
    owner: zbus::names::BusName<'_>,
) -> Result<OwnedFd> {
    let unavailable = || {
        Error::Unavailable("Could not track the system firmware service for installation".into())
    };
    let credentials = bus
        .get_connection_credentials(owner.clone())
        .map_err(|_| unavailable())?;
    if let Some(fd) = credentials.process_fd() {
        return fd.as_fd().try_clone_to_owned().map_err(|_| unavailable());
    }
    // Older buses only report a numeric PID. Confirm that the bus sees our
    // PID namespace and that the unique peer survived opening its process FD.
    let own_name = connection.unique_name().ok_or_else(unavailable)?;
    if bus.get_connection_unix_process_id(own_name.into()).ok() != Some(std::process::id()) {
        return Err(unavailable());
    }
    let pid = credentials
        .process_id()
        .and_then(|pid| i32::try_from(pid).ok())
        .and_then(Pid::from_raw)
        .ok_or_else(unavailable)?;
    let fd = pidfd_open(pid, PidfdFlags::empty()).map_err(|_| unavailable())?;
    if !bus.name_has_owner(owner).unwrap_or(false) {
        return Err(unavailable());
    }
    Ok(fd)
}

fn system_connection(timeout: Duration) -> Result<Connection> {
    Builder::system()
        .and_then(|builder| builder.method_timeout(timeout).build())
        .map_err(|_| system_unavailable())
}

fn system_unavailable() -> Error {
    Error::Unavailable("Could not connect to the system firmware service".into())
}

fn install_with(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    selection: Selection<'_>,
    bus: &FirmwareBus<'_>,
    download: impl FnOnce(&Offer) -> Result<File>,
) -> Result<InstallResult> {
    let Selection {
        installed,
        selected,
        checked,
    } = selection;
    if !supported(device) || installed == selected {
        return Err(Error::Unavailable(
            "Select a newer release for a direct Logitech USB device".into(),
        ));
    }
    let fwupd = &bus.lookup;
    let guid = model_guid(&device.usb_id).ok_or_else(usb_changed)?;
    let check_usb = || -> Result<()> {
        let path = connections
            .current_usb_path(sysfs, device)
            .ok_or_else(usb_changed)?;
        if !unique_usb_model(sysfs, path, &device.usb_id)? {
            return Err(Error::Unavailable(
                "More than one USB device matches this model".into(),
            ));
        }
        Ok(())
    };
    check_usb()?;
    let target = install_target(fwupd, guid, installed)?;
    let offer = find_offer(fwupd, &target.id, selected)?;
    if checked.is_some_and(|approved| {
        target.id != approved.target_id || offer.checksum != approved.checksum
    }) {
        return Err(offer_changed());
    }
    let mut cabinet = download(&offer)?;
    // Pin the bytes of the freshly selected offer. Ask fwupd to inspect them
    // before submitting the same open file for authorization and installation.
    let details: Vec<Row> = fwupd
        .call("GetDetails", &(Fd::from(&cabinet),))
        .map_err(|_| {
            Error::Unavailable("fwupd could not inspect the downloaded firmware".into())
        })?;
    verify_details(&details, &target, selected, &offer.checksum)?;
    cabinet.rewind()?;
    let current = install_target(fwupd, guid, installed)?;
    if current != target
        || find_offer(fwupd, &target.id, selected)? != offer
        || install_target(fwupd, guid, installed)? != target
    {
        return Err(offer_changed());
    }
    check_usb()?;
    if crate::service::TERMINATE.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(Error::Unavailable(
            "Firmware installation was cancelled before submission".into(),
        ));
    }
    let result: zbus::Result<Option<()>> = bus.installer.call_with_flags(
        "Install",
        MethodFlags::AllowInteractiveAuth.into(),
        &(target.id.as_str(), Fd::from(&cabinet), Row::new()),
    );
    match result {
        Ok(Some(())) => {}
        Err(error) if terminal_install_error(&bus.installer, &error) => {
            return Err(install_error(error));
        }
        _ => {
            (bus.on_uncertain)();
            if let Some(process) = bus.process {
                wait_for_daemon_exit(process);
            }
            return Err(install_unconfirmed());
        }
    }
    // fwupd can apply an update later or reconnect the hardware while flashing.
    // Only claim a verified live version on the still-observed connection.
    if check_usb().is_ok()
        && matches!(fwupd_target(fwupd, guid), Ok(TargetMatch::Matched(current))
        if current.id == target.id && current.installed.as_deref() == Some(selected))
        && check_usb().is_ok()
    {
        Ok(InstallResult::Verified)
    } else {
        Ok(InstallResult::CheckAgain)
    }
}

fn install_target(fwupd: &Proxy<'_>, guid: Uuid, installed: &str) -> Result<FirmwareTarget> {
    match fwupd_target(fwupd, guid)? {
        TargetMatch::Matched(target) if target.installed.as_deref() == Some(installed) => {
            if target.composite_shared {
                return Err(Error::Unavailable("fwupd groups this device with other components. Use the system firmware updater for the group.".into()));
            }
            Ok(target)
        }
        _ => Err(offer_changed()),
    }
}

fn find_offer(fwupd: &Proxy<'_>, id: &str, selected: &str) -> Result<Offer> {
    let rows = upgrade_rows(fwupd, id)?;
    let resolve = |row: &Row| -> Result<Offer> {
        let remotes = match string(row, "RemoteId") {
            Some(_) => fwupd
                .call::<_, _, Vec<Row>>("GetRemotes", &())
                .map_err(|_| {
                    Error::Unavailable(
                        "Could not check the configured fwupd download source".into(),
                    )
                })?,
            None => Vec::new(),
        };
        parse_offer(row, &remotes)
    };
    let mut selected_rows = rows
        .iter()
        .filter(|row| version(row).as_deref() == Some(selected));
    let row = selected_rows.next().ok_or_else(offer_changed)?;
    let offer = resolve(row)?;
    for row in selected_rows {
        if resolve(row)? != offer {
            return Err(Error::Unavailable(
                "fwupd lists different downloads for this firmware version".into(),
            ));
        }
    }
    Ok(offer)
}

fn parse_offer(row: &Row, remotes: &[Row]) -> Result<Offer> {
    let checksum = offer_checksum(row).ok_or_else(|| {
        Error::Unavailable("fwupd did not provide one SHA-256 checksum for this upgrade".into())
    })?;
    let mirror = download_mirror(row, remotes)?;
    let mut locations: Vec<_> = row
        .get("Locations")
        .and_then(|value| <&Array>::try_from(value).ok())
        .into_iter()
        .flat_map(|values| values.iter())
        .filter_map(|value| <&str>::try_from(value).ok())
        .chain(string(row, "Uri"))
        .filter_map(|location| download_location(location, mirror.as_ref()))
        .collect();
    locations.sort_unstable_by_key(Uri::to_string);
    locations.dedup();
    if locations.is_empty() {
        return Err(Error::Unavailable(
            "fwupd did not provide an HTTPS download for this upgrade".into(),
        ));
    }
    Ok(Offer {
        checksum,
        locations,
    })
}

fn offer_checksum(row: &Row) -> Option<String> {
    let mut checksums: Vec<_> = string(row, "Checksum")
        .unwrap_or_default()
        .split(',')
        .filter(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .collect();
    checksums.sort_unstable();
    checksums.dedup();
    let [checksum] = checksums.as_slice() else {
        return None;
    };
    Some(checksum.clone())
}

pub(super) fn offer_checksums(rows: &[Row]) -> BTreeMap<String, String> {
    let mut checksums = BTreeMap::<String, Option<String>>::new();
    for row in rows {
        let Some(version) = version(row) else {
            continue;
        };
        let digest = offer_checksum(row);
        checksums
            .entry(version)
            .and_modify(|previous| {
                if *previous != digest {
                    *previous = None;
                }
            })
            .or_insert(digest);
    }
    checksums
        .into_iter()
        .filter_map(|(version, digest)| digest.map(|digest| (version, digest)))
        .collect()
}

fn download_mirror(row: &Row, remotes: &[Row]) -> Result<Option<Uri>> {
    let Some(id) = string(row, "RemoteId") else {
        return Ok(None);
    };
    let mut matching = remotes
        .iter()
        .filter(|row| string(row, "RemoteId") == Some(id));
    let remote = matching
        .next()
        .filter(|remote| {
            remote
                .get("Enabled")
                .and_then(|value| bool::try_from(value).ok())
                == Some(true)
        })
        .filter(|_| matching.next().is_none())
        .ok_or_else(|| {
            Error::Unavailable("The firmware’s configured download source is unavailable".into())
        })?;
    let Some(base) = string(remote, "FirmwareBaseUri") else {
        return Ok(None);
    };
    https_uri(base)
        .filter(|uri| uri.query().is_none())
        .map(Some)
        .ok_or_else(|| {
            Error::Unavailable("The configured firmware mirror needs an HTTPS base URL".into())
        })
}

fn download_location(location: &str, mirror: Option<&Uri>) -> Option<Uri> {
    let Some(mirror) = mirror else {
        return https_uri(location);
    };
    let uri = location.parse::<Uri>().ok();
    let path = uri.as_ref().map(Uri::path).unwrap_or(location);
    let basename = path.rsplit('/').next()?;
    if basename.is_empty()
        || basename == "."
        || basename == ".."
        || !basename
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte))
    {
        return None;
    }
    https_uri(&format!(
        "{}/{}",
        mirror.to_string().trim_end_matches('/'),
        basename
    ))
}

fn https_uri(input: &str) -> Option<Uri> {
    let uri = input.parse::<Uri>().ok()?;
    (uri.scheme_str() == Some("https")
        && uri.host().is_some()
        && uri
            .authority()
            .is_some_and(|authority| !authority.as_str().contains('@')))
    .then_some(uri)
}

fn verify_details(
    rows: &[Row],
    target: &FirmwareTarget,
    selected: &str,
    cabinet_checksum: &str,
) -> Result<()> {
    // fwupd can queue every matching component in a cabinet. It describes the
    // container separately and can identify the remote that supplied it.
    const TRUSTED_PAYLOAD_AND_METADATA: u64 = 3;
    if let [row] = rows
        && super::guids(row).any(|guid| target.guids.contains(&guid))
        && string(row, "DeviceId").is_none_or(|id| id == target.id)
        && let Some(releases) = row.get("Release").and_then(|value| value.try_clone().ok())
        && let Ok(releases) = Vec::<Row>::try_from(releases)
    {
        let mut firmware = releases
            .iter()
            .filter(|row| !cabinet_details(row, cabinet_checksum));
        if let Some(release) = firmware.next()
            && firmware.next().is_none()
            && version(release).as_deref() == Some(selected)
            && release
                .get("TrustFlags")
                .and_then(|flags| u64::try_from(flags).ok())
                .is_some_and(|flags| {
                    flags & TRUSTED_PAYLOAD_AND_METADATA == TRUSTED_PAYLOAD_AND_METADATA
                })
        {
            return Ok(());
        }
    }
    Err(Error::Unavailable(
        "fwupd did not report one trusted release for the selected device and version".into(),
    ))
}

fn cabinet_details(row: &Row, checksum: &str) -> bool {
    row.keys()
        .all(|key| matches!(key.as_str(), "Checksum" | "RemoteId"))
        && string(row, "Checksum").is_some_and(|digests| {
            digests
                .split(',')
                .any(|digest| digest.eq_ignore_ascii_case(checksum))
        })
}

fn download(offer: &Offer) -> Result<File> {
    let deadline = Instant::now() + DOWNLOAD_TIMEOUT;
    let mut error = Error::Timeout;
    for uri in &offer.locations {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let agent: Agent = Agent::config_builder()
            .https_only(true)
            .max_redirects(4)
            .timeout_global(Some(remaining))
            .tls_config(
                TlsConfig::builder()
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .build()
            .into();
        match agent.get(uri).call() {
            Ok(mut response) => match verify_download(
                response.body_mut().as_reader(),
                &offer.checksum,
                MAX_CABINET_BYTES,
            ) {
                Ok(file) => return Ok(file),
                Err(issue) => error = issue,
            },
            Err(_) => {
                error =
                    Error::Unavailable("Could not download the firmware upgrade over HTTPS".into());
            }
        }
    }
    Err(error)
}

fn verify_download(mut input: impl Read, expected: &str, limit: u64) -> Result<File> {
    let mut output = tempfile::tempfile()?;
    let mut digest = Sha256::new();
    let mut bytes = 0;
    let mut buffer = [0; 32 * 1024];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        if bytes > limit {
            return Err(Error::Unavailable(
                "The firmware download exceeded the size limit".into(),
            ));
        }
        let chunk = &buffer[..count];
        digest.update(chunk);
        output.write_all(chunk)?;
    }
    if bytes == 0 || format!("{:x}", digest.finalize()) != expected {
        return Err(Error::Unavailable(
            "The firmware download did not match fwupd’s SHA-256 checksum".into(),
        ));
    }
    output.rewind()?;
    Ok(output)
}

fn usb_changed() -> Error {
    Error::Unavailable("The selected USB connection changed. Check for updates again.".into())
}

fn offer_changed() -> Error {
    Error::Unavailable(
        "The fwupd device or selected upgrade changed. Check for updates again.".into(),
    )
}

fn install_unconfirmed() -> Error {
    Error::Unavailable(
        "fwupd did not confirm the result. Check the installed version before retrying.".into(),
    )
}

fn terminal_install_error(installer: &Proxy<'_>, error: &zbus::Error) -> bool {
    let zbus::Error::MethodError(name, _, reply) = error else {
        return false;
    };
    let header = reply.header();
    let sender = header.sender().map(|name| name.as_str());
    !installer.connection().is_bus()
        || sender == Some(installer.destination().as_str())
        || (sender == Some("org.freedesktop.DBus")
            && name.as_str() == "org.freedesktop.DBus.Error.AccessDenied")
}

fn wait_for_daemon_exit(process: &OwnedFd) {
    // A lost connection can precede completion. Only exit of the pinned daemon
    // proves that it can no longer be executing this update.
    let mut fds = [PollFd::new(process, PollFlags::IN)];
    loop {
        match poll(&mut fds, None) {
            Ok(_) if fds[0].revents().intersects(PollFlags::IN | PollFlags::HUP) => break,
            Err(rustix::io::Errno::INTR) => continue,
            _ => std::thread::sleep(Duration::from_secs(1)),
        }
    }
}

fn install_error(error: zbus::Error) -> Error {
    if let zbus::Error::MethodError(name, detail, _) = error {
        return match name.as_str() {
            "org.freedesktop.fwupd.AuthFailed" | "org.freedesktop.DBus.Error.AccessDenied" => {
                Error::Unavailable(
                    "Firmware installation authorization was denied or unavailable".into(),
                )
            }
            "org.freedesktop.fwupd.NeedsUserAction" => {
                let instructions: String = detail
                    .unwrap_or_default()
                    .chars()
                    .filter(|character| !character.is_control() || *character == '\n')
                    .take(500)
                    .collect();
                let instructions = instructions.trim();
                if instructions.is_empty() {
                    Error::Unavailable("fwupd requires the device to be put in update mode. Check for updates again afterward.".into())
                } else {
                    Error::Unavailable(format!(
                        "fwupd needs you to prepare the device. {instructions} Check for updates again afterward."
                    ))
                }
            }
            "org.freedesktop.fwupd.InvalidFile" => {
                Error::Unavailable("fwupd rejected the firmware cabinet or its signature".into())
            }
            _ => install_unconfirmed(),
        };
    }
    install_unconfirmed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::{fs::symlink, net::UnixStream},
        sync::{Arc, Mutex},
    };
    use zbus::zvariant::{OwnedFd, OwnedValue, Value};

    const CONTENTS: &[u8] = b"synthetic signed cabinet";
    const DEVICE_ID: &str = "1122334455667788990011223344556677889900";

    fn checksum() -> String {
        format!("{:x}", Sha256::digest(CONTENTS))
    }

    fn field(value: impl Into<Value<'static>>) -> OwnedValue {
        OwnedValue::try_from(value.into()).unwrap()
    }

    fn release() -> Row {
        [
            ("Version".into(), field(String::from("2.0"))),
            ("Checksum".into(), field(checksum())),
            (
                "Locations".into(),
                field(vec!["https://example.test/upgrade.cab".to_owned()]),
            ),
        ]
        .into()
    }

    #[test]
    fn selected_download_requires_one_hash_and_https() {
        let mut row = release();
        let expected = parse_offer(&row, &[]).unwrap();
        row.insert(
            "Checksum".into(),
            field(format!("{},{}", checksum().to_uppercase(), "0".repeat(40))),
        );
        assert_eq!(parse_offer(&row, &[]).unwrap(), expected);
        row.insert(
            "Checksum".into(),
            field(format!("{},{}", checksum(), "0".repeat(64))),
        );
        assert!(parse_offer(&row, &[]).is_err());
        row = release();
        row.insert(
            "Locations".into(),
            field(vec![
                "http://example.test/upgrade.cab".to_owned(),
                "file:///usr/share/upgrade.cab".to_owned(),
                "https://identity@example.test/upgrade.cab".to_owned(),
            ]),
        );
        assert!(parse_offer(&row, &[]).is_err());
    }

    #[test]
    fn configured_mirror_overrides_the_offer_host_without_downgrading_transport() {
        let mut row = release();
        row.insert("RemoteId".into(), field(String::from("lvfs")));
        let remote: Row = [
            ("RemoteId".into(), field(String::from("lvfs"))),
            ("Enabled".into(), field(true)),
            (
                "FirmwareBaseUri".into(),
                field(String::from("https://mirror.test/downloads")),
            ),
        ]
        .into();
        let offer = parse_offer(&row, &[remote]).unwrap();
        assert_eq!(
            offer.locations[0],
            "https://mirror.test/downloads/upgrade.cab"
        );
        assert!(parse_offer(&row, &[]).is_err());
    }

    #[test]
    fn cabinet_is_rewound_and_rejects_mismatched_empty_or_oversize_payloads() {
        let mut file = verify_download(CONTENTS, &checksum(), CONTENTS.len() as u64).unwrap();
        let mut output = Vec::new();
        file.read_to_end(&mut output).unwrap();
        assert_eq!(output, CONTENTS);
        assert!(verify_download(CONTENTS, &checksum(), CONTENTS.len() as u64 - 1).is_err());
        assert!(verify_download(b"replacement".as_slice(), &checksum(), 64).is_err());
        assert!(verify_download([].as_slice(), &checksum(), 64).is_err());
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Scenario {
        Verified,
        Unsigned,
        ReplacedOffer,
        MismatchedCabinetDigest,
        ReconnectDuringReadback,
        NeedsUserAction,
        Staged,
        Composite,
    }

    #[derive(Debug, zbus::DBusError)]
    #[zbus(prefix = "org.freedesktop.fwupd")]
    enum InstallFailure {
        NeedsUserAction(String),
    }

    struct FirmwareService {
        guid: Uuid,
        inspected: bool,
        installed: bool,
        scenario: Scenario,
        usb_devnum: std::path::PathBuf,
        calls: Arc<Mutex<Vec<&'static str>>>,
    }

    #[zbus::interface(name = "org.freedesktop.fwupd")]
    impl FirmwareService {
        fn get_devices(&self) -> Vec<Row> {
            if self.installed && self.scenario == Scenario::ReconnectDuringReadback {
                fs::write(&self.usb_devnum, "15\n").unwrap();
            }
            let version = if self.installed && self.scenario != Scenario::Staged {
                "2.0"
            } else {
                "1.0"
            };
            let mut selected: Row = [
                ("Guid".into(), field(vec![self.guid.to_string()])),
                ("DeviceId".into(), field(DEVICE_ID.to_owned())),
                ("Version".into(), field(version.to_owned())),
            ]
            .into();
            if self.scenario == Scenario::Composite {
                selected.insert("CompositeId".into(), field(String::from("group")));
                return vec![
                    selected,
                    [("CompositeId".into(), field(String::from("group")))].into(),
                ];
            }
            vec![selected]
        }

        fn get_upgrades(&self, id: &str) -> Vec<Row> {
            assert_eq!(id, DEVICE_ID);
            let mut row = release();
            if self.inspected && self.scenario == Scenario::ReplacedOffer {
                row.insert("Checksum".into(), field("0".repeat(64)));
            }
            vec![row]
        }

        fn get_details(&mut self, cabinet: OwnedFd) -> Vec<Row> {
            self.calls.lock().unwrap().push("inspect");
            Self::read_cabinet(cabinet);
            self.inspected = true;
            let mut details = release();
            let flags = if self.scenario == Scenario::Unsigned {
                1_u64
            } else {
                3
            };
            details.insert("TrustFlags".into(), field(flags));
            vec![
                [
                    ("Guid".into(), field(vec![self.guid.to_string()])),
                    ("DeviceId".into(), field(DEVICE_ID.to_owned())),
                    (
                        "Release".into(),
                        field(vec![
                            details,
                            [
                                (
                                    "Checksum".into(),
                                    field(if self.scenario == Scenario::MismatchedCabinetDigest {
                                        "0".repeat(64)
                                    } else {
                                        format!("{},{}", checksum(), "1".repeat(40))
                                    }),
                                ),
                                ("RemoteId".into(), field("local-fixture".to_owned())),
                            ]
                            .into(),
                        ]),
                    ),
                ]
                .into(),
            ]
        }

        fn install(
            &mut self,
            id: &str,
            cabinet: OwnedFd,
            options: Row,
        ) -> std::result::Result<(), InstallFailure> {
            self.calls.lock().unwrap().push("install");
            assert!(self.inspected);
            assert_eq!(id, DEVICE_ID);
            assert!(options.is_empty(), "fwupd must use normal install policy");
            Self::read_cabinet(cabinet);
            if self.scenario == Scenario::NeedsUserAction {
                return Err(InstallFailure::NeedsUserAction(
                    "Hold the camera button, then reconnect the USB cable.".into(),
                ));
            }
            self.installed = true;
            Ok(())
        }
    }

    impl FirmwareService {
        fn read_cabinet(cabinet: OwnedFd) {
            let fd: std::os::fd::OwnedFd = cabinet.into();
            let mut bytes = Vec::new();
            File::from(fd).read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, CONTENTS);
        }
    }

    #[test]
    fn cabinet_and_fresh_offer_bind_install_to_one_device_and_version() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let bus = root.join("bus/usb/devices");
        let usb = root.join("devices/usb5/5-2");
        let video = root.join("class/video4linux/video0");
        let interface = usb.join("5-2:1.0");
        for dir in [&bus, &video, &interface] {
            fs::create_dir_all(dir).unwrap();
        }
        for (attr, value) in [
            ("idVendor", "046d"),
            ("idProduct", "086b"),
            ("busnum", "5"),
            ("devnum", "14"),
        ] {
            fs::write(usb.join(attr), format!("{value}\n")).unwrap();
        }
        symlink(&usb, bus.join("5-2")).unwrap();
        symlink(&interface, video.join("device")).unwrap();
        let (devices, connections) = crate::devices::discover_with_connections(root);
        let [device] = devices.as_slice() else {
            panic!("expected one BRIO camera");
        };
        let guid = model_guid(&device.usb_id).unwrap();

        for (scenario, expected, expected_calls) in [
            (
                Scenario::Verified,
                Ok(InstallResult::Verified),
                ["inspect", "install"].as_slice(),
            ),
            (
                Scenario::Staged,
                Ok(InstallResult::CheckAgain),
                ["inspect", "install"].as_slice(),
            ),
            (
                Scenario::ReconnectDuringReadback,
                Ok(InstallResult::CheckAgain),
                ["inspect", "install"].as_slice(),
            ),
            (
                Scenario::NeedsUserAction,
                Err("Hold the camera button, then reconnect the USB cable."),
                ["inspect", "install"].as_slice(),
            ),
            (
                Scenario::Unsigned,
                Err("one trusted release"),
                ["inspect"].as_slice(),
            ),
            (
                Scenario::ReplacedOffer,
                Err("selected upgrade changed"),
                ["inspect"].as_slice(),
            ),
            (
                Scenario::MismatchedCabinetDigest,
                Err("one trusted release"),
                ["inspect"].as_slice(),
            ),
            (
                Scenario::Composite,
                Err("groups this device"),
                [].as_slice(),
            ),
        ] {
            fs::write(usb.join("devnum"), "14\n").unwrap();
            let (a, b) = UnixStream::pair().unwrap();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let fixture = FirmwareService {
                guid,
                inspected: false,
                installed: false,
                scenario,
                usb_devnum: usb.join("devnum"),
                calls: calls.clone(),
            };
            let server = std::thread::spawn(move || {
                Builder::async_io_unix_stream(a)
                    .server(zbus::Guid::generate())
                    .unwrap()
                    .p2p()
                    .name(SERVICE)
                    .unwrap()
                    .serve_at("/", fixture)
                    .unwrap()
                    .build()
                    .unwrap()
            });
            let connection = Builder::async_io_unix_stream(b)
                .p2p()
                .method_timeout(Duration::from_secs(3))
                .build()
                .unwrap();
            let _server = server.join().unwrap();
            let bus = FirmwareBus {
                lookup: super::super::proxy(&connection).unwrap(),
                installer: super::super::proxy(&connection).unwrap(),
                process: None,
                on_uncertain: &|| panic!("the fixture did not send a terminal install reply"),
            };
            let actual = install_with(
                root,
                &connections,
                device,
                Selection {
                    installed: "1.0",
                    selected: "2.0",
                    checked: None,
                },
                &bus,
                |offer| verify_download(CONTENTS, &offer.checksum, 64),
            );
            match expected {
                Ok(expected) => assert_eq!(actual.unwrap(), expected),
                Err(message) => assert!(actual.unwrap_err().to_string().contains(message)),
            }
            assert_eq!(*calls.lock().unwrap(), expected_calls);
        }
    }
}
