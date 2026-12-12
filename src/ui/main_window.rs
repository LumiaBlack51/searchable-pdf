use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use adw::prelude::*;
use gtk::gdk;

use crate::{
    config::{SharedConfig, output_path_for},
    error::AppError,
    ocr::{
        command::OcrOptions,
        dependency_check::DependencyReport,
        job::{JobController, JobEvent, JobStatus, OcrJob, start_job},
        progress::ParsedProgress,
    },
    scheduler::{
        load::{available_parallelism, detect_system_load},
        policy::resolve_policy,
        power::{PowerState, detect_power_state},
    },
    ui::{home_page::HomePage, queue_page::QueuePage, settings_page::SettingsPage},
};

const CSS: &str = r#"
.sidebar {
  background-color: @window_bg_color;
}
.drop-target {
  border: 1px dashed @accent_bg_color;
  border-radius: 8px;
  padding: 24px;
  background-color: @view_bg_color;
}
"#;

#[derive(Clone)]
pub struct MainWindow {
    window: adw::ApplicationWindow,
}

impl MainWindow {
    pub fn new(app: &adw::Application, config: SharedConfig) -> Self {
        install_css();

        let initial_config = config.get();
        let deps = Rc::new(RefCell::new(DependencyReport::check()));
        let power_state = Rc::new(Cell::new(detect_power_state()));
        let controllers = Rc::new(RefCell::new(HashMap::<u64, JobController>::new()));
        let next_id = Rc::new(Cell::new(1_u64));

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Searchable PDF")
            .default_width(980)
            .default_height(680)
            .build();

        let toast_overlay = adw::ToastOverlay::new();
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        toast_overlay.set_child(Some(&root));
        window.set_content(Some(&toast_overlay));

        let header = adw::HeaderBar::new();
        let title = adw::WindowTitle::builder()
            .title("Searchable PDF")
            .subtitle("扫描版 PDF 转可搜索 PDF")
            .build();
        header.set_title_widget(Some(&title));

        let output_hint = gtk::Label::builder()
            .label(short_output_label(&initial_config.default_output_dir))
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build();
        output_hint.add_css_class("dim-label");
        header.pack_end(&output_hint);
        root.append(&header);

        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .build();
        root.append(&body);

        let nav = build_navigation();
        body.append(&nav);

        let stack = gtk::Stack::builder()
            .hexpand(true)
            .vexpand(true)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        body.append(&stack);

        let home = HomePage::new(&initial_config, power_state.get());
        let queue = QueuePage::new();
        let settings = SettingsPage::new(&initial_config, &deps.borrow());

        let home_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&home.root)
            .build();
        stack.add_titled(&home_scroll, Some("home"), "新建转换");
        stack.add_titled(&queue.root, Some("queue"), "任务队列");
        stack.add_titled(&settings.root, Some("settings"), "设置");
        stack.set_visible_child_name("home");

        connect_navigation(&nav, &stack);
        connect_file_selection(&window, &home);
        connect_output_selection(
            &window,
            &home,
            &settings,
            &config,
            &output_hint,
            &toast_overlay,
        );
        connect_settings(&settings, &config, &deps, &toast_overlay);
        connect_start(
            &home,
            &queue,
            &stack,
            &config,
            &deps,
            &power_state,
            &controllers,
            &next_id,
            &toast_overlay,
        );

        // A closed window no longer offers cancellation. Stop its queued and
        // running jobs, keeping the event loop alive for cleanup below.
        window.connect_close_request(move |_| {
            for controller in controllers.borrow().values() {
                controller.cancel();
            }
            glib::Propagation::Proceed
        });

        Self { window }
    }

    pub fn present(&self) {
        self.window.present();
    }
}

fn connect_navigation(nav: &gtk::ListBox, stack: &gtk::Stack) {
    let stack = stack.clone();
    nav.connect_row_selected(move |_, row| {
        let Some(row) = row else {
            return;
        };
        match row.index() {
            0 => stack.set_visible_child_name("home"),
            1 => stack.set_visible_child_name("queue"),
            2 => stack.set_visible_child_name("settings"),
            _ => {}
        }
    });
}

fn connect_file_selection(window: &adw::ApplicationWindow, home: &HomePage) {
    let window = window.clone();
    let home_for_files = home.clone();
    home.choose_file_button.connect_clicked(move |_| {
        let dialog = gtk::FileDialog::builder()
            .title("选择 PDF 文件")
            .modal(true)
            .build();
        let window = window.clone();
        let home_for_files = home_for_files.clone();
        glib::MainContext::default().spawn_local(async move {
            if let Ok(files) = dialog.open_multiple_future(Some(&window)).await {
                let paths = list_model_paths(&files);
                home_for_files.add_files(paths);
            }
        });
    });
}

fn connect_output_selection(
    window: &adw::ApplicationWindow,
    home: &HomePage,
    settings: &SettingsPage,
    config: &SharedConfig,
    output_hint: &gtk::Label,
    toast_overlay: &adw::ToastOverlay,
) {
    let open_folder_dialog = {
        let window = window.clone();
        let home = home.clone();
        let settings = settings.clone();
        let config = config.clone();
        let output_hint = output_hint.clone();
        let toast_overlay = toast_overlay.clone();
        move || {
            let dialog = gtk::FileDialog::builder()
                .title("选择输出目录")
                .modal(true)
                .build();
            let window = window.clone();
            let home = home.clone();
            let settings = settings.clone();
            let config = config.clone();
            let output_hint = output_hint.clone();
            let toast_overlay = toast_overlay.clone();
            glib::MainContext::default().spawn_local(async move {
                if let Ok(folder) = dialog.select_folder_future(Some(&window)).await
                    && let Some(path) = folder.path()
                {
                    home.set_output_dir(path.clone());
                    settings.set_output_dir(path.clone());
                    output_hint.set_label(&short_output_label(&path));
                    config.update(|cfg| cfg.default_output_dir = path);
                    toast_overlay.add_toast(adw::Toast::new("输出目录已更新"));
                }
            });
        }
    };

    let open_from_home = open_folder_dialog.clone();
    home.choose_output_button
        .connect_clicked(move |_| open_from_home());
    settings
        .choose_output_button
        .connect_clicked(move |_| open_folder_dialog());
}

fn connect_settings(
    settings: &SettingsPage,
    config: &SharedConfig,
    deps: &Rc<RefCell<DependencyReport>>,
    toast_overlay: &adw::ToastOverlay,
) {
    settings.bind_config(config);

    let settings = settings.clone();
    let deps = Rc::clone(deps);
    let toast_overlay = toast_overlay.clone();
    settings
        .refresh_deps_button
        .clone()
        .connect_clicked(move |_| {
            let report = DependencyReport::check();
            settings.update_dependency_report(&report);
            *deps.borrow_mut() = report;
            toast_overlay.add_toast(adw::Toast::new("依赖检测已刷新"));
        });
}

#[allow(clippy::too_many_arguments)]
fn connect_start(
    home: &HomePage,
    queue: &QueuePage,
    stack: &gtk::Stack,
    config: &SharedConfig,
    deps: &Rc<RefCell<DependencyReport>>,
    power_state: &Rc<Cell<PowerState>>,
    controllers: &Rc<RefCell<HashMap<u64, JobController>>>,
    next_id: &Rc<Cell<u64>>,
    toast_overlay: &adw::ToastOverlay,
) {
    let home = home.clone();
    let queue = queue.clone();
    let stack = stack.clone();
    let config = config.clone();
    let deps = Rc::clone(deps);
    let power_state = Rc::clone(power_state);
    let controllers = Rc::clone(controllers);
    let next_id = Rc::clone(next_id);
    let toast_overlay = toast_overlay.clone();

    home.start_button.clone().connect_clicked(move |_| {
        let files = home.selected_files();
        if files.is_empty() {
            toast_overlay.add_toast(adw::Toast::new("请先选择 PDF 文件"));
            return;
        }

        let language = home.language();
        if language.trim().is_empty() {
            toast_overlay.add_toast(adw::Toast::new("请输入语言代码"));
            return;
        }

        let mode = home.run_mode();
        let advanced = home.advanced_options();
        config.update(|cfg| {
            cfg.default_language = language.clone();
            cfg.default_run_mode = mode;
            cfg.advanced = advanced.clone();
        });

        let current_power = detect_power_state();
        power_state.set(current_power);
        home.set_power_state(current_power);
        let load = detect_system_load();
        let policy = resolve_policy(
            mode,
            current_power,
            load,
            available_parallelism(),
            config.get().auto_power_policy,
        );
        if policy.should_warn_user
            && let Some(message) = &policy.warning_message
        {
            toast_overlay.add_toast(adw::Toast::new(message));
        }

        let report = DependencyReport::check();
        *deps.borrow_mut() = report.clone();
        // The open buttons and workers must keep referring to the same
        // directory even if a symlink is retargeted while a job is waiting.
        let output_dir = match home.output_dir().canonicalize() {
            Ok(path) => path,
            Err(err) => {
                show_error_toast(&toast_overlay, &err.into());
                return;
            }
        };
        stack.set_visible_child_name("queue");

        let mut retry = Vec::new();
        for input in files {
            let id = next_id.get();
            next_id.set(id + 1);
            let output = output_path_for(&input, &output_dir);
            let options = OcrOptions {
                language: language.clone(),
                advanced: advanced.clone(),
                policy: policy.clone(),
            };
            let job = OcrJob {
                id,
                input: input.clone(),
                output,
                language: language.clone(),
                options,
            };

            let controllers_for_cancel = Rc::clone(&controllers);
            queue.add_job(&job, move |job_id| {
                if let Some(controller) = controllers_for_cancel.borrow().get(&job_id) {
                    controller.cancel();
                }
            });

            let (controller, rx) = match start_job(job, report.clone()) {
                Ok(handles) => handles,
                Err(err) => {
                    retry.push(input);
                    queue.set_status(id, JobStatus::Failed);
                    queue.append_log(id, &err.user_message());
                    show_error_toast(&toast_overlay, &err);
                    continue;
                }
            };
            controllers.borrow_mut().insert(id, controller);
            attach_job_events(
                id,
                rx,
                queue.clone(),
                Rc::clone(&controllers),
                toast_overlay.clone(),
            );
        }
        home.set_remaining_files(retry);
    });
}

fn attach_job_events(
    id: u64,
    rx: std::sync::mpsc::Receiver<JobEvent>,
    queue: QueuePage,
    controllers: Rc<RefCell<HashMap<u64, JobController>>>,
    toast_overlay: adw::ToastOverlay,
) {
    let hold = gio::Application::default().map(|app| app.hold());
    glib::timeout_add_local(Duration::from_millis(250), move || {
        let _hold = &hold;
        loop {
            let event = match rx.try_recv() {
                Ok(event) => event,
                Err(std::sync::mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    JobEvent::Failed(AppError::Io("转换进程意外结束".into()))
                }
            };
            match event {
                JobEvent::Started { command_line } => {
                    queue.append_log(id, &format!("$ {command_line}"));
                    queue.set_status(id, JobStatus::Processing);
                }
                JobEvent::Log(line) => queue.append_log(id, &line),
                JobEvent::Progress(ParsedProgress::Fraction(fraction)) => {
                    queue.set_progress(id, fraction);
                }
                JobEvent::Progress(ParsedProgress::Indeterminate) => {}
                JobEvent::Finished => {
                    queue.set_status(id, JobStatus::Completed);
                    toast_overlay.add_toast(adw::Toast::new("转换完成"));
                    break;
                }
                JobEvent::Cancelled => {
                    queue.set_status(id, JobStatus::Cancelled);
                    queue.append_log(id, "Cancelled by user.");
                    break;
                }
                JobEvent::Failed(err) => {
                    queue.set_status(id, JobStatus::Failed);
                    queue.append_log(id, &err.user_message());
                    queue.append_log(id, &format!("{err:?}"));
                    show_error_toast(&toast_overlay, &err);
                    break;
                }
            }
        }

        controllers.borrow_mut().remove(&id);
        glib::ControlFlow::Break
    });
}

fn show_error_toast(toast_overlay: &adw::ToastOverlay, err: &AppError) {
    let mut message = err.user_message();
    if let Some(hint) = err.install_hint() {
        message.push(' ');
        message.push_str(hint);
    }
    toast_overlay.add_toast(adw::Toast::new(&message));
}

fn build_navigation() -> gtk::ListBox {
    let nav = gtk::ListBox::new();
    nav.set_selection_mode(gtk::SelectionMode::Single);
    nav.set_width_request(190);
    nav.add_css_class("navigation-sidebar");
    nav.add_css_class("sidebar");
    nav.append(&nav_row("document-new-symbolic", "新建转换"));
    nav.append(&nav_row("view-list-symbolic", "任务队列"));
    nav.append(&nav_row("emblem-system-symbolic", "设置"));
    if let Some(row) = nav.row_at_index(0) {
        nav.select_row(Some(&row));
    }
    nav
}

fn nav_row(icon: &str, label: &str) -> gtk::ListBoxRow {
    let row_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(10)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(12)
        .margin_end(12)
        .build();
    row_box.append(&gtk::Image::from_icon_name(icon));
    row_box.append(&gtk::Label::builder().label(label).xalign(0.0).build());
    gtk::ListBoxRow::builder().child(&row_box).build()
}

fn list_model_paths(files: &gio::ListModel) -> Vec<PathBuf> {
    (0..files.n_items())
        .filter_map(|idx| files.item(idx))
        .filter_map(|object| object.downcast::<gio::File>().ok())
        .filter_map(|file| file.path())
        .collect()
}

fn short_output_label(path: &std::path::Path) -> String {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Downloads");
    format!("输出：{name}")
}

fn install_css() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_data(CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}
