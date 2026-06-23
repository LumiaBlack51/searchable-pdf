use adw::prelude::*;

use crate::{config::SharedConfig, ui::main_window::MainWindow};

pub const APP_ID: &str = "io.github.searchablepdf.SearchablePDF";

pub fn run() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();

    app.connect_activate(|app| {
        let config = SharedConfig::load();
        let window = MainWindow::new(app, config);
        window.present();
    });

    app.run()
}
