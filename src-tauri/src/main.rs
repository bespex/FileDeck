// No console window on Windows in release; FileDeck is a Linux app, but the attribute costs nothing
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    filedeck_lib::run()
}
