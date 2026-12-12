use std::{cell::RefCell, path::PathBuf, rc::Rc};

use adw::prelude::*;
use gtk::gdk;

use crate::{
    config::{AdvancedOptions, AppConfig, ExistingTextMode},
    scheduler::{policy::RunMode, power::PowerState},
};

const LANGUAGES: [(&str, &str); 7] = [
    ("英文 eng", "eng"),
    ("简体中文 chi_sim", "chi_sim"),
    ("中英混合 eng+chi_sim", "eng+chi_sim"),
    ("繁体中文 chi_tra", "chi_tra"),
    ("繁英混合 chi_tra+eng", "chi_tra+eng"),
    ("日英混合 jpn+eng", "jpn+eng"),
    ("自定义语言代码", "custom"),
];

#[derive(Clone)]
pub struct HomePage {
    pub root: gtk::Box,
    pub choose_file_button: gtk::Button,
    pub choose_output_button: gtk::Button,
    pub start_button: gtk::Button,
    selected_files: Rc<RefCell<Vec<PathBuf>>>,
    selected_files_box: gtk::ListBox,
    output_dir: Rc<RefCell<PathBuf>>,
    output_label: gtk::Label,
    language_dropdown: gtk::DropDown,
    custom_language_entry: gtk::Entry,
    run_mode_dropdown: gtk::DropDown,
    keep_original_switch: gtk::Switch,
    selection_friendly_switch: gtk::Switch,
    existing_text_dropdown: gtk::DropDown,
    rotate_switch: gtk::Switch,
    deskew_switch: gtk::Switch,
    power_label: gtk::Label,
}

impl HomePage {
    pub fn new(config: &AppConfig, power_state: PowerState) -> Self {
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(18)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .build();

        let drop_area = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .height_request(190)
            .halign(gtk::Align::Fill)
            .valign(gtk::Align::Start)
            .build();
        drop_area.add_css_class("drop-target");

        let drop_title = gtk::Label::new(Some("拖入扫描版 PDF"));
        drop_title.add_css_class("title-2");
        let drop_subtitle = gtk::Label::new(Some("支持一次添加多个 PDF 文件"));
        drop_subtitle.add_css_class("dim-label");

        let choose_file_button = gtk::Button::builder()
            .label("选择 PDF 文件")
            .halign(gtk::Align::Center)
            .build();
        choose_file_button.add_css_class("suggested-action");

        drop_area.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        drop_area.append(&drop_title);
        drop_area.append(&drop_subtitle);
        drop_area.append(&choose_file_button);
        drop_area.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        let selected_files_box = gtk::ListBox::new();
        selected_files_box.add_css_class("boxed-list");
        let selected_files = Rc::new(RefCell::new(Vec::new()));

        let output_dir = Rc::new(RefCell::new(config.default_output_dir.clone()));
        let output_label = gtk::Label::builder()
            .label(config.default_output_dir.display().to_string())
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .hexpand(true)
            .build();

        let choose_output_button = gtk::Button::builder()
            .icon_name("folder-open-symbolic")
            .tooltip_text("选择输出目录")
            .build();

        let output_row = adw::ActionRow::builder()
            .title("输出位置")
            .subtitle("默认生成 原文件名_searchable.pdf")
            .build();
        output_row.add_suffix(&output_label);
        output_row.add_suffix(&choose_output_button);

        let settings_group = adw::PreferencesGroup::new();
        settings_group.add(&output_row);

        let language_dropdown = gtk::DropDown::from_strings(
            &LANGUAGES
                .iter()
                .map(|(label, _)| *label)
                .collect::<Vec<_>>(),
        );
        let selected_language = language_index(&config.default_language);
        language_dropdown.set_selected(selected_language as u32);

        let custom_language_entry = gtk::Entry::builder()
            .placeholder_text("例如 deu+eng")
            .text(if selected_language == LANGUAGES.len() - 1 {
                &config.default_language
            } else {
                ""
            })
            .sensitive(selected_language == LANGUAGES.len() - 1)
            .build();

        let lang_row = adw::ActionRow::builder().title("语言").build();
        lang_row.add_suffix(&language_dropdown);
        lang_row.add_suffix(&custom_language_entry);
        settings_group.add(&lang_row);

        let run_mode_dropdown = gtk::DropDown::from_strings(&RunMode::ALL.map(|mode| mode.label()));
        run_mode_dropdown.set_selected(run_mode_index(config.default_run_mode) as u32);
        let mode_row = adw::ActionRow::builder().title("运行模式").build();
        mode_row.add_suffix(&run_mode_dropdown);
        settings_group.add(&mode_row);

        let power_label = gtk::Label::builder()
            .label(power_state.label())
            .xalign(0.0)
            .wrap(true)
            .build();
        power_label.add_css_class("dim-label");
        settings_group.add(&power_label);

        let advanced = gtk::Expander::builder()
            .label("高级选项")
            .expanded(false)
            .build();
        let advanced_group = adw::PreferencesGroup::new();
        let keep_original_switch = add_switch_row(
            &advanced_group,
            "保持原始外观",
            Some(
                "开启时跳过 PDF 优化，关闭时使用无损优化。旋转、纠偏和强制 OCR 仍按所选设置执行。",
            ),
            config.advanced.keep_original_appearance,
        );
        let selection_friendly_switch = add_switch_row(
            &advanced_group,
            "优化文字选择",
            None,
            config.advanced.selection_friendly_text,
        );
        let existing_text_dropdown =
            gtk::DropDown::from_strings(&ExistingTextMode::ALL.map(|mode| mode.label()));
        existing_text_dropdown
            .set_selected(existing_text_mode_index(config.advanced.existing_text_mode) as u32);
        let existing_text_row = adw::ActionRow::builder()
            .title("已有文本处理")
            .subtitle("默认跳过已有文本，继续处理扫描页")
            .build();
        existing_text_row.add_suffix(&existing_text_dropdown);
        advanced_group.add(&existing_text_row);
        let rotate_switch = add_switch_row(
            &advanced_group,
            "自动旋转页面",
            None,
            config.advanced.rotate_pages,
        );
        let deskew_switch =
            add_switch_row(&advanced_group, "纠偏 deskew", None, config.advanced.deskew);
        advanced.set_child(Some(&advanced_group));

        let start_button = gtk::Button::builder()
            .label("开始生成可搜索 PDF")
            .halign(gtk::Align::End)
            .build();
        start_button.add_css_class("suggested-action");
        start_button.add_css_class("pill");

        root.append(&drop_area);
        root.append(&selected_files_box);
        root.append(&settings_group);
        root.append(&advanced);
        root.append(&start_button);

        let page = Self {
            root,
            choose_file_button,
            choose_output_button,
            start_button,
            selected_files,
            selected_files_box,
            output_dir,
            output_label,
            language_dropdown,
            custom_language_entry,
            run_mode_dropdown,
            keep_original_switch,
            selection_friendly_switch,
            existing_text_dropdown,
            rotate_switch,
            deskew_switch,
            power_label,
        };

        page.setup_drop_target(&drop_area);
        page.setup_language_toggle();
        page.refresh_selected_files();
        page
    }

    pub fn add_files(&self, files: Vec<PathBuf>) {
        let mut selected = self.selected_files.borrow_mut();
        for file in files {
            if file
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("pdf"))
                .unwrap_or(false)
                && !selected.contains(&file)
            {
                selected.push(file);
            }
        }
        drop(selected);
        self.refresh_selected_files();
    }

    pub fn set_remaining_files(&self, files: Vec<PathBuf>) {
        *self.selected_files.borrow_mut() = files;
        self.refresh_selected_files();
    }

    pub fn selected_files(&self) -> Vec<PathBuf> {
        self.selected_files.borrow().clone()
    }

    pub fn output_dir(&self) -> PathBuf {
        self.output_dir.borrow().clone()
    }

    pub fn set_output_dir(&self, dir: PathBuf) {
        self.output_label.set_label(&dir.display().to_string());
        *self.output_dir.borrow_mut() = dir;
    }

    pub fn language(&self) -> String {
        let selected = self.language_dropdown.selected() as usize;
        let code = LANGUAGES
            .get(selected)
            .map(|(_, code)| *code)
            .unwrap_or("eng+chi_sim");

        if code == "custom" {
            self.custom_language_entry.text().trim().to_string()
        } else {
            code.to_string()
        }
    }

    pub fn run_mode(&self) -> RunMode {
        RunMode::ALL
            .get(self.run_mode_dropdown.selected() as usize)
            .copied()
            .unwrap_or(RunMode::Auto)
    }

    pub fn advanced_options(&self) -> AdvancedOptions {
        AdvancedOptions {
            keep_original_appearance: self.keep_original_switch.is_active(),
            selection_friendly_text: self.selection_friendly_switch.is_active(),
            existing_text_mode: ExistingTextMode::ALL
                .get(self.existing_text_dropdown.selected() as usize)
                .copied()
                .unwrap_or_default(),
            rotate_pages: self.rotate_switch.is_active(),
            deskew: self.deskew_switch.is_active(),
        }
    }

    pub fn set_power_state(&self, state: PowerState) {
        self.power_label.set_label(state.label());
    }

    fn setup_drop_target(&self, drop_area: &gtk::Box) {
        let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        let page = self.clone();
        target.connect_drop(move |_, value, _, _| {
            let Ok(files) = value.get::<gdk::FileList>() else {
                return false;
            };
            let paths = files
                .files()
                .iter()
                .filter_map(|file| file.path())
                .collect::<Vec<_>>();
            page.add_files(paths);
            true
        });
        drop_area.add_controller(target);
    }

    fn setup_language_toggle(&self) {
        let entry = self.custom_language_entry.clone();
        self.language_dropdown
            .connect_selected_notify(move |dropdown| {
                let is_custom = dropdown.selected() as usize == LANGUAGES.len() - 1;
                entry.set_sensitive(is_custom);
                if is_custom {
                    entry.grab_focus();
                }
            });
    }

    fn refresh_selected_files(&self) {
        while let Some(child) = self.selected_files_box.first_child() {
            self.selected_files_box.remove(&child);
        }

        if self.selected_files.borrow().is_empty() {
            let row = adw::ActionRow::builder()
                .title("尚未选择 PDF")
                .subtitle("拖入文件或点击上方按钮")
                .build();
            self.selected_files_box.append(&row);
            return;
        }

        for file in self.selected_files.borrow().iter() {
            let title = file
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("PDF 文件");
            let row = adw::ActionRow::builder()
                .title(title)
                .subtitle(file.display().to_string())
                .build();
            self.selected_files_box.append(&row);
        }
    }
}

fn add_switch_row(
    group: &adw::PreferencesGroup,
    title: &str,
    subtitle: Option<&str>,
    active: bool,
) -> gtk::Switch {
    let switch = gtk::Switch::builder()
        .active(active)
        .valign(gtk::Align::Center)
        .build();
    let row = adw::ActionRow::builder().title(title).build();
    if let Some(text) = subtitle {
        row.set_subtitle(text);
    }
    row.add_suffix(&switch);
    row.set_activatable_widget(Some(&switch));
    group.add(&row);
    switch
}

fn language_index(language: &str) -> usize {
    LANGUAGES
        .iter()
        .position(|(_, code)| *code == language)
        .unwrap_or(LANGUAGES.len() - 1)
}

fn run_mode_index(mode: RunMode) -> usize {
    RunMode::ALL
        .iter()
        .position(|candidate| *candidate == mode)
        .unwrap_or(0)
}

fn existing_text_mode_index(mode: ExistingTextMode) -> usize {
    ExistingTextMode::ALL
        .iter()
        .position(|candidate| *candidate == mode)
        .unwrap_or(0)
}
