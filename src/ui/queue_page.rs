use std::{cell::RefCell, collections::HashMap, path::Path, rc::Rc};

use adw::prelude::*;

use crate::ocr::job::{JobStatus, OcrJob};

#[derive(Clone)]
pub struct QueuePage {
    pub root: gtk::ScrolledWindow,
    list: gtk::ListBox,
    rows: Rc<RefCell<HashMap<u64, QueueRow>>>,
}

#[derive(Clone)]
struct QueueRow {
    status_label: gtk::Label,
    progress_line: gtk::Box,
    progress: gtk::ProgressBar,
    spinner: gtk::Spinner,
    cancel_button: gtk::Button,
    open_output_button: gtk::Button,
    open_folder_button: gtk::Button,
    log_button: gtk::Button,
    log: Rc<RefCell<String>>,
}

impl QueuePage {
    pub fn new() -> Self {
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);

        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .build();

        Self {
            root,
            list,
            rows: Rc::new(RefCell::new(HashMap::new())),
        }
    }

    pub fn add_job(&self, job: &OcrJob, on_cancel: impl Fn(u64) + Clone + 'static) {
        let row_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(12)
            .margin_end(12)
            .build();

        let header = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .build();

        let name = job
            .input
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("PDF 文件");
        let title = gtk::Label::builder()
            .label(name)
            .tooltip_text(job.input.to_string_lossy())
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build();
        title.add_css_class("heading");

        let status_label = gtk::Label::new(Some(JobStatus::Waiting.label()));
        status_label.add_css_class("dim-label");
        header.append(&title);
        header.append(&status_label);

        let details = gtk::Label::builder()
            .label(format!(
                "语言：{} · 输出：{}",
                job.language,
                job.output.display()
            ))
            .xalign(0.0)
            .wrap(true)
            .build();
        details.add_css_class("dim-label");

        let progress_line = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .build();
        let spinner = gtk::Spinner::new();
        let progress = gtk::ProgressBar::new();
        progress.set_hexpand(true);
        progress_line.append(&spinner);
        progress_line.append(&progress);

        let actions = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .halign(gtk::Align::End)
            .build();
        let cancel_button = icon_button("process-stop-symbolic", "取消任务");
        let open_output_button = icon_button("document-open-symbolic", "打开输出文件");
        let open_folder_button = icon_button("folder-open-symbolic", "打开所在文件夹");
        let log_button = icon_button("text-x-generic-symbolic", "查看日志");
        open_output_button.set_visible(false);
        open_folder_button.set_visible(false);
        actions.append(&log_button);
        actions.append(&open_folder_button);
        actions.append(&open_output_button);
        actions.append(&cancel_button);

        row_box.append(&header);
        row_box.append(&details);
        row_box.append(&progress_line);
        row_box.append(&actions);

        let list_row = gtk::ListBoxRow::builder().child(&row_box).build();
        self.list.append(&list_row);

        let id = job.id;
        cancel_button.connect_clicked(move |_| on_cancel(id));

        let output = job.output.clone();
        open_output_button.connect_clicked(move |_| open_path(&output));

        let folder = job.output.parent().map(Path::to_path_buf);
        open_folder_button.connect_clicked(move |_| {
            if let Some(folder) = &folder {
                open_path(folder);
            }
        });

        let log = Rc::new(RefCell::new(String::new()));
        let log_for_dialog = Rc::clone(&log);
        log_button.connect_clicked(move |_| show_log_window(&log_for_dialog.borrow()));

        self.rows.borrow_mut().insert(
            job.id,
            QueueRow {
                status_label,
                progress_line,
                progress,
                spinner,
                cancel_button,
                open_output_button,
                open_folder_button,
                log_button,
                log,
            },
        );
    }

    pub fn set_status(&self, id: u64, status: JobStatus) {
        if let Some(row) = self.rows.borrow().get(&id) {
            row.status_label.set_label(status.label());
            match status {
                JobStatus::Processing => {
                    row.progress_line.set_visible(true);
                    row.spinner.start();
                    row.progress.pulse();
                    row.cancel_button.set_sensitive(true);
                }
                JobStatus::Completed => {
                    row.spinner.stop();
                    row.progress_line.set_visible(false);
                    row.cancel_button.set_visible(false);
                    row.open_output_button.set_visible(true);
                    row.open_folder_button.set_visible(true);
                }
                JobStatus::Cancelled | JobStatus::Failed => {
                    row.spinner.stop();
                    row.progress_line.set_visible(false);
                    row.cancel_button.set_visible(false);
                    row.log_button.add_css_class("suggested-action");
                }
                JobStatus::Waiting => {}
            }
        }
    }

    pub fn set_progress(&self, id: u64, fraction: f64) {
        if let Some(row) = self.rows.borrow().get(&id) {
            row.progress.set_fraction(fraction);
        }
    }

    pub fn append_log(&self, id: u64, text: &str) {
        if let Some(row) = self.rows.borrow().get(&id) {
            let mut log = row.log.borrow_mut();
            log.push_str(text);
            log.push('\n');
        }
    }
}

fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .build()
}

fn open_path(path: &Path) {
    let file = gio::File::for_path(path);
    let uri = file.uri();
    let _ = gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>);
}

fn show_log_window(log: &str) {
    let text = gtk::TextView::builder()
        .editable(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .build();
    text.buffer().set_text(log);

    let scrolled = gtk::ScrolledWindow::builder()
        .min_content_width(640)
        .min_content_height(360)
        .child(&text)
        .build();

    let window = gtk::Window::builder()
        .title("任务日志")
        .default_width(720)
        .default_height(440)
        .child(&scrolled)
        .build();
    window.present();
}
