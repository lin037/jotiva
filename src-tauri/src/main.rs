#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ai;
mod commands;
mod desktop;
mod events;
mod exports;
mod host;
mod i18n;
mod images;
mod library;
mod menus;
mod net;
mod platform;
mod settings;
mod storage;
mod terminal;
mod updates;
mod windows;

mod startup;

fn main() {
    startup::run();
}
