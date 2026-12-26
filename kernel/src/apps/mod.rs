//! The built-in apps.
use crate::os::*;
use alloc::boxed::Box;
mod browser; mod calculator; mod files; mod games; mod notepad; mod paint; mod photos; mod settings; mod tasks; mod terminal;
pub fn create(a: AppId, arg: &str) -> AppBox {
    match a {
        AppId::Files => Box::new(files::Files::new(arg)), AppId::Browser => Box::new(browser::Browser::new(arg)), AppId::Notepad => Box::new(notepad::Notepad::new(arg)),
        AppId::Terminal => Box::new(terminal::Terminal::new(arg)), AppId::Calculator => Box::new(calculator::Calculator::new()), AppId::Paint => Box::new(paint::Paint::new(arg)),
        AppId::Photos => Box::new(photos::Photos::new(arg)), AppId::Tasks => Box::new(tasks::Tasks::new()), AppId::Settings => Box::new(settings::SettingsApp::new()),
        AppId::Mines => Box::new(games::Mines::new()), AppId::Snake => Box::new(games::Snake::new()),
    }
}
