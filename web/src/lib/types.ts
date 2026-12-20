export interface Sink { index: number; name: string; description: string; volume: number; muted: boolean }
export interface AppStream { index: number; name: string; media: string; icon: string; sink: number; volume: number; muted: boolean }
export interface AudioState { default_sink: string; volume: number; muted: boolean; sinks: Sink[]; apps: AppStream[]; mic_muted: boolean; app_max?: number }
export interface PlayerInfo {
  id: string; name: string; status: 'Playing' | 'Paused' | 'Stopped' | string;
  title: string; artist: string; album: string; art_url: string;
  length_us: number; position_us: number;
  can_go_next: boolean; can_go_previous: boolean; can_seek: boolean; can_control: boolean;
}
export interface MediaState { players: PlayerInfo[]; active: string | null }
export interface Stats {
  hostname: string; cpu: number; cpu_cores: number; mem_used: number; mem_total: number;
  swap_used: number; swap_total: number; disk_used: number; disk_total: number;
  load: [number, number, number]; uptime: number; battery: number | null; charging: boolean | null;
}
export interface Brightness { value: number; method: 'backlight' | 'ddc' | 'xrandr' | 'wmi' }
export type Action =
  | { kind: 'shell'; cmd: string }
  | { kind: 'open'; target: string }
  | { kind: 'hotkey'; keys: string }
  | { kind: 'builtin'; name: string };
export interface ScreenMonitor { name: string; width: number; height: number; primary: boolean }
export interface DeckButton { id: string; label: string; icon: string; color: string; action: Action }

export type ServerMsg =
  | { type: 'hello'; hostname: string; version: string; screen?: boolean }
  | ({ type: 'audio' } & AudioState)
  | ({ type: 'media' } & MediaState)
  | ({ type: 'stats' } & Stats)
  | { type: 'brightness'; brightness: Brightness | null }
  | { type: 'buttons'; buttons: DeckButton[] }
  | { type: 'error'; message: string }
  | { type: 'kicked' }
  | { type: 'screen_info'; monitors: ScreenMonitor[]; monitor: number }
  | { type: 'screen_cursor'; cursor: [number, number] | null }
  | { type: 'screen_error'; message: string };
