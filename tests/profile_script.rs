use logilux::{
    client::Client,
    model::{MacroDefinition, MacroStep, Profile, ProfileScript},
    profile_script::ScriptPhase,
    protocol::{Request, Response, Snapshot},
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn snapshot(client: &Client) -> Snapshot {
    let Response::Snapshot(snapshot) = client.request(Request::Snapshot).unwrap() else {
        panic!("expected snapshot")
    };
    *snapshot
}
fn wait_for(client: &Client, test: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let state = snapshot(client);
        if test(&state) {
            return state;
        }
        assert!(
            Instant::now() < end,
            "script status {:?}, macro status {:?}",
            state.script_status,
            state.macro_status
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}
fn save(client: &Client, profile: Profile) -> Profile {
    let revision = profile.revision;
    let id = profile.id;
    let Response::Snapshot(state) = client
        .request(Request::SaveProfile {
            profile,
            expected_revision: revision,
        })
        .unwrap()
    else {
        panic!("expected saved profile")
    };
    state.profiles.into_iter().find(|p| p.id == id).unwrap()
}

#[test]
fn daemon_runs_profile_callbacks_and_cancels_only_its_script_macro() {
    use std::os::unix::fs::PermissionsExt;
    let state = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let mut daemon = Daemon(
        Command::new(env!("CARGO_BIN_EXE_logilux"))
            .args(["daemon", "--state-dir"])
            .arg(state.path())
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env_remove("APPIMAGE")
            .env_remove("APPDIR")
            .env(
                "PULSE_SERVER",
                format!("unix:{}/no-audio", state.path().display()),
            )
            .env("PIPEWIRE_RUNTIME_DIR", state.path())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while !state.path().join("service.sock").exists() {
        assert!(daemon.0.try_wait().unwrap().is_none() && Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    let client = Client::new(state.path());
    let mut wait = MacroDefinition::new("Wait only");
    wait.steps = vec![MacroStep::Delay(3000)];
    client
        .request(Request::SaveMacro {
            definition: wait.clone(),
        })
        .unwrap();
    let script = ProfileScript {
        enabled: false,
        gaming_keyboard: None,
        gaming_mouse: None,
        source: r#"
        local count = 0
        function OnEvent(event)
            count = count + 1
            OutputLogMessage("%s %d\n", event, count)
            if event == "PROFILE_ACTIVATED" then
                PlayMacro("Wait only")
                Sleep(70)
                AbortMacro()
            end
        end
    "#
        .into(),
    };
    let mut first = Profile::new("Script").unwrap();
    first.script = Some(Box::new(script));
    first = save(&client, first);
    let second = save(&client, Profile::new("Plain").unwrap());
    client
        .request(Request::SelectProfile { id: first.id })
        .unwrap();
    assert!(snapshot(&client).script_status.is_none());
    first.script.as_mut().unwrap().enabled = true;
    first = save(&client, first);
    let result = wait_for(&client, |s| {
        s.script_status
            .as_ref()
            .is_some_and(|x| x.phase == ScriptPhase::Active)
            && s.macro_status
                .as_deref()
                .is_some_and(|x| x.contains("Macro stopped"))
    });
    let status = result.script_status.unwrap();
    assert_eq!(status.profile_id, first.id);
    assert_eq!(status.log, "PROFILE_ACTIVATED 1\n");
    assert!(status.error.is_none());
    client
        .request(Request::SelectProfile { id: second.id })
        .unwrap();
    let result = wait_for(&client, |s| {
        s.script_status
            .as_ref()
            .is_some_and(|x| x.phase == ScriptPhase::Stopped)
    });
    assert_eq!(
        result.script_status.unwrap().log,
        "PROFILE_ACTIVATED 1\nPROFILE_DEACTIVATED 2\n"
    );

    // A manually started delay macro has no input events or virtual keyboard.
    // Enabling another profile script must neither abort nor claim that macro.
    first.script.as_mut().unwrap().enabled = false;
    first.script.as_mut().unwrap().source =
        "function OnEvent(event) if event == 'PROFILE_ACTIVATED' then AbortMacro() end end".into();
    first = save(&client, first);
    client
        .request(Request::SelectProfile { id: first.id })
        .unwrap();
    client
        .request(Request::RunMacro {
            id: wait.id,
            expected_revision: None,
        })
        .unwrap();
    first.script.as_mut().unwrap().enabled = true;
    first = save(&client, first);
    let result = wait_for(&client, |s| {
        s.script_status
            .as_ref()
            .is_some_and(|x| x.phase == ScriptPhase::Active)
    });
    assert!(result.macro_status.unwrap().contains("starting / running"));
    client.request(Request::CancelMacro).unwrap();

    // Three delay-only requests must complete in sequence through the real
    // daemon, including the two repeats placed behind the first request.
    let mut sequential = MacroDefinition::new("Sequential delay");
    sequential.steps = vec![MacroStep::Delay(400)];
    client
        .request(Request::SaveMacro {
            definition: sequential,
        })
        .unwrap();
    first.script.as_mut().unwrap().source = r#"
        function OnEvent(event)
            if event == 'PROFILE_ACTIVATED' then
                for i = 1, 3 do PlayMacro('Sequential delay') end
            end
        end
    "#
    .into();
    first = save(&client, first);
    let started = wait_for(&client, |s| {
        s.macro_status
            .as_deref()
            .is_some_and(|status| status.contains("starting / running"))
    });
    assert!(started.script_status.unwrap().error.is_none());
    std::thread::sleep(Duration::from_millis(900));
    assert!(
        snapshot(&client)
            .macro_status
            .as_deref()
            .unwrap()
            .contains("starting / running")
    );
    let completed = wait_for(&client, |s| {
        s.macro_status
            .as_deref()
            .is_some_and(|status| status.contains("Macro completed"))
    });
    assert!(completed.script_status.unwrap().error.is_none());

    // The executable helper can enqueue eight repeats. Editing the saved
    // revision during the first delay prevents the queued copies from running.
    let mut repeat = MacroDefinition::new("Queued delay");
    repeat.steps = vec![MacroStep::Delay(1500)];
    client
        .request(Request::SaveMacro {
            definition: repeat.clone(),
        })
        .unwrap();
    first.script.as_mut().unwrap().source = r#"
        function OnEvent(event)
            if event == 'PROFILE_ACTIVATED' then
                for i = 1, 10 do PlayMacro('Queued delay') end
            end
        end
    "#
    .into();
    first = save(&client, first);
    let queued = wait_for(&client, |s| {
        s.script_status
            .as_ref()
            .and_then(|status| status.error.as_deref())
            .is_some_and(|error| error.contains("queue is full"))
    });
    assert!(
        queued
            .macro_status
            .as_deref()
            .unwrap()
            .contains("starting / running")
    );
    repeat.revision = 1;
    repeat.steps = vec![MacroStep::Delay(10)];
    client
        .request(Request::SaveMacro { definition: repeat })
        .unwrap();
    let rejected = wait_for(&client, |s| {
        s.script_status
            .as_ref()
            .and_then(|status| status.error.as_deref())
            .is_some_and(|error| error.contains("changed before playback"))
    });
    assert!(
        rejected
            .macro_status
            .as_deref()
            .unwrap()
            .contains("Macro completed")
    );

    // A non-returning deactivation callback is stopped and reported, without
    // preventing the next profile or service shutdown.
    first.script.as_mut().unwrap().source = "function OnEvent(event) if event == 'PROFILE_ACTIVATED' then OutputLogMessage('timeout fixture') else while true do end end end".into();
    first = save(&client, first);
    wait_for(&client, |s| {
        s.script_status
            .as_ref()
            .is_some_and(|x| x.phase == ScriptPhase::Active && x.log == "timeout fixture")
    });
    client
        .request(Request::SelectProfile { id: second.id })
        .unwrap();
    let failed = wait_for(&client, |s| {
        s.script_status
            .as_ref()
            .is_some_and(|x| x.phase == ScriptPhase::Failed)
    });
    assert!(
        failed
            .script_status
            .unwrap()
            .error
            .unwrap()
            .contains("time limit")
    );
    // Each phase has its own output budget. Names share the model's character limit.
    let long_name = "🎧".repeat(80);
    let mut long_macro = MacroDefinition::new(&long_name);
    long_macro.steps = vec![MacroStep::Delay(5)];
    client
        .request(Request::SaveMacro {
            definition: long_macro,
        })
        .unwrap();
    first.script.as_mut().unwrap().source = format!(
        r#"
        Sleep(4000)
        for i=1,128 do OutputLogMessage('L') end
        function OnEvent(event)
            if event == 'PROFILE_ACTIVATED' then
                Sleep(4000)
                PlayMacro('{long_name}')
                for i=1,127 do OutputLogMessage('A') end
            else
                for i=1,128 do OutputLogMessage('D') end
            end
        end
    "#
    );
    save(&client, first.clone());
    client
        .request(Request::SelectProfile { id: first.id })
        .unwrap();
    let loaded = wait_for(&client, |s| {
        s.script_status
            .as_ref()
            .is_some_and(|x| x.phase == ScriptPhase::Active)
    });
    let status = loaded.script_status.unwrap();
    assert_eq!(
        status.log,
        format!("{}{}", "L".repeat(128), "A".repeat(127))
    );
    assert!(status.error.is_none());
    wait_for(&client, |s| {
        s.macro_status
            .as_deref()
            .is_some_and(|x| x.contains("Macro completed"))
    });
    client
        .request(Request::SelectProfile { id: second.id })
        .unwrap();
    let stopped = wait_for(&client, |s| {
        s.script_status
            .as_ref()
            .is_some_and(|x| x.phase == ScriptPhase::Stopped)
    });
    let status = stopped.script_status.unwrap();
    assert_eq!(
        status.log,
        format!("{}{}{}", "L".repeat(128), "A".repeat(127), "D".repeat(128))
    );
    assert!(status.error.is_none());
    client.request(Request::Shutdown).unwrap();
    assert!(daemon.0.wait().unwrap().success());
}
