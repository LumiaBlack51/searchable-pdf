mod app;
mod config;
mod error;
mod ocr;
mod scheduler;
mod ui;

fn main() -> glib::ExitCode {
    app::run()
}
