use std::path::PathBuf;

use adw::prelude::*;

use crate::{
    config::{AppConfig, SharedConfig},
    ocr::dependency_check::DependencyReport,
    scheduler::policy::RunMode,
};

#[derive(Clone)]
pub struct SettingsPage {
    pub root: gtk::ScrolledWindow,
    pub choose_output_button: gtk::Button,
    pub refresh_deps_button: gtk::Button,
    output_label: gtk::Label,
    language_dropdown: gtk::DropDown,
    run_mode_dropdown: gtk::DropDown,
    auto_policy_switch: gtk::Switch,
    ocrmypdf_row: adw::ActionRow,
    tesseract_row: adw::ActionRow,
    langs_row: adw::ActionRow,
    hint_row: adw::ActionRow,
}

const LANGUAGES: [(&str, &str); 6] = [
    ("英文 eng", "eng"),
    ("简体中文 chi_sim", "chi_sim"),
    ("中英混合 eng+chi_sim", "eng+chi_sim"),
    ("繁体中文 chi_tra", "chi_tra"),
    ("繁英混合 chi_tra+eng", "chi_tra+eng"),
    ("日英混合 jpn+eng", "jpn+eng"),
];

impl SettingsPage {
    pub fn new(config: &AppConfig, deps: &DependencyReport) -> Self {
        let page = adw::PreferencesPage::new();

        let defaults = adw::PreferencesGroup::builder().title("默认设置").build();
        page.add(&defaults);

        let output_label = gtk::Label::builder()
            .label(config.default_output_dir.display().to_string())
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .hexpand(true)
            .build();
        let choose_output_button = gtk::Button::builder()
            .icon_name("folder-open-symbolic")
            .tooltip_text("选择默认输出目录")
            .build();
        let output_row = adw::ActionRow::builder().title("默认输出目录").build();
        output_row.add_suffix(&output_label);
        output_row.add_suffix(&choose_output_button);
        defaults.add(&output_row);

        let language_dropdown = gtk::DropDown::from_strings(
            &LANGUAGES
                .iter()
                .map(|(label, _)| *label)
                .collect::<Vec<_>>(),
        );
        language_dropdown.set_selected(language_index(&config.default_language) as u32);
        let language_row = adw::ActionRow::builder().title("默认语言").build();
        language_row.add_suffix(&language_dropdown);
        defaults.add(&language_row);

        let run_mode_dropdown = gtk::DropDown::from_strings(&RunMode::ALL.map(|mode| mode.label()));
        run_mode_dropdown.set_selected(run_mode_index(config.default_run_mode) as u32);
        let mode_row = adw::ActionRow::builder().title("默认运行模式").build();
        mode_row.add_suffix(&run_mode_dropdown);
        defaults.add(&mode_row);

        let auto_policy_switch = gtk::Switch::builder()
            .active(config.auto_power_policy)
            .valign(gtk::Align::Center)
            .build();
        let auto_row = adw::ActionRow::builder()
            .title("根据电源状态自动选择策略")
            .subtitle("仅影响“自动”模式。关闭后，“自动”模式使用均衡策略。")
            .build();
        auto_row.add_suffix(&auto_policy_switch);
        auto_row.set_activatable_widget(Some(&auto_policy_switch));
        defaults.add(&auto_row);

        let deps_group = adw::PreferencesGroup::builder().title("OCR 依赖").build();
        page.add(&deps_group);
        let ocrmypdf_row = adw::ActionRow::builder().title("OCRmyPDF").build();
        let tesseract_row = adw::ActionRow::builder().title("Tesseract").build();
        let langs_row = adw::ActionRow::builder().title("语言包").build();
        let hint_row = adw::ActionRow::builder().title("安装建议").build();
        let refresh_deps_button = gtk::Button::builder()
            .label("重新检测")
            .halign(gtk::Align::End)
            .build();
        hint_row.add_suffix(&refresh_deps_button);
        deps_group.add(&ocrmypdf_row);
        deps_group.add(&tesseract_row);
        deps_group.add(&langs_row);
        deps_group.add(&hint_row);

        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&page)
            .build();

        let settings = Self {
            root,
            choose_output_button,
            refresh_deps_button,
            output_label,
            language_dropdown,
            run_mode_dropdown,
            auto_policy_switch,
            ocrmypdf_row,
            tesseract_row,
            langs_row,
            hint_row,
        };
        settings.update_dependency_report(deps);
        settings
    }

    pub fn set_output_dir(&self, dir: PathBuf) {
        self.output_label.set_label(&dir.display().to_string());
    }

    pub fn bind_config(&self, config: &SharedConfig) {
        // Only update the changed field. A preset dropdown may not represent
        // the custom language chosen on the conversion page.
        let languages = config.clone();
        self.language_dropdown
            .connect_selected_notify(move |dropdown| {
                if let Some((_, code)) = LANGUAGES.get(dropdown.selected() as usize) {
                    languages.update(|cfg| cfg.default_language = (*code).to_string());
                }
            });
        let modes = config.clone();
        self.run_mode_dropdown
            .connect_selected_notify(move |dropdown| {
                if let Some(mode) = RunMode::ALL.get(dropdown.selected() as usize) {
                    modes.update(|cfg| cfg.default_run_mode = *mode);
                }
            });
        let config = config.clone();
        self.auto_policy_switch
            .connect_active_notify(move |switch| {
                config.update(|cfg| cfg.auto_power_policy = switch.is_active());
            });
    }

    pub fn update_dependency_report(&self, deps: &DependencyReport) {
        self.ocrmypdf_row.set_subtitle(if deps.ocrmypdf_found {
            "已安装"
        } else {
            "未找到"
        });
        self.tesseract_row.set_subtitle(if deps.tesseract_found {
            "已安装"
        } else {
            "未找到"
        });

        let required = ["eng", "chi_sim", "chi_tra", "jpn"];
        let missing = required
            .iter()
            .filter(|lang| !deps.languages.contains(**lang))
            .copied()
            .collect::<Vec<_>>();
        if missing.is_empty() {
            self.langs_row
                .set_subtitle("eng / chi_sim / chi_tra / jpn 均可用");
        } else {
            self.langs_row
                .set_subtitle(&format!("缺少：{}", missing.join(", ")));
        }
        self.hint_row.set_subtitle(&deps.install_hint());
    }
}

fn language_index(language: &str) -> usize {
    LANGUAGES
        .iter()
        .position(|(_, code)| *code == language)
        .unwrap_or(2)
}

fn run_mode_index(mode: RunMode) -> usize {
    RunMode::ALL
        .iter()
        .position(|candidate| *candidate == mode)
        .unwrap_or(0)
}
