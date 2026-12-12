//! Exercise the real read path against the UHID guest fixture.
use logilux::{
    devices::{
        assignment_controls::ButtonEvent::{Pressed, Released},
        hidpp::{Hidpp, ReportSupport},
        transport::Hidraw,
    },
    error::Error,
};
use std::{
    io::{Write, stdout},
    path::PathBuf,
    time::Duration,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("missing guest hidraw path")?,
    );
    let mut observer = Hidpp::connect(
        Hidraw::open(&path)?,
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
