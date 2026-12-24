#![cfg_attr(windows, windows_subsystem = "windows")]
//! Rune desktop UI for the Rust SavesBinder port.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use rune::tok::{self, type_};
use rune::{
    col, el, row, text, App, AppHandle, AppSpec, Color, Cx, El, FileDialogOptions, MessageDialog,
    ScrollSpec, TextEdit, TextStyle, Tx, WakeKey,
};
use rune_kit::{Kit, ScrollBar, ScrollBarStyle, Toast, ToastRegion};

use savesbinder::database::{LinkDatabase, SaveItem};
use savesbinder::i18n::Language;
use savesbinder::settings::AppSettings;
use savesbinder::{i18n, operations};

const DEFAULT_WIDTH: i32 = 820;
const DEFAULT_HEIGHT: i32 = 680;
const MIN_WIDTH: i32 = 360;
const MIN_HEIGHT: i32 = 360;
const STATUS_DURATION_SECS: f64 = 5.0;
const STATUS_FADE_SECS: f64 = 0.4;
const STATUS_WAKE: WakeKey = WakeKey::new(1);

fn main() {
    rune::set_app_icon_resource(1);
    let settings_path = savesbinder::settings::settings_file_path()
        .unwrap_or_else(|_| PathBuf::from("settings.json"));
    let settings = AppSettings::load_or_default(&settings_path);
    let (initial_width, initial_height) = window_size(&settings);
    let title = format!("Val's Saves Binder v{}", env!("CARGO_PKG_VERSION"));
    let spec = AppSpec::<AppState> {
        poll: Some(app_poll),
        ..AppSpec::new(
            title,
            (initial_width, initial_height),
            AppState::default,
            view,
        )
    };
    let mut app = App::new(spec).maximized(settings.is_maximized);
    let startup_handle = app.handle();
    let window_handle = app.handle();
    let window_handle_for_listener = window_handle.clone();
    let startup = settings.clone();
    let startup_for_ready = startup.clone();
    app = app
        .on_window(move |window| {
            let handle = window_handle_for_listener.clone();
            let _ = window
                .with_raw_handle(|raw| {
                    use rune::raw_window_handle::RawWindowHandle;
                    match raw.as_raw() {
                        RawWindowHandle::Win32(handle) => handle.hwnd.get(),
                        _ => 0,
                    }
                })
                .map(|hwnd| handle.update(move |state, _| state.hwnd = Some(hwnd)));
        })
        .on_window_geometry(|state, geometry, _| {
            // Minimizing a normal window reports a zero size; keep the remembered dimensions.
            if geometry.physical_size.0 == 0 || geometry.physical_size.1 == 0 {
                return false;
            }
            state.maximized = geometry.maximized || geometry.full_screen;
            if geometry.has_output && !state.maximized {
                state.window_scale = geometry.scale_factor.max(0.01);
                let scale = state.window_scale as f32;
                state.window_width_value = (geometry.physical_size.0 as f32 / scale).round() as i32;
                state.window_height_value =
                    (geometry.physical_size.1 as f32 / scale).round() as i32;
                refresh_window_position(state);
                return true;
            }
            false
        })
        .on_close(save_settings)
        .on_ready(move |win| {
            let displays = rune::displays();
            let saved = (startup_for_ready.window_x, startup_for_ready.window_y);
            // Keep the window on the display where it was last placed.
            let Some(display) = displays.iter().find(|display| {
                let ((x, y), (width, height)) = display.work_area();
                !startup_for_ready.center_on_startup
                    && (x..x + width as i32).contains(&saved.0)
                    && (y..y + height as i32).contains(&saved.1)
            })
            .or_else(|| displays.iter().find(|display| display.primary))
            .or_else(|| displays.first())
            else {
                return;
            };
            // The saved size is logical, but work_area uses physical pixels.
            let (width, height) = clamped_window_size(&startup_for_ready);
            let physical_size = (
                (f64::from(width) * display.scale).round() as i32,
                (f64::from(height) * display.scale).round() as i32,
            );
            let ((x, y), clamped) = startup_position(
                display.work_area(),
                physical_size,
                startup_for_ready.center_on_startup,
                saved,
            );
            startup_handle.set_position((x, y));
            // Apply the work-area-clamped size so controls stay on screen.
            if clamped != physical_size {
                win.resize_instant((
                    clamped.0 as f32 / display.scale as f32,
                    clamped.1 as f32 / display.scale as f32,
                ));
            }
        })
        .init(move || AppState::new(settings_path, startup, window_handle));
    app.run();
}

fn window_size(settings: &AppSettings) -> (f32, f32) {
    let (width, height) = clamped_window_size(settings);
    (width as f32, height as f32)
}

fn clamped_window_size(settings: &AppSettings) -> (i32, i32) {
    let width = if settings.window_width >= MIN_WIDTH {
        settings.window_width
    } else {
        DEFAULT_WIDTH
    };
    let height = if settings.window_height >= MIN_HEIGHT {
        settings.window_height
    } else {
        DEFAULT_HEIGHT
    };
    (width, height)
}

fn startup_position(
    work_area: ((i32, i32), (u32, u32)),
    size: (i32, i32),
    center: bool,
    saved: (i32, i32),
) -> ((i32, i32), (i32, i32)) {
    let ((work_x, work_y), (work_width, work_height)) = work_area;
    let width = size
        .0
        .clamp(MIN_WIDTH, work_width.max(MIN_WIDTH as u32) as i32);
    let height = size
        .1
        .clamp(MIN_HEIGHT, work_height.max(MIN_HEIGHT as u32) as i32);
    let (x, y) = if center || saved == (0, 0) {
        (
            work_x + ((work_width as i32 - width) / 2).max(0),
            work_y + ((work_height as i32 - height) / 2).max(0),
        )
    } else {
        saved
    };
    (
        (
            x.clamp(
                work_x,
                work_x + work_width.saturating_sub(width as u32) as i32,
            ),
            y.clamp(
                work_y,
                work_y + work_height.saturating_sub(height as u32) as i32,
            ),
        ),
        (width, height),
    )
}

fn refresh_window_position(state: &mut AppState) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsZoomed};

        let Some(hwnd) = state.hwnd else {
            return false;
        };
        // Maximized/minimized coordinates would overwrite the remembered normal-state position.
        // SAFETY: hwnd belongs to this process and both calls only query window state.
        if unsafe { IsIconic(hwnd as *mut _) != 0 || IsZoomed(hwnd as *mut _) != 0 } {
            return false;
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: hwnd belongs to this process and rect is a valid Win32 RECT for the call.
        let ok = unsafe { GetWindowRect(hwnd as *mut _, &mut rect) };
        if ok != 0 && rect.right > rect.left && rect.bottom > rect.top {
            state.window_x = rect.left;
            state.window_y = rect.top;
            return true;
        }
    }
    #[cfg(not(windows))]
    {
        let _ = state;
    }
    false
}

fn save_settings(state: &mut AppState, _: &mut Tx) {
    refresh_window_position(state);
    let settings = state.current_settings();
    let _ = settings.save(&state.settings_path);
}

fn app_poll(state: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = sanitize_numeric_field(&mut state.window_width);
    changed |= sanitize_numeric_field(&mut state.window_height);
    if state.status.as_ref() != state.status_tracked.as_ref() {
        state.status_tracked = state.status.clone();
        state.status_fading = false;
        state.status_deadline = now + STATUS_DURATION_SECS;
        tx.wake_after_key(
            STATUS_WAKE,
            Duration::from_secs_f64(STATUS_DURATION_SECS - STATUS_FADE_SECS),
        );
        return true;
    }
    if state.status.is_none() {
        return changed;
    }
    if now >= state.status_deadline {
        state.status = None;
        state.status_tracked = None;
        state.status_fading = false;
        tx.cancel_wake(STATUS_WAKE);
        return true;
    }
    if !state.status_fading && now >= state.status_deadline - STATUS_FADE_SECS {
        state.status_fading = true;
        tx.wake_after_key(
            STATUS_WAKE,
            Duration::from_secs_f64((state.status_deadline - now).max(0.0)),
        );
        return true;
    }
    changed
}

fn sanitize_numeric_field(edit: &mut TextEdit) -> bool {
    let sanitized: String = edit
        .text
        .chars()
        .filter(|character| character.is_ascii_digit())
        .take(5)
        .collect();
    if sanitized == edit.text {
        return false;
    }
    edit.replace_text(sanitized);
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemJob {
    Restore,
    Unbind,
    Destroy,
}

enum Job {
    Bind {
        storage: PathBuf,
        original: PathBuf,
        database: PathBuf,
    },
    Verify {
        broken: Vec<SaveItem>,
        conflicts: Vec<SaveItem>,
    },
    Item {
        kind: ItemJob,
        item: SaveItem,
        database: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Status {
    Success(String),
    Error(String),
}

struct AppState {
    all_saves: Vec<SaveItem>,
    db_file: TextEdit,
    storage: TextEdit,
    saves_path: TextEdit,
    search: TextEdit,
    window_width: TextEdit,
    window_height: TextEdit,
    confirm_actions: bool,
    language: Language,
    settings_open: bool,
    center_on_startup: bool,
    maximized: bool,
    busy: Option<String>,
    status: Option<Status>,
    status_tracked: Option<Status>,
    status_deadline: f64,
    status_fading: bool,
    settings_path: PathBuf,
    window_x: i32,
    window_y: i32,
    window_width_value: i32,
    window_height_value: i32,
    window_scale: f64,
    hwnd: Option<isize>,
    app_handle: Option<AppHandle<AppState>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            all_saves: Vec::new(),
            db_file: TextEdit::default(),
            storage: TextEdit::default(),
            saves_path: TextEdit::default(),
            search: TextEdit::default(),
            window_width: TextEdit::new(DEFAULT_WIDTH.to_string()),
            window_height: TextEdit::new(DEFAULT_HEIGHT.to_string()),
            confirm_actions: true,
            language: Language::En,
            settings_open: false,
            center_on_startup: false,
            maximized: false,
            busy: None,
            status: None,
            status_tracked: None,
            status_deadline: 0.0,
            status_fading: false,
            settings_path: PathBuf::from("settings.json"),
            window_x: 0,
            window_y: 0,
            window_width_value: DEFAULT_WIDTH,
            window_height_value: DEFAULT_HEIGHT,
            window_scale: 1.0,
            hwnd: None,
            app_handle: None,
        }
    }
}

impl AppState {
    fn new(settings_path: PathBuf, settings: AppSettings, app_handle: AppHandle<AppState>) -> Self {
        let (window_width, window_height) = clamped_window_size(&settings);
        let mut state = Self {
            settings_path,
            db_file: TextEdit::new(settings.db_file_path),
            storage: TextEdit::new(settings.storage_path),
            saves_path: TextEdit::new(settings.saves_path),
            window_width: TextEdit::new(window_width.to_string()),
            window_height: TextEdit::new(window_height.to_string()),
            confirm_actions: settings.confirm_actions,
            language: Language::from_code(&settings.language),
            center_on_startup: settings.center_on_startup,
            maximized: settings.is_maximized,
            window_x: settings.window_x,
            window_y: settings.window_y,
            window_width_value: window_width,
            window_height_value: window_height,
            app_handle: Some(app_handle),
            ..Self::default()
        };
        state.load_links();
        state
    }

    fn current_settings(&self) -> AppSettings {
        AppSettings {
            db_file_path: self.db_file.text.trim().to_owned(),
            storage_path: self.storage.text.trim().to_owned(),
            saves_path: self.saves_path.text.trim().to_owned(),
            language: self.language.code().to_owned(),
            window_x: self.window_x,
            window_y: self.window_y,
            window_width: self.window_width_value,
            window_height: self.window_height_value,
            is_maximized: self.maximized,
            confirm_actions: self.confirm_actions,
            center_on_startup: self.center_on_startup,
        }
    }

    fn db_path(&self) -> PathBuf {
        PathBuf::from(self.db_file.text.trim())
    }

    fn load_links(&mut self) {
        self.all_saves.clear();
        let path = self.db_file.text.trim();
        if path.is_empty() {
            return;
        }
        match LinkDatabase::load(path) {
            Ok(database) => {
                self.all_saves = database.links;
                self.status = None;
            }
            Err(error) => {
                self.status = Some(Status::Error(i18n::format(
                    self.language,
                    "err_db_parse",
                    &format!("{error:#}"),
                )));
            }
        }
    }

    fn filtered_saves(&self) -> Vec<&SaveItem> {
        let query = self.search.text.trim().to_lowercase();
        if query.is_empty() {
            return self.all_saves.iter().collect();
        }
        self.all_saves
            .iter()
            .filter(|item| {
                item.link_text().to_lowercase().contains(&query)
                    || item.target_text().to_lowercase().contains(&query)
            })
            .collect()
    }

    fn confirm(&mut self, message_key: &str, argument: &str) -> bool {
        if !self.confirm_actions {
            return true;
        }
        // Explicit buttons keep Cancel as the default focus so a repeated Enter
        // cannot authorize an irreversible deletion.
        MessageDialog::warning(i18n::format(self.language, message_key, argument))
            .title(i18n::get(self.language, "confirm_title"))
            .button(rune::MessageButton::destructive(i18n::get(
                self.language,
                "dlg_yes",
            )))
            .button(rune::MessageButton::cancel(i18n::get(
                self.language,
                "dlg_cancel",
            )))
            .show()
            == Some(0)
    }

    fn verify(&mut self) {
        let report = operations::scan_links(&self.all_saves);
        if report.restorable.is_empty() {
            if report.conflicts.is_empty() {
                self.status = Some(Status::Success(i18n::get(self.language, "verify_ok")));
            } else {
                let conflicts = format_conflicts(self.language, &report.conflicts).join("\n");
                self.status = Some(Status::Error(i18n::format(
                    self.language,
                    "verify_restore_err",
                    &conflicts,
                )));
            }
            return;
        }
        let count = report.restorable.len().to_string();
        if !self.confirm("verify_found_msg", &count) {
            return;
        }
        self.start_job(
            Job::Verify {
                broken: report.restorable,
                conflicts: report.conflicts,
            },
            "progress_verify",
            "err_operation",
        );
    }

    fn start_job(&mut self, job: Job, progress_key: &str, error_key: &str) {
        let Some(app_handle) = self.app_handle.clone() else {
            return;
        };
        self.busy = Some(i18n::get(self.language, progress_key));
        let language = self.language;
        let error_key = error_key.to_owned();
        let spawned = run_background(job, app_handle, language, error_key.clone());
        if let Err(error) = spawned {
            self.busy = None;
            self.status = Some(Status::Error(i18n::format(
                language,
                &error_key,
                &error.to_string(),
            )));
        }
    }

    fn finish_job(&mut self, job: JobKind, result: Result<Vec<String>>, error_key: &str) {
        self.busy = None;
        match result {
            Ok(values) => match job {
                JobKind::Bind => {
                    self.saves_path.replace_text("");
                    self.load_links();
                    let game_name = values.first().map(String::as_str).unwrap_or_default();
                    self.status = Some(Status::Success(i18n::format(
                        self.language,
                        "success_bind",
                        game_name,
                    )));
                }
                JobKind::Verify => {
                    self.load_links();
                    if values.is_empty() {
                        self.status = Some(Status::Success(i18n::get(self.language, "verify_ok")));
                    } else {
                        let message = values.join("\n");
                        self.status = Some(Status::Error(i18n::format(
                            self.language,
                            "verify_restore_err",
                            &message,
                        )));
                    }
                }
                JobKind::Item(kind) => {
                    self.load_links();
                    let key = match kind {
                        ItemJob::Restore => "success_restore",
                        ItemJob::Unbind => "success_unbind",
                        ItemJob::Destroy => "success_destroy",
                    };
                    self.status = Some(Status::Success(i18n::get(self.language, key)));
                }
            },
            Err(error) => {
                self.status = Some(Status::Error(i18n::format(
                    self.language,
                    error_key,
                    &format!("{error:#}"),
                )));
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JobKind {
    Bind,
    Verify,
    Item(ItemJob),
}

fn run_background(
    job: Job,
    app_handle: AppHandle<AppState>,
    language: Language,
    error_key: String,
) -> std::io::Result<()> {
    let kind = match &job {
        Job::Bind { .. } => JobKind::Bind,
        Job::Verify { .. } => JobKind::Verify,
        Job::Item { kind, .. } => JobKind::Item(*kind),
    };
    rune::task::spawn("savesbinder-operation", move || {
        let result = run_job(job, language);
        app_handle.update(move |state, _| {
            state.finish_job(kind, result, &error_key);
        });
    })
}

fn run_job(job: Job, language: Language) -> Result<Vec<String>> {
    match job {
        Job::Bind {
            storage,
            original,
            database,
        } => {
            let mut loaded_database = if database.exists() {
                LinkDatabase::load(&database)?
            } else {
                LinkDatabase::default()
            };
            let game_name = operations::bind(&mut loaded_database, &storage, &original, &database)?;
            Ok(vec![game_name])
        }
        Job::Verify { broken, conflicts } => {
            let mut failures = operations::verify_links(&broken);
            failures.extend(format_conflicts(language, &conflicts));
            Ok(failures)
        }
        Job::Item {
            kind,
            item,
            database,
        } => {
            let mut loaded_database = LinkDatabase::load(&database)?;
            // The displayed item may belong to a different database than the edited path.
            anyhow::ensure!(
                loaded_database.links.iter().any(|entry| entry.same_paths(&item)),
                "selected entry is not in this database; reload the database before retrying"
            );
            match kind {
                ItemJob::Restore => operations::restore(&mut loaded_database, &item, &database)?,
                ItemJob::Unbind => operations::unbind(&mut loaded_database, &item, &database)?,
                ItemJob::Destroy => operations::destroy(&mut loaded_database, &item, &database)?,
            }
            Ok(Vec::new())
        }
    }
}

fn format_conflicts(language: Language, conflicts: &[SaveItem]) -> Vec<String> {
    let reason = i18n::get(language, "verify_conflict_reason");
    conflicts
        .iter()
        .map(|item| format!("{}: {reason}", item.link))
        .collect()
}

fn view(state: &AppState, cx: &mut Cx<AppState>) -> El {
    let dark = cx.system_dark();
    let theme = tok::theme(dark);
    let kit = Kit::neutral(dark);
    let mut root = col().key("root").w_full().h_full().fill(theme.bg);

    root = root.child(save_list(state, dark, theme, &kit));
    if state.settings_open {
        root = root.child(settings_panel(state, dark, theme));
    }
    root = root.child(bottom_panel(state, dark, theme));
    if let Some(busy) = state.busy.as_deref() {
        root = root.child(
            el().key("busy-overlay")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .center()
                .fill(Color::BLACK.alpha(0.5))
                .child(
                    col()
                        .gap(12.0)
                        .center()
                        .child(text(busy).font(type_::TITLE).color(Color::WHITE)),
                ),
        );
    }

    let mut overlays: Vec<El> = Vec::new();
    if let Some(status) = state.status.as_ref() {
        let (title, message) = match status {
            Status::Success(message) => (i18n::get(state.language, "success_title"), message),
            Status::Error(message) => (i18n::get(state.language, "error_title"), message),
        };
        let toast = Toast::new("status", title)
            .description(message.clone())
            .role(if matches!(status, Status::Error(_)) {
                "alert"
            } else {
                "status"
            })
            .width(360.0)
            .on_close(|state: &mut AppState| {
                state.status = None;
                state.status_tracked = None;
            });
        let region = ToastRegion::new().toast(toast.build(&kit)).build(&kit);
        let region = if state.status_fading {
            region.opacity(0.0).motion(tok::motion::CALM)
        } else {
            region
        };
        overlays.push(region);
    }
    rune_kit::root(root, overlays)
}

fn save_list(state: &AppState, dark: bool, theme: tok::Theme, _kit: &Kit) -> El {
    let scroll_style = ScrollBarStyle::native(theme.text_secondary, theme.text)
        .inside()
        .always_visible();
    let mut list = col()
        .key("saves-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .px(16.0)
        .py(16.0)
        .gap(10.0);
    let items = state.filtered_saves();
    if items.is_empty() {
        list = list.child(
            text(i18n::get(state.language, "err_db_path"))
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    }
    for (index, item) in items.iter().enumerate() {
        list = list.child(save_item_row(state, dark, theme, index, item));
    }
    el().key("saves-panel")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(list.scroll_bar_styled(scroll_style))
}

fn save_item_row(
    state: &AppState,
    dark: bool,
    theme: tok::Theme,
    index: usize,
    item: &SaveItem,
) -> El {
    let restore_item = item.clone();
    let unbind_item = item.clone();
    let destroy_item = item.clone();
    let restore = action_button(
        state,
        format!("restore-{index}"),
        i18n::get(state.language, "btn_restore"),
        tok::accent(0, dark),
        Color::WHITE,
        i18n::get(state.language, "hint_restore"),
        move |state: &mut AppState, tx: &mut Tx| {
            let item = restore_item.clone();
            if !state.confirm("confirm_restore_msg", &item.link) {
                return;
            }
            state.start_job(
                Job::Item {
                    kind: ItemJob::Restore,
                    item,
                    database: state.db_path(),
                },
                "progress_restore",
                "err_restore",
            );
            tx.instant();
        },
    );
    let unbind = action_button(
        state,
        format!("unbind-{index}"),
        i18n::get(state.language, "btn_unbind"),
        theme.control_off,
        theme.text,
        i18n::get(state.language, "hint_unbind"),
        move |state: &mut AppState, tx: &mut Tx| {
            let item = unbind_item.clone();
            if !state.confirm("confirm_unbind_msg", &item.link) {
                return;
            }
            state.start_job(
                Job::Item {
                    kind: ItemJob::Unbind,
                    item,
                    database: state.db_path(),
                },
                "progress_unbind",
                "err_unbind",
            );
            tx.instant();
        },
    );
    let destroy = action_button(
        state,
        format!("destroy-{index}"),
        i18n::get(state.language, "btn_destroy"),
        Color::srgb_u8(220, 53, 69),
        Color::WHITE,
        i18n::get(state.language, "hint_destroy"),
        move |state: &mut AppState, tx: &mut Tx| {
            let item = destroy_item.clone();
            if !state.confirm("confirm_destroy_msg", &item.link) {
                return;
            }
            state.start_job(
                Job::Item {
                    kind: ItemJob::Destroy,
                    item,
                    database: state.db_path(),
                },
                "progress_destroy",
                "err_destroy",
            );
            tx.instant();
        },
    );

    row()
        .key(format!("save-{index}"))
        .w_full()
        .radius(8.0)
        .fill(theme.card)
        .px(12.0)
        .h(76.0)
        .center_y()
        .gap(10.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(
                    text(item.target_text())
                        .font(type_::LABEL)
                        .color(theme.text_secondary)
                        .truncate(),
                )
                .child(
                    text(item.link_text())
                        .font(type_::BODY)
                        .color(theme.text)
                        .truncate(),
                ),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(restore)
                .child(unbind)
                .child(destroy),
        )
}

fn action_button(
    state: &AppState,
    key: String,
    label: String,
    fill: Color,
    ink: Color,
    hint: String,
    handler: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let label_text = label.clone();
    let button = el()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .disabled(state.busy.is_some())
        .h(34.0)
        .px(12.0)
        .center_y()
        .radius(6.0)
        .fill(fill)
        .child(text(label_text).font(type_::LABEL).color(ink))
        .on_press(handler);
    if hint.is_empty() {
        button
    } else {
        button.help(hint)
    }
}

fn settings_panel(state: &AppState, dark: bool, theme: tok::Theme) -> El {
    let language = match state.language {
        Language::Ru => "Русский",
        Language::En => "English",
    };
    let position = if state.center_on_startup {
        i18n::get(state.language, "settings_position_center")
    } else {
        i18n::get(state.language, "settings_position_previous")
    };
    row()
        .key("settings-panel")
        .w_full()
        .fill(theme.card)
        .px(16.0)
        .py(10.0)
        .gap(8.0)
        .center_y()
        .child(
            text(i18n::get(state.language, "settings_title"))
                .font(type_::SECTION)
                .color(theme.text_secondary),
        )
        .child(action_button(
            state,
            "language-toggle".to_owned(),
            language.to_owned(),
            theme.control_off,
            theme.text,
            String::new(),
            |state: &mut AppState, _| {
                state.language = match state.language {
                    Language::Ru => Language::En,
                    Language::En => Language::Ru,
                };
            },
        ))
        .child(action_button(
            state,
            "position-toggle".to_owned(),
            position.to_owned(),
            theme.control_off,
            theme.text,
            String::new(),
            |state: &mut AppState, _| state.center_on_startup = !state.center_on_startup,
        ))
        .child(
            text(i18n::get(state.language, "settings_size"))
                .font(type_::LABEL)
                .color(theme.text_secondary),
        )
        .child(text_field(
            state,
            theme,
            "window-width",
            "window-width",
            i18n::get(state.language, "settings_width"),
            type_::BODY,
            86.0,
        ))
        .child(text_field(
            state,
            theme,
            "window-height",
            "window-height",
            i18n::get(state.language, "settings_height"),
            type_::BODY,
            86.0,
        ))
        .child(action_button(
            state,
            "apply-window-size".to_owned(),
            i18n::get(state.language, "apply"),
            tok::accent(0, dark),
            Color::WHITE,
            String::new(),
            apply_window_size,
        ))
}

fn apply_window_size(state: &mut AppState, tx: &mut Tx) {
    let width = state.window_width.text.trim().parse::<i32>().unwrap_or(0);
    let height = state.window_height.text.trim().parse::<i32>().unwrap_or(0);
    if width < MIN_WIDTH || height < MIN_HEIGHT {
        state.status = Some(Status::Error(i18n::get(state.language, "err_operation")));
        return;
    }
    state.window_width_value = width;
    state.window_height_value = height;
    tx.resize_window((width as f32, height as f32));
}

fn bottom_panel(state: &AppState, dark: bool, theme: tok::Theme) -> El {
    let mut panel = col()
        .key("bottom-panel")
        .w_full()
        .fill(theme.card)
        .px(16.0)
        .py(12.0)
        .gap(8.0);
    panel = panel
        .child(input_row(
            state,
            theme,
            "search-label",
            i18n::get(state.language, "lbl_search"),
            "search",
            i18n::get(state.language, "search_placeholder"),
            false,
        ))
        .child(input_row(
            state,
            theme,
            "db-label",
            i18n::get(state.language, "lbl_db_file"),
            "db-file",
            i18n::get(state.language, "db_placeholder"),
            true,
        ))
        .child(input_row(
            state,
            theme,
            "storage-label",
            i18n::get(state.language, "lbl_storage"),
            "storage",
            i18n::get(state.language, "storage_placeholder"),
            true,
        ))
        .child(input_row(
            state,
            theme,
            "saves-label",
            i18n::get(state.language, "lbl_saves_path"),
            "saves-path",
            i18n::get(state.language, "saves_placeholder"),
            true,
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(action_button(
                    state,
                    "bind".to_owned(),
                    i18n::get(state.language, "btn_bind"),
                    tok::accent(0, dark),
                    Color::WHITE,
                    String::new(),
                    |state: &mut AppState, _| start_bind(state),
                ))
                .child(action_button(
                    state,
                    "verify".to_owned(),
                    i18n::get(state.language, "btn_verify"),
                    theme.control_off,
                    theme.text,
                    String::new(),
                    |state: &mut AppState, _| state.verify(),
                ))
                .child(
                    el().key("confirm-toggle")
                        .role("checkbox")
                        .label(i18n::get(state.language, "check_confirm"))
                        .checked(state.confirm_actions)
                        .focusable(true)
                        .disabled(state.busy.is_some())
                        .h(28.0)
                        .px(6.0)
                        .center_y()
                        .radius(4.0)
                        .child(
                            row()
                                .gap(6.0)
                                .center_y()
                                .child(
                                    el().key("confirm-box")
                                        .size(14.0, 14.0)
                                        .center()
                                        .radius(3.0)
                                        .fill(if state.confirm_actions {
                                            tok::accent(0, dark)
                                        } else {
                                            Color::TRANSPARENT
                                        })
                                        .border(1.0, theme.text_secondary)
                                        .child(
                                            text(if state.confirm_actions { "✓" } else { "" })
                                                .font(TextStyle::new(10.0, 700.0))
                                                .color(Color::WHITE),
                                        ),
                                )
                                .child(
                                    text(i18n::get(state.language, "check_confirm"))
                                        .font(type_::LABEL)
                                        .color(theme.text),
                                ),
                        )
                        .on_press(|state: &mut AppState| {
                            state.confirm_actions = !state.confirm_actions;
                        }),
                )
                .child(
                    el().key("settings-toggle")
                        .role("button")
                        .label(i18n::get(state.language, "settings_tooltip"))
                        .focusable(true)
                        .disabled(state.busy.is_some())
                        .h(30.0)
                        .px(10.0)
                        .center_y()
                        .radius(6.0)
                        .fill(theme.control_off)
                        .child(
                            text(i18n::get(state.language, "settings_tooltip"))
                                .font(type_::LABEL)
                                .color(theme.text),
                        )
                        .help(i18n::get(state.language, "settings_tooltip"))
                        .on_press(|state: &mut AppState| {
                            state.settings_open = !state.settings_open
                        }),
                ),
        );
    panel
}

fn start_bind(state: &mut AppState) {
    if state.storage.text.trim().is_empty() {
        state.status = Some(Status::Error(i18n::get(state.language, "err_no_storage")));
        return;
    }
    if state.saves_path.text.trim().is_empty() {
        state.status = Some(Status::Error(i18n::get(state.language, "err_no_saves")));
        return;
    }
    if state.db_file.text.trim().is_empty() {
        state.status = Some(Status::Error(i18n::get(state.language, "err_db_path")));
        return;
    }
    state.start_job(
        Job::Bind {
            storage: PathBuf::from(state.storage.text.trim()),
            original: PathBuf::from(state.saves_path.text.trim()),
            database: state.db_path(),
        },
        "progress_bind",
        "err_bind_failed",
    );
}

fn submit_db_field(state: &mut AppState, _: &mut Tx) {
    let path = state.db_file.text.trim();
    if path.is_empty() || !Path::new(path).is_file() {
        state.status = Some(Status::Error(i18n::get(state.language, "err_file_missing")));
        return;
    }
    state.load_links();
}

fn input_row(
    state: &AppState,
    theme: tok::Theme,
    label_key: &str,
    label: String,
    field_key: &str,
    placeholder: String,
    browse: bool,
) -> El {
    let field_key = field_key.to_owned();
    let input_label = label.clone();
    let mut row = row()
        .key(format!("{field_key}-row"))
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(label)
                .font(type_::LABEL)
                .color(theme.text_secondary)
                .w(130.0)
                .h(16.0),
        )
        .child({
            let field = text_field(
                state,
                theme,
                &field_key,
                &field_key,
                input_label,
                type_::BODY,
                0.0,
            )
            .placeholder(placeholder, theme.text_secondary);
            if field_key == "db-file" {
                field.on_submit(submit_db_field)
            } else {
                field
            }
        });
    if browse {
        row = row.child(action_button(
            state,
            format!("browse-{field_key}"),
            i18n::get(state.language, "browse"),
            theme.control_off,
            theme.text,
            String::new(),
            move |state: &mut AppState, tx: &mut Tx| match field_key.as_str() {
                "db-file" => pick_database(state, tx),
                "storage" => pick_folder(state, tx, "storage"),
                "saves-path" => pick_folder(state, tx, "saves-path"),
                _ => {}
            },
        ));
    }
    row.key(label_key)
}

fn text_field(
    state: &AppState,
    theme: tok::Theme,
    key: &str,
    field: &str,
    label: String,
    font: TextStyle,
    width: f32,
) -> El {
    let input = match field {
        "db-file" => text_input(&state.db_file).on_edit(|state: &mut AppState| &mut state.db_file),
        "storage" => text_input(&state.storage).on_edit(|state: &mut AppState| &mut state.storage),
        "saves-path" => {
            text_input(&state.saves_path).on_edit(|state: &mut AppState| &mut state.saves_path)
        }
        "search" => text_input(&state.search).on_edit(|state: &mut AppState| &mut state.search),
        "window-width" => {
            text_input(&state.window_width).on_edit(|state: &mut AppState| &mut state.window_width)
        }
        "window-height" => text_input(&state.window_height)
            .on_edit(|state: &mut AppState| &mut state.window_height),
        _ => text_input(&state.search).on_edit(|state: &mut AppState| &mut state.search),
    };
    let input = input
        .key(key)
        .label(label)
        .single_line()
        .font(font)
        .fill(theme.control_track)
        .padding(8.0);
    if width > 0.0 {
        input.w(width).h(34.0)
    } else {
        input.grow(1.0).h(34.0)
    }
}

fn text_input(edit: &TextEdit) -> El {
    rune::text_input(edit, type_::BODY)
}

fn pick_database(state: &mut AppState, tx: &mut Tx) {
    let mut options = FileDialogOptions::new().filter("JSON", &["json"]);
    options.title = i18n::get(state.language, "lbl_db_file");
    tx.open_file(options, |state: &mut AppState, result, tx| {
        match result {
            Ok(Some(path)) => {
                state.db_file.replace_text(path.to_string_lossy());
                state.load_links();
            }
            Ok(None) => {}
            Err(error) => {
                state.status = Some(Status::Error(error.to_string()));
            }
        }
        tx.instant();
    });
}

fn pick_folder(state: &mut AppState, tx: &mut Tx, field_key: &str) {
    let field_key = field_key.to_owned();
    let mut options = FileDialogOptions::new();
    options.title = i18n::get(
        state.language,
        if field_key == "storage" {
            "lbl_storage"
        } else {
            "lbl_saves_path"
        },
    );
    tx.open_folder(options, move |state: &mut AppState, result, tx| {
        match result {
            Ok(Some(path)) => {
                let text = path.to_string_lossy().to_string();
                match field_key.as_str() {
                    "storage" => state.storage.replace_text(text),
                    _ => state.saves_path.replace_text(text),
                }
                state.status = None;
            }
            Ok(None) => {}
            Err(error) => {
                state.status = Some(Status::Error(error.to_string()));
            }
        }
        tx.instant();
    });
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn oversized_window_does_not_panic_during_position_clamping() {
        let result = startup_position(((0, 0), (2560, 1400)), (5000, 5000), false, (100, 100));
        assert_eq!(result, ((0, 0), (2560, 1400)));
    }

    #[test]
    fn saved_window_position_is_preserved() {
        let result = startup_position(((0, 0), (2560, 1400)), (800, 600), false, (300, 200));
        assert_eq!(result, ((300, 200), (800, 600)));
    }

    #[test]
    fn bind_does_not_overwrite_a_corrupt_database() {
        let root = std::env::temp_dir().join(format!("savesbinder-corrupt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("original")).expect("create original");
        fs::create_dir_all(root.join("storage")).expect("create storage");
        let database_path = root.join("links.json");
        fs::write(&database_path, b"not json").expect("write corrupt database");

        let result = run_job(
            Job::Bind {
                storage: root.join("storage"),
                original: root.join("original"),
                database: database_path.clone(),
            },
            Language::Ru,
        );

        assert!(result.is_err());
        assert_eq!(
            fs::read(&database_path).expect("read database"),
            b"not json"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn item_jobs_reject_entries_missing_from_the_database() {
        let root = std::env::temp_dir().join(format!("savesbinder-stale-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create root");
        let database_path = root.join("links.json");
        LinkDatabase::default()
            .save(&database_path)
            .expect("save database");

        let result = run_job(
            Job::Item {
                kind: ItemJob::Unbind,
                item: SaveItem::new(
                    root.join("storage\\game").to_string_lossy(),
                    root.join("original").to_string_lossy(),
                ),
                database: database_path.clone(),
            },
            Language::Ru,
        );

        assert!(result.is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
