//! Exercise the real read and temporary reporting paths against the UHID guest fixture.
use logilux::{
    devices::{
        Connections, Device,
        assignment_controls::{
            ButtonEvent::{Pressed, Released},
            Reporting, TemporaryDiversion,
        },
        discover_with_connections,
        hidpp::{Hidpp, ReportSupport},
        registry,
        transport::Hidraw,
    },
    error::Error,
};
use std::{
    io::{Write, stdin, stdout},
    path::{Path, PathBuf},
    time::Duration,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("missing guest hidraw path")?,
    );
    match std::env::args().nth(2).as_deref() {
        Some("--diversion") => test_diversion(&path),
        Some("--replacement") => test_replacement(&path),
        _ => test_events(&path),
    }
}

fn fixture_device(path: &Path) -> Result<(Device, Connections), Box<dyn std::error::Error>> {
    let (inventory, connections) = discover_with_connections(Path::new("/sys"));
    let device = inventory
        .into_iter()
        .find(|device| device.hid_path.as_deref() == Some(path) && device.usb_id == "046d:c099")
        .ok_or("no emulated button device in the guest")?;
    Ok((device, connections))
}

fn test_diversion(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let sysfs = Path::new("/sys");
    let (device, connections) = fixture_device(path)?;
    let button = 0x56;
    let read = || registry::open_verified(&device)?.assignment_reporting(button);
    let reserve = || TemporaryDiversion::prepare(sysfs, &connections, &device, button);
    let baseline = Reporting {
        control_id: button,
        flags: 0x100,
        mapped_to: Some(0x53),
    };
    let diverted = Reporting {
        flags: 0x101,
        ..baseline.clone()
    };
    assert_eq!(read()?, baseline);

    let mut canceled = reserve()?;
    canceled.restore(sysfs, &connections)?;
    assert!(canceled.activate(sysfs, &connections).is_err());

    let mut normal = reserve()?;
    let mut stale = reserve()?;
    assert!(!normal.needs_restore());
    assert!(normal.activate(sysfs, &Connections::default()).is_err());
    assert!(!normal.needs_restore());
    assert_eq!(read()?, baseline);
    let barrier = std::sync::Barrier::new(2);
    let (normal_result, stale_result) = std::thread::scope(|scope| {
        let activate_first = scope.spawn(|| {
            barrier.wait();
            normal.activate(sysfs, &connections)
        });
        barrier.wait();
        let other = stale.activate(sysfs, &connections);
        (activate_first.join().unwrap(), other)
    });
    let (owner, rejected) = match (normal_result, stale_result) {
        (Ok(()), Err(_)) => (&mut normal, &stale),
        (Err(_), Ok(())) => (&mut stale, &normal),
        _ => panic!("exactly one reservation must activate"),
    };
    assert_eq!(read()?, diverted);
    assert!(!rejected.needs_restore());
    assert!(
        reserve().is_err(),
        "another session must leave the active diversion alone"
    );
    owner.restore(sysfs, &connections)?;
    assert!(!owner.needs_restore());
    owner.restore(sysfs, &connections)?;
    assert_eq!(read()?, baseline);

    let mut lost_ack = reserve()?;
    assert!(lost_ack.activate(sysfs, &connections).is_err());
    assert!(lost_ack.needs_restore());
    assert_eq!(read()?, diverted);
    lost_ack.restore(sysfs, &connections)?;
    assert!(!lost_ack.needs_restore());
    assert_eq!(read()?, baseline);

    let mut conflict = reserve()?;
    conflict.activate(sysfs, &connections)?;
    assert!(conflict.restore(sysfs, &connections).is_err());
    assert!(conflict.needs_restore());
    assert_eq!(
        read()?,
        Reporting {
            mapped_to: None,
            ..diverted
        }
    );
    println!("diversion restore and conflict verified");
    Ok(())
}

fn test_replacement(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let sysfs = Path::new("/sys");
    let (device, connections) = fixture_device(path)?;
    let mut reservation = TemporaryDiversion::prepare(sysfs, &connections, &device, 0x56)?;
    reservation.activate(sysfs, &connections)?;
    println!("original diverted");
    stdout().flush()?;

    let mut signal = String::new();
    stdin().read_line(&mut signal)?;
    assert_eq!(signal, "replacement ready\n");

    let (replacement, connections) = fixture_device(path)?;
    assert!(reservation.restore(sysfs, &connections).is_err());
    assert!(reservation.needs_restore());
    assert_eq!(
        registry::open_verified(&replacement)?.assignment_reporting(0x56)?,
        Reporting {
            control_id: 0x56,
            flags: 0x100,
            mapped_to: Some(0x53),
        }
    );
    println!("replacement untouched");
    Ok(())
}

fn test_events(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut observer = Hidpp::connect(
        Hidraw::open(path)?,
        255,
        ReportSupport {
            short: false,
            long: true,
            very_long: false,
        },
    )?
    .into_button_events()?;
    println!("ready");
    stdout().flush()?;

    let timeout = Duration::from_secs(3);
    for expected in [Pressed(0x53), Pressed(0x56), Released(0x53), Released(0x56)] {
        assert_eq!(observer.receive(timeout)?, [expected]);
    }
    println!("edges verified");
    stdout().flush()?;

    assert_eq!(observer.receive(timeout)?, [Pressed(0x56)]);
    println!("held verified");
    stdout().flush()?;

    let disconnected = observer.receive(timeout);
    assert!(
        matches!(disconnected, Err(Error::Unavailable(_))),
        "expected the pinned hidraw descriptor to report removal, received {disconnected:?}"
    );
    assert_eq!(observer.release_held(), [Released(0x56)]);
    assert!(observer.release_held().is_empty());
    println!("disconnected");
    Ok(())
}
