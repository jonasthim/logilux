use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::mpsc::{self, TryRecvError},
};
use steamlocate::{Library, SteamDir, app::StateFlag};
use uuid::Uuid;

const MAX_METADATA_BYTES: u64 = 2 * 1024 * 1024;

struct SteamApp {
    id: u32,
    name: String,
}

fn readable_metadata(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|info| info.is_file() && info.len() <= MAX_METADATA_BYTES)
}

fn read_apps(installations: &[SteamDir]) -> Vec<SteamApp> {
    let mut paths = BTreeSet::new();
    for steam in installations {
        paths.insert(steam.path().to_path_buf());
        if readable_metadata(&steam.path().join("steamapps/libraryfolders.vdf"))
            && let Ok(libraries) = steam.library_paths()
        {
            paths.extend(libraries.into_iter().filter(|path| path.is_absolute()));
        }
    }
    let paths = paths
        .iter()
        .filter_map(|path| path.canonicalize().ok())
        .collect::<BTreeSet<PathBuf>>();
    let mut apps = BTreeMap::new();
    for library in paths.iter().filter_map(|path| Library::from_dir(path).ok()) {
        for &id in library.app_ids() {
            let manifest = library
                .path()
                .join("steamapps")
                .join(format!("appmanifest_{id}.acf"));
            if id == 0 || !readable_metadata(&manifest) {
                continue;
            }
            let Some(Ok(app)) = library.app(id) else {
                continue;
            };
            if app.app_id != id
                || app.state_flags.is_some_and(|flags| {
                    !flags
                        .flags()
                        .any(|flag| matches!(flag, StateFlag::FullyInstalled))
                })
            {
                continue;
            }
            let name = app
                .name
                .unwrap_or_default()
                .chars()
                .filter(|ch| !ch.is_control())
                .take(200)
                .collect::<String>();
            let name = if name.trim().is_empty() {
                format!("Steam app {id}")
            } else {
                name
            };
            apps.entry(id).or_insert(SteamApp { id, name });
        }
    }
    let mut apps: Vec<_> = apps.into_values().collect();
    apps.sort_by_cached_key(|app| (app.name.to_lowercase(), app.id));
    apps
}

type Scan = std::result::Result<Vec<SteamApp>, &'static str>;

#[derive(Default)]
pub(super) struct Picker {
    target: Option<Uuid>,
    query: String,
    scan: Option<mpsc::Receiver<Scan>>,
    apps: Option<Scan>,
}

impl Picker {
    pub(super) fn is_open(&self) -> bool {
        self.target.is_some()
    }

    pub(super) fn open(&mut self, profile: Uuid, ctx: &egui::Context) {
        self.target = Some(profile);
        self.query.clear();
        if self.scan.is_none() {
            self.refresh(ctx);
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        let (send, receive) = mpsc::channel();
        let ctx = ctx.clone();
        if std::thread::Builder::new()
            .name("logilux-steam-library".into())
            .spawn(move || {
                let scan = steamlocate::locate_all()
                    .map(|installations| read_apps(&installations))
                    .map_err(|_| "Could not find a readable Steam library.");
                let _ = send.send(scan);
                ctx.request_repaint();
            })
            .is_ok()
        {
            self.apps = None;
            self.scan = Some(receive);
        } else {
            self.apps = Some(Err("Could not start the Steam library scan."));
        }
    }

    fn poll(&mut self) {
        let Some(scan) = &self.scan else { return };
        self.apps = Some(match scan.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => Err("The Steam library scan ended unexpectedly."),
            Err(TryRecvError::Empty) => return,
        });
        self.scan = None;
    }

    fn show(&mut self, ctx: &egui::Context) -> Option<(Uuid, u32)> {
        let target = self.target?;
        self.poll();
        let mut chosen = None;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("steam_library")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.).min(520.));
            ui.heading("Steam library");
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search apps or IDs…")
                    .desired_width(f32::INFINITY),
            );
            match &self.apps {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Reading installed Steam apps…");
                    });
                }
                Some(Err(error)) => {
                    ui.label(RichText::new(*error).color(MUTED));
                }
                Some(Ok(apps)) => {
                    let words: Vec<_> = self
                        .query
                        .split_whitespace()
                        .map(str::to_lowercase)
                        .collect();
                    let matches: Vec<_> = apps
                        .iter()
                        .filter(|app| {
                            let haystack = format!("{} {}", app.name.to_lowercase(), app.id);
                            words.iter().all(|word| haystack.contains(word))
                        })
                        .collect();
                    if matches.is_empty() {
                        ui.label(if apps.is_empty() {
                            "No installed Steam apps found."
                        } else {
                            "No matching Steam apps."
                        });
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("steam_app_list")
                            .max_height((ctx.content_rect().height() - 220.).min(430.))
                            .show(ui, |ui| {
                                for app in matches {
                                    if widgets::row(
                                        ui,
                                        format!("{}\nSteam App ID {}", app.name, app.id),
                                        false,
                                        50.,
                                    )
                                    .clicked()
                                    {
                                        chosen = Some(app.id);
                                    }
                                }
                            });
                    }
                }
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.scan.is_none(), egui::Button::new("Refresh library"))
                    .clicked()
                {
                    self.refresh(ctx);
                }
                close = ui.button("Cancel").clicked();
            });
        });
        if close || chosen.is_some() || modal.should_close() {
            self.target = None;
        }
        chosen.map(|id| (target, id))
    }
}

impl App {
    pub(super) fn steam_picker_dialog(&mut self, ctx: &egui::Context) {
        if let Some((target, id)) = self.steam_picker.show(ctx)
            && let Some(profile) = self
                .editor
                .draft
                .as_mut()
                .filter(|profile| profile.id == target)
        {
            let link = format!("steam:{id}");
            if profile.application.as_deref() != Some(&link) {
                profile.application = Some(link);
                self.editor.dirty = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(root: &Path, file_id: u32, app_id: u32, name: &str, state_flags: u32) {
        std::fs::write(root.join(format!("steamapps/appmanifest_{file_id}.acf")), format!(
            "\"AppState\" {{ \"appid\" \"{app_id}\" \"name\" \"{name}\" \"installdir\" \"Game\" \"StateFlags\" \"{state_flags}\" }}"
        )).unwrap();
    }

    #[test]
    fn discovers_installed_apps_across_libraries_and_rejects_mismatched_manifests() {
        let temporary = tempfile::tempdir().unwrap();
        let main = temporary.path().join("Steam");
        let secondary = temporary.path().join("Other Library");
        for root in [&main, &secondary] {
            std::fs::create_dir_all(root.join("steamapps")).unwrap();
        }
        let missing = temporary.path().join("Missing Library");
        std::fs::write(main.join("steamapps/libraryfolders.vdf"), format!(
            "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} \"2\" {{ \"path\" \"{}\" }} }}",
            main.display(), secondary.display(), missing.display()
        )).unwrap();
        manifest(&main, 440, 440, "Zeta", 4);
        manifest(&secondary, 440, 440, "Zeta", 4);
        manifest(&secondary, 730, 730, "Alpha", 4);
        manifest(&main, 30, 31, "Mismatched ID", 4);
        manifest(&secondary, 20, 20, "Uninstalled", 1);
        std::fs::write(main.join("steamapps/appmanifest_10.acf"), "Incomplete {").unwrap();
        let installation = SteamDir::from_dir(&main).unwrap();
        let apps = read_apps(&[installation]);
        let names = apps
            .iter()
            .map(|app| (app.id, app.name.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(names, [(730, "Alpha"), (440, "Zeta")]);
    }
}
