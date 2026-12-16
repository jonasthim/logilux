use super::{
    ApplicationDetection, ForegroundProcess, RETRY_INTERVAL, SAMPLE_INTERVAL, Sample, publish,
};
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use zbus::{
    blocking::{Proxy, connection::Builder, fdo::DBusProxy},
    message::Header,
    names::OwnedUniqueName,
};

const KWIN_NAME: &str = "org.kde.KWin";
const SCRIPTING_INTERFACE: &str = "org.kde.kwin.Scripting";
const CALLBACK_PATH: &str = "/io/github/jonasthim/Logilux/ApplicationFocus";
const MAX_SCRIPT_SLOTS: usize = 8;
const SCRIPT: &str = r#"
let observation = 0;
function report(window) {
    callDBus(receiver, "/io/github/jonasthim/Logilux/ApplicationFocus",
             "io.github.jonasthim.Logilux.ApplicationFocus", "Observe",
             String(++observation), String(window ? window.pid : 0));
}
workspace.windowActivated.connect(report);
report(workspace.activeWindow);
"#;

#[derive(Default)]
struct Update {
    owner: Option<OwnedUniqueName>,
    sequence: u64,
    process: Option<Arc<ForegroundProcess>>,
}

struct Receiver(Arc<Mutex<Update>>);

#[zbus::interface(name = "io.github.jonasthim.Logilux.ApplicationFocus")]
impl Receiver {
    fn observe(&self, sequence: &str, pid: &str, #[zbus(header)] header: Header<'_>) {
        let (Ok(sequence), Ok(pid)) = (sequence.parse::<u64>(), pid.parse::<u32>()) else {
            return;
        };
        if let Ok(mut update) = self.0.lock()
            && update.owner.as_ref().map(|name| name.as_str())
                == header.sender().map(|name| name.as_str())
            && update.owner.is_some()
            && sequence > update.sequence
        {
            update.sequence = sequence;
            // Later samples belong to the process reported by this focus event.
            update.process = ForegroundProcess::open(pid).map(Arc::new);
        }
    }
}

pub(super) fn watch(
    state: &Path,
    sample: &Mutex<Sample>,
    stop: &AtomicBool,
    steam_links: &AtomicBool,
) {
    while !stop.load(Ordering::Relaxed) {
        let _ = observe_session(state, sample, stop, steam_links);
        publish(sample, ApplicationDetection::Unavailable, None);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        thread::park_timeout(RETRY_INTERVAL);
    }
}

fn exported_script_ids(manager: &Proxy<'_>) -> Result<BTreeSet<i32>, Box<dyn std::error::Error>> {
    let xml = manager.introspect()?;
    let node = zbus_xml::Node::from_reader(xml.as_bytes())?;
    Ok(node
        .nodes()
        .iter()
        .filter_map(|child| child.name()?.strip_prefix("Script")?.parse().ok())
        .collect())
}

fn observe_session(
    state: &Path,
    sample: &Mutex<Sample>,
    stop: &AtomicBool,
    steam_links: &AtomicBool,
) -> Result<(), Box<dyn std::error::Error>> {
    let update = Arc::new(Mutex::new(Update::default()));
    let connection = Builder::session()?
        .method_timeout(Duration::from_millis(750))
        .serve_at(CALLBACK_PATH, Receiver(Arc::clone(&update)))?
        .build()?;
    let receiver = connection
        .unique_name()
        .ok_or("The session bus returned no connection name")?;
    let bus = DBusProxy::new(&connection)?;
    let kwin_name = KWIN_NAME.try_into()?;
    let owner = bus.get_name_owner(kwin_name)?;
    update
        .lock()
        .map_err(|_| "KWin observation state is unavailable")?
        .owner = Some(owner.clone());
    let manager = Proxy::new(
        &connection,
        owner.as_str(),
        "/Scripting",
        SCRIPTING_INTERFACE,
    )?;

    let state = fs::canonicalize(state)?;
    let state_path = state
        .to_str()
        .ok_or("KWin requires a UTF-8 service state path")?;
    // The state directory's service lock owns this bounded set of names.
    // Reuse them to clear scripts left behind by a crash.
    let mut names = vec![format!("logilux-focus:{state_path}")];
    names.extend(
        (1..MAX_SCRIPT_SLOTS).map(|index| format!("logilux-focus-slot-{index}:{state_path}")),
    );
    for name in &names {
        if manager.call::<_, _, bool>("isScriptLoaded", &(name,))?
            && !manager.call::<_, _, bool>("unloadScript", &(name,))?
        {
            return Err("The previous Logilux focus script is still loaded".into());
        }
    }

    let source = format!(
        "const receiver = {};\n{SCRIPT}",
        serde_json::to_string(receiver.as_str())?
    );
    let mut loaded = Vec::new();
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut selected = None;
        for name in &names {
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            let mut ids = exported_script_ids(&manager)?;
            let file = tempfile::NamedTempFile::new_in(&state)?;
            fs::write(file.path(), b"// Reserved Logilux focus script slot.\n")?;
            let path = file
                .path()
                .to_str()
                .ok_or("KWin requires a UTF-8 script path")?;
            let id: i32 = manager.call("loadScript", &(path, name))?;
            if id < 0 {
                return Err("KWin could not load Logilux application detection".into());
            }
            loaded.push((name, file));
            // KWin can reuse an exported ID after another script is unloaded.
            // Keep the inert reservation but never run that object's old script.
            if !ids.insert(id) {
                continue;
            }
            if exported_script_ids(&manager)? != ids {
                return Err("KWin script registration changed during setup".into());
            }
            let (_, file) = loaded.last().expect("registered focus script");
            fs::write(file.path(), source.as_bytes())?;
            selected = Some((id, name));
            break;
        }
        let (id, name) = selected.ok_or("KWin could not allocate a free focus script path")?;
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let script = Proxy::new(
            &connection,
            owner.as_str(),
            format!("/Scripting/Script{id}"),
            "org.kde.kwin.Script",
        )?;
        script.call::<_, _, ()>("run", &())?;
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut next_check = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            if Instant::now() >= next_check {
                if bus.get_name_owner(KWIN_NAME.try_into()?)? != owner
                    || !manager.call::<_, _, bool>("isScriptLoaded", &(name,))?
                {
                    return Err("KWin application detection was disconnected".into());
                }
                next_check = Instant::now() + Duration::from_millis(750);
            }
            let (sequence, process) = {
                let update = update
                    .lock()
                    .map_err(|_| "KWin observation state is unavailable")?;
                (update.sequence, update.process.clone())
            };
            if sequence > 0 {
                publish(
                    sample,
                    ApplicationDetection::Ready,
                    process.and_then(|process| {
                        process.application(steam_links.load(Ordering::Relaxed))
                    }),
                );
            } else if Instant::now() >= deadline {
                return Err("KWin did not deliver an initial foreground window".into());
            }
            thread::park_timeout(SAMPLE_INTERVAL);
        }
        Ok(())
    })();
    for (name, _file) in loaded.into_iter().rev() {
        let _ = manager.call::<_, _, bool>("unloadScript", &(name,));
    }
    result
}
