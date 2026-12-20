import { invoke } from "@tauri-apps/api/core";

export type Theme = "system" | "light" | "dark";

export interface DeviceInfo {
  id: string;
  shortId: string;
  name: string;
  hasPin: boolean;
  unattendedEnabled: boolean;
  signalingUrl: string;
  theme: Theme;
  autoUpdate: boolean;
  version: string;
}

export interface SupportCode {
  code: string;
  expiresAtMs: number;
}

export const api = {
  deviceInfo: () => invoke<DeviceInfo>("get_device_info"),
  renameDevice: (name: string) => invoke<DeviceInfo>("rename_device", { name }),
  setPin: (pin: string) => invoke<DeviceInfo>("set_pin", { pin }),
  clearPin: () => invoke<DeviceInfo>("clear_pin"),
  setUnattended: (enabled: boolean, consent: boolean) =>
    invoke<DeviceInfo>("set_unattended", { enabled, consent }),
  setSignalingUrl: (url: string) => invoke<DeviceInfo>("set_signaling_url", { url }),
  setTheme: (theme: Theme) => invoke<DeviceInfo>("set_theme", { theme }),
  setAutoUpdate: (enabled: boolean) => invoke<DeviceInfo>("set_auto_update", { enabled }),
  generateSupportCode: () => invoke<SupportCode>("generate_support_code"),
  cancelSupportCode: () => invoke<void>("cancel_support_code"),
};
