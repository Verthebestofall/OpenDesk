import { Channel, invoke } from "@tauri-apps/api/core";

export type Theme = "system" | "light" | "dark";

export interface DeviceInfo {
  id: string;
  shortId: string;
  name: string;
  hasPin: boolean;
  unattendedEnabled: boolean;
  signalingUrl: string;
  iceServers: string;
  syncClipboard: boolean;
  lanIp: string | null;
  theme: Theme;
  autoUpdate: boolean;
  version: string;
  /** The code other devices use for unattended access; null while it's off. */
  accessCode: string | null;
  trustedDevices: TrustedDevice[];
  savedComputers: SavedComputer[];
}

export interface TrustedDevice {
  name: string;
  fingerprint: string;
  addedMs: number;
}

export interface SavedComputer {
  name: string;
  fingerprint: string;
  accessCode: string;
  address: string;
  addedMs: number;
}

export interface HistoryEntry {
  startedMs: number;
  durationSecs: number;
  direction: "incoming" | "outgoing";
  kind: "support" | "unattended";
  peerName: string;
  ended: string;
}

export interface UnattendedStatus {
  listening: boolean;
  error: string | null;
}

export interface SupportCode {
  code: string;
  expiresAtMs: number;
}

export interface MonitorInfo {
  id: number;
  name: string;
  width: number;
  height: number;
  primary: boolean;
}

export type HostEvent =
  | { kind: "waiting"; lanIp: string | null; builtin: boolean }
  | { kind: "request" }
  | {
      kind: "connected";
      viewerName: string;
      viewOnly: boolean;
      verification: string;
      unattended: boolean;
      trusted: boolean;
    }
  | { kind: "stats"; fps: number; bitrateKbps: number; encodeMs: number; captureMs: number; rttMs: number | null }
  | { kind: "ended"; reason: string };

export type ViewerEvent =
  | { kind: "waiting" }
  | { kind: "connected"; verification: string; hostFingerprint: string }
  | {
      kind: "hostInfo";
      hostName: string;
      monitors: MonitorInfo[];
      activeMonitor: number;
      viewOnly: boolean;
      accessCode: string | null;
    }
  | {
      kind: "stats";
      fps: number;
      bitrateKbps: number;
      encodeMs: number;
      captureMs: number;
      width: number;
      height: number;
      rttMs: number | null;
      framesDropped: number;
    }
  | { kind: "ended"; reason: string };

export type MouseButton = "left" | "right" | "middle" | "back" | "forward";
export type InputEvent =
  | { kind: "mouse_move"; x: number; y: number }
  | { kind: "mouse_button"; button: MouseButton; down: boolean }
  | { kind: "wheel"; dx: number; dy: number }
  | { kind: "key"; code: string; down: boolean }
  | { kind: "text"; text: string }
  | { kind: "release_all" };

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
  setSyncClipboard: (enabled: boolean) => invoke<DeviceInfo>("set_sync_clipboard", { enabled }),
  setIceServers: (servers: string) => invoke<DeviceInfo>("set_ice_servers", { servers }),
  listMonitors: () => invoke<MonitorInfo[]>("list_monitors"),
  hostStart: (code: string) => invoke<void>("host_start", { code: code.replace(/\s/g, "") }),
  hostDecide: (approved: boolean, allowControl: boolean) =>
    invoke<void>("host_decide", { approved, allowControl }),
  hostSetViewOnly: (viewOnly: boolean) => invoke<void>("host_set_view_only", { viewOnly }),
  hostStop: () => invoke<void>("host_stop"),
  /** With `unattended`, connects to a saved computer using its PIN. */
  viewerConnect: (
    code: string,
    address: string,
    events: Channel<ViewerEvent>,
    frames: Channel<ArrayBuffer>,
    unattended?: { pin: string; fingerprint: string },
  ) =>
    invoke<void>("viewer_connect", {
      code: code.replace(/\D/g, ""),
      address,
      pin: unattended?.pin ?? null,
      expectFingerprint: unattended?.fingerprint ?? null,
      events,
      frames,
    }),
  viewerInput: (event: InputEvent) => invoke<void>("viewer_input", { event }),
  viewerSelectMonitor: (id: number) => invoke<void>("viewer_select_monitor", { id }),
  viewerQuality: (bitrateKbps: number, maxFps: number) =>
    invoke<void>("viewer_quality", { bitrateKbps, maxFps }),
  viewerRequestKeyframe: () => invoke<void>("viewer_request_keyframe"),
  viewerDisconnect: () => invoke<void>("viewer_disconnect"),
  hostTrustViewer: () => invoke<DeviceInfo>("host_trust_viewer"),
  removeTrustedDevice: (fingerprint: string) =>
    invoke<DeviceInfo>("remove_trusted_device", { fingerprint }),
  saveComputer: (name: string, fingerprint: string, accessCode: string, address: string) =>
    invoke<DeviceInfo>("save_computer", { name, fingerprint, accessCode, address }),
  removeSavedComputer: (fingerprint: string) =>
    invoke<DeviceInfo>("remove_saved_computer", { fingerprint }),
  listHistory: () => invoke<HistoryEntry[]>("list_history"),
  clearHistory: () => invoke<void>("clear_history"),
  unattendedStatus: () => invoke<UnattendedStatus>("unattended_status"),
};
