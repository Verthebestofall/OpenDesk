//! Tauri backend for OpenDesk Remote.

mod history;
mod remote;
mod settings;

use opendesk_core::{
    device, pin,
    support_code::{IssuedCode, DEFAULT_TTL},
    unattended::{self, TrustedDevice},
};
use serde::Serialize;
use settings::{SavedComputer, Settings, Store};
use std::{
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager, State};

pub(crate) struct AppState {
    store: Store,
    pub(crate) settings: Mutex<Settings>,
    support_code: Mutex<Option<IssuedCode>>,
    pub(crate) history: history::History,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceInfo {
    id: String,
    short_id: String,
    name: String,
    has_pin: bool,
    unattended_enabled: bool,
    signaling_url: String,
    ice_servers: String,
    sync_clipboard: bool,
    lan_ip: Option<String>,
    theme: String,
    auto_update: bool,
    version: &'static str,
    /// The code other devices use for unattended access (shown when it's on).
    access_code: Option<String>,
    trusted_devices: Vec<TrustedDevice>,
    saved_computers: Vec<SavedComputer>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SupportCodeInfo {
    code: String,
    expires_at_ms: u64,
}

type CmdResult<T> = Result<T, String>;

/// Passed when the OS starts the app at login.
const AUTOSTART_ARG: &str = "--autostarted";

fn info(s: &Settings) -> DeviceInfo {
    DeviceInfo {
        id: s.device_id.as_str().to_string(),
        short_id: s.device_id.short(),
        name: s.device_name.clone(),
        has_pin: s.pin_hash.is_some(),
        unattended_enabled: s.unattended_enabled,
        signaling_url: s.signaling_url.clone(),
        ice_servers: s.ice_servers.clone(),
        sync_clipboard: s.sync_clipboard,
        lan_ip: remote::lan_ip(),
        theme: s.theme.clone(),
        auto_update: s.auto_update,
        version: env!("CARGO_PKG_VERSION"),
        access_code: (s.unattended_enabled && s.pin_hash.is_some())
            .then(|| unattended::access_code(s.device_id.as_str()).display()),
        trusted_devices: s.trusted_devices.clone(),
        saved_computers: s.saved_computers.clone(),
    }
}

fn update(
    state: &AppState,
    f: impl FnOnce(&mut Settings) -> CmdResult<()>,
) -> CmdResult<DeviceInfo> {
    let mut s = state.settings.lock().unwrap();
    let mut next = s.clone();
    f(&mut next)?;
    state
        .store
        .save(&next)
        .map_err(|e| format!("could not save settings: {e}"))?;
    *s = next;
    Ok(info(&s))
}

#[tauri::command]
fn get_device_info(state: State<AppState>) -> DeviceInfo {
    info(&state.settings.lock().unwrap())
}

#[tauri::command]
fn rename_device(state: State<AppState>, name: String) -> CmdResult<DeviceInfo> {
    let name = device::validate_name(&name).map_err(|e| e.to_string())?;
    update(&state, |s| {
        s.device_name = name;
        Ok(())
    })
}

#[tauri::command]
fn set_pin(state: State<AppState>, pin: String) -> CmdResult<DeviceInfo> {
    let hash = pin::hash(&pin).map_err(|e| e.to_string())?;
    update(&state, |s| {
        s.pin_hash = Some(hash);
        Ok(())
    })
}

/// Enabling requires a PIN and an explicit consent flag from the UI dialog.
#[tauri::command]
fn set_unattended(
    app: AppHandle,
    state: State<AppState>,
    enabled: bool,
    consent: bool,
) -> CmdResult<DeviceInfo> {
    let out = update(&state, |s| {
        if enabled {
            if s.pin_hash.is_none() {
                return Err("set a PIN before enabling unattended access".into());
            }
            if !consent {
                return Err("unattended access needs your explicit consent".into());
            }
        }
        s.unattended_enabled = enabled;
        Ok(())
    })?;
    tauri::async_runtime::spawn(remote::refresh_unattended(app));
    Ok(out)
}

/// Removes the PIN, which also turns unattended access off.
#[tauri::command]
fn clear_pin(app: AppHandle, state: State<AppState>) -> CmdResult<DeviceInfo> {
    let out = update(&state, |s| {
        s.pin_hash = None;
        s.unattended_enabled = false;
        Ok(())
    })?;
    tauri::async_runtime::spawn(remote::refresh_unattended(app));
    Ok(out)
}

#[tauri::command]
fn set_signaling_url(app: AppHandle, state: State<AppState>, url: String) -> CmdResult<DeviceInfo> {
    let url = url.trim().to_string();
    if !url.is_empty()
        && (!(url.starts_with("ws://") || url.starts_with("wss://")) || url.len() > 512)
    {
        return Err(
            "the server address must start with ws:// or wss:// (or be empty for the built-in one)"
                .into(),
        );
    }
    let out = update(&state, |s| {
        s.signaling_url = url;
        Ok(())
    })?;
    tauri::async_runtime::spawn(remote::refresh_unattended(app));
    Ok(out)
}

#[tauri::command]
fn set_theme(state: State<AppState>, theme: String) -> CmdResult<DeviceInfo> {
    if !matches!(theme.as_str(), "system" | "light" | "dark") {
        return Err("unknown theme".into());
    }
    update(&state, |s| {
        s.theme = theme;
        Ok(())
    })
}

#[tauri::command]
fn set_ice_servers(
    app: AppHandle,
    state: State<AppState>,
    servers: String,
) -> CmdResult<DeviceInfo> {
    let servers = servers.trim().to_string();
    let ok = servers.len() <= 1024
        && servers
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .all(|s| s.starts_with("stun:") || s.starts_with("turn:") || s.starts_with("turns:"));
    if !ok {
        return Err("use stun:, turn: or turns: addresses, separated by commas".into());
    }
    let out = update(&state, |s| {
        s.ice_servers = servers;
        Ok(())
    })?;
    tauri::async_runtime::spawn(remote::refresh_unattended(app));
    Ok(out)
}

#[tauri::command]
fn set_sync_clipboard(state: State<AppState>, enabled: bool) -> CmdResult<DeviceInfo> {
    update(&state, |s| {
        s.sync_clipboard = enabled;
        Ok(())
    })
}

#[tauri::command]
fn set_auto_update(state: State<AppState>, enabled: bool) -> CmdResult<DeviceInfo> {
    update(&state, |s| {
        s.auto_update = enabled;
        Ok(())
    })
}

/// Issues a fresh support code, replacing any previous one.
#[tauri::command]
fn generate_support_code(state: State<AppState>) -> SupportCodeInfo {
    let issued = IssuedCode::new(SystemTime::now(), DEFAULT_TTL);
    let out = SupportCodeInfo {
        code: issued.code().display(),
        expires_at_ms: issued
            .expires_at()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
    };
    *state.support_code.lock().unwrap() = Some(issued);
    out
}

#[tauri::command]
fn cancel_support_code(state: State<AppState>) {
    *state.support_code.lock().unwrap() = None;
}

/// Trusts the viewer of the live session for unattended access (it still needs the PIN).
#[tauri::command]
async fn host_trust_viewer(
    state: State<'_, AppState>,
    remote: State<'_, std::sync::Arc<remote::Remote>>,
) -> CmdResult<DeviceInfo> {
    let (fingerprint, name) = remote.live_viewer().await.ok_or("no session is running")?;
    if fingerprint.is_empty() {
        return Err("the other device has no stable identity".into());
    }
    update(&state, |s| {
        s.trusted_devices.retain(|t| t.fingerprint != fingerprint);
        s.trusted_devices.push(TrustedDevice {
            name: if name.trim().is_empty() {
                "Unnamed device".into()
            } else {
                name
            },
            fingerprint,
            added_ms: history::now_ms(),
        });
        Ok(())
    })
}

#[tauri::command]
fn remove_trusted_device(state: State<AppState>, fingerprint: String) -> CmdResult<DeviceInfo> {
    update(&state, |s| {
        s.trusted_devices.retain(|t| t.fingerprint != fingerprint);
        Ok(())
    })
}

/// Saves the computer this one is viewing, for unattended connections later.
#[tauri::command]
fn save_computer(
    state: State<AppState>,
    name: String,
    fingerprint: String,
    access_code: String,
    address: String,
) -> CmdResult<DeviceInfo> {
    let code = opendesk_core::support_code::Code::parse(&access_code).map_err(|e| e.to_string())?;
    let fingerprint = fingerprint.trim().to_ascii_lowercase();
    if !fingerprint.starts_with("sha-256 ") {
        return Err("missing the computer's identity".into());
    }
    let name = device::validate_name(&name).unwrap_or_else(|_| "Computer".into());
    let address = address.trim().chars().take(256).collect::<String>();
    update(&state, |s| {
        s.saved_computers.retain(|c| c.fingerprint != fingerprint);
        s.saved_computers.push(SavedComputer {
            name,
            fingerprint,
            access_code: code.as_str().to_string(),
            address,
            added_ms: history::now_ms(),
        });
        Ok(())
    })
}

#[tauri::command]
fn remove_saved_computer(state: State<AppState>, fingerprint: String) -> CmdResult<DeviceInfo> {
    update(&state, |s| {
        s.saved_computers.retain(|c| c.fingerprint != fingerprint);
        Ok(())
    })
}

#[tauri::command]
fn list_history(state: State<AppState>) -> Vec<history::Entry> {
    state.history.list()
}

#[tauri::command]
fn clear_history(state: State<AppState>) {
    state.history.clear()
}

#[tauri::command]
fn unattended_status(remote: State<std::sync::Arc<remote::Remote>>) -> remote::UnattendedStatus {
    remote.unattended_status()
}

/// Loads this device's certificate, creating it on first run. The private key never
/// leaves this file; only its public fingerprint is shared, during connection setup.
fn load_identity(dir: &std::path::Path) -> Option<String> {
    let path = dir.join("identity.pem");
    if let Ok(pem) = std::fs::read_to_string(&path) {
        if pem.contains("PRIVATE KEY") {
            return Some(pem);
        }
    }
    let pem = opendesk_session::peer::generate_identity().ok()?;
    std::fs::create_dir_all(dir).ok()?;
    std::fs::write(&path, &pem).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Some(pem)
}

fn default_device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .and_then(|n| device::validate_name(&n).ok())
        .unwrap_or_else(|| "My computer".into())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // Off unless the user turns on "Start with my computer" in Settings.
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            let store = Store::new(&dir);
            let settings = store.load_or_create(default_device_name)?;
            app.manage(std::sync::Arc::new(remote::Remote::new(load_identity(
                &dir,
            ))));
            app.manage(AppState {
                store,
                settings: Mutex::new(settings),
                support_code: Mutex::new(None),
                history: history::History::new(&dir),
            });
            tauri::async_runtime::spawn(remote::refresh_unattended(app.handle().clone()));
            // Started at login: stay out of the way (minimized, still on the taskbar).
            if std::env::args().any(|a| a == AUTOSTART_ARG) {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.minimize();
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_device_info,
            rename_device,
            set_pin,
            clear_pin,
            set_unattended,
            set_signaling_url,
            set_theme,
            set_auto_update,
            set_ice_servers,
            set_sync_clipboard,
            remote::list_monitors,
            remote::host_start,
            remote::host_decide,
            remote::host_set_view_only,
            remote::host_stop,
            remote::viewer_connect,
            remote::viewer_input,
            remote::viewer_select_monitor,
            remote::viewer_quality,
            remote::viewer_request_keyframe,
            remote::viewer_disconnect,
            host_trust_viewer,
            remove_trusted_device,
            save_computer,
            remove_saved_computer,
            list_history,
            clear_history,
            unattended_status,
            generate_support_code,
            cancel_support_code,
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenDesk Remote");
}
