//! VnKey settings window. Runs as its own process so UI rendering can never stall the
//! keyboard hook in the tray app; changes go through config.json plus a reload message.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::rc::Rc;

use slint::{ModelRc, StandardListViewItem, VecModel};
use vnkey_win::ipc;
use vnkey_win::settings::{self, normalize_app_name, Config, Hotkey};

slint::include_modules!();

const HOTKEYS: [Hotkey; 2] = [Hotkey::CtrlShift, Hotkey::AltZ];

fn list_items(apps: &[String]) -> Vec<StandardListViewItem> {
    apps.iter().map(|app| StandardListViewItem::from(app.as_str())).collect()
}

/// Saves one change and tells the tray app; any problem is shown in the window, not dropped.
fn save(ui: &SettingsWindow, change: impl FnOnce(&mut Config)) -> Option<Config> {
    match settings::update(change) {
        Ok(config) => {
            let status = if ipc::notify_config_changed() {
                ""
            } else {
                "Đã lưu. VnKey chưa chạy nên thay đổi sẽ có hiệu lực khi mở VnKey."
            };
            ui.set_status_text(status.into());
            Some(config)
        }
        Err(err) => {
            ui.set_status_text(format!("Không lưu được cài đặt: {err}").into());
            None
        }
    }
}

fn main() -> Result<(), slint::PlatformError> {
    if ipc::focus_window(ipc::SETTINGS_WINDOW_TITLE) {
        return Ok(());
    }
    let config = settings::load();
    let ui = SettingsWindow::new()?;
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_autostart(settings::starts_with_windows());
    ui.set_auto_update(config.auto_update);
    ui.set_hotkey_index(HOTKEYS.iter().position(|h| *h == config.toggle_hotkey).unwrap_or(0) as i32);
    ui.set_tone_index(i32::from(config.new_tone_style));
    let apps = Rc::new(VecModel::from(list_items(&config.excluded_apps)));
    ui.set_excluded_apps(ModelRc::from(apps.clone()));

    let weak = ui.as_weak();
    ui.on_autostart_toggled(move |enabled| {
        let Some(ui) = weak.upgrade() else { return };
        let result = settings::main_exe_path().and_then(|exe| settings::set_starts_with_windows(enabled, &exe));
        if let Err(err) = result {
            ui.set_autostart(settings::starts_with_windows());
            ui.set_status_text(format!("Không đổi được chế độ khởi động cùng Windows: {err}").into());
        }
    });

    let weak = ui.as_weak();
    ui.on_auto_update_toggled(move |enabled| {
        let Some(ui) = weak.upgrade() else { return };
        save(&ui, |config| config.auto_update = enabled);
    });

    let weak = ui.as_weak();
    ui.on_check_update(move || {
        let Some(ui) = weak.upgrade() else { return };
        // The tray app does the check, so an update can restart it; it reports the result itself.
        let status = if ipc::request_update_check() {
            "Đang kiểm tra cập nhật, VnKey sẽ báo kết quả."
        } else {
            "VnKey chưa chạy. Hãy mở VnKey rồi kiểm tra lại."
        };
        ui.set_status_text(status.into());
    });

    let weak = ui.as_weak();
    ui.on_hotkey_selected(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let hotkey = HOTKEYS.get(index as usize).copied().unwrap_or_default();
        save(&ui, |config| config.toggle_hotkey = hotkey);
    });

    let weak = ui.as_weak();
    ui.on_tone_selected(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        save(&ui, |config| config.new_tone_style = index == 1);
    });

    let weak = ui.as_weak();
    let model = apps.clone();
    ui.on_add_app(move |input| {
        let Some(ui) = weak.upgrade() else { return };
        let name = match normalize_app_name(&input) {
            Ok(name) => name,
            Err(message) => return ui.set_status_text(message.into()),
        };
        let saved = save(&ui, |config| {
            if !settings::is_excluded(&config.excluded_apps, &name) {
                config.excluded_apps.push(name.clone());
            }
        });
        if let Some(config) = saved {
            model.set_vec(list_items(&config.excluded_apps));
            ui.set_new_app("".into());
        }
    });

    let weak = ui.as_weak();
    let model = apps;
    ui.on_remove_app(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(item) = usize::try_from(index).ok().and_then(|i| slint::Model::row_data(model.as_ref(), i)) else {
            return;
        };
        let name = item.text.to_string();
        if let Some(config) = save(&ui, |config| config.excluded_apps.retain(|app| !app.eq_ignore_ascii_case(&name))) {
            model.set_vec(list_items(&config.excluded_apps));
        }
    });

    ui.run()
}
