//! Drive the Rust audio worker from the private visibility fixture.
use logilux::{
    error::{Error, Result},
    playback::{HELPER_READY, SURROUND_ACTIVE, staged_surround::StagedSurround},
};
use std::{
    io::{Write, stdin, stdout},
    path::Path,
    sync::{atomic::AtomicBool, mpsc},
    time::{Duration, Instant},
};

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(4)
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("staged-surround-owner {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let [helper, spec] = &args[..] else {
        return Err(Error::Protocol(
            "Expected an audio-helper path and a staged surround specification".into(),
        ));
    };
    let cancel = AtomicBool::new(false);
    let staged = StagedSurround::start(Path::new(helper), spec, deadline(), &cancel)?;
    stdout().write_all(HELPER_READY.as_bytes())?;
    stdout().flush()?;
    let mut request = String::new();
    if stdin().read_line(&mut request)? == 0 {
        return staged.release(deadline());
    }
    if request != "activate\n" {
        return Err(Error::Protocol("Expected fixture activation".into()));
    }
    let mut active = staged.activate(deadline(), &cancel)?;
    stdout().write_all(SURROUND_ACTIVE.as_bytes())?;
    stdout().flush()?;
    let (release, input) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = release.send(stdin().read_line(&mut String::new()));
    });
    loop {
        active.ensure_live()?;
        match input.recv_timeout(Duration::from_millis(10)) {
            Ok(Ok(0)) => return active.release(deadline()),
            Ok(Err(error)) => return Err(error.into()),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            _ => return Err(Error::Protocol("Expected end of fixture input".into())),
        }
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
