import type { Component } from 'svelte';
import Play from '@lucide/svelte/icons/play';
import Pause from '@lucide/svelte/icons/pause';
import SkipBack from '@lucide/svelte/icons/skip-back';
import SkipForward from '@lucide/svelte/icons/skip-forward';
import Volume1 from '@lucide/svelte/icons/volume-1';
import Volume2 from '@lucide/svelte/icons/volume-2';
import VolumeX from '@lucide/svelte/icons/volume-x';
import Mic from '@lucide/svelte/icons/mic';
import MicOff from '@lucide/svelte/icons/mic-off';
import Headphones from '@lucide/svelte/icons/headphones';
import SquareTerminal from '@lucide/svelte/icons/square-terminal';
import Code from '@lucide/svelte/icons/code';
import Globe from '@lucide/svelte/icons/globe';
import Tv from '@lucide/svelte/icons/tv';
import Video from '@lucide/svelte/icons/video';
import Camera from '@lucide/svelte/icons/camera';
import Image from '@lucide/svelte/icons/image';
import Folder from '@lucide/svelte/icons/folder';
import FileText from '@lucide/svelte/icons/file-text';
import Download from '@lucide/svelte/icons/download';
import Lock from '@lucide/svelte/icons/lock';
import Moon from '@lucide/svelte/icons/moon';
import Power from '@lucide/svelte/icons/power';
import Sun from '@lucide/svelte/icons/sun';
import Lightbulb from '@lucide/svelte/icons/lightbulb';
import Monitor from '@lucide/svelte/icons/monitor';
import AppWindow from '@lucide/svelte/icons/app-window';
import Maximize from '@lucide/svelte/icons/maximize';
import Mail from '@lucide/svelte/icons/mail';
import MessageCircle from '@lucide/svelte/icons/message-circle';
import Calendar from '@lucide/svelte/icons/calendar';
import Bell from '@lucide/svelte/icons/bell';
import Gamepad2 from '@lucide/svelte/icons/gamepad-2';
import Radio from '@lucide/svelte/icons/radio';
import Search from '@lucide/svelte/icons/search';
import Copy from '@lucide/svelte/icons/copy';
import Clipboard from '@lucide/svelte/icons/clipboard';
import Scissors from '@lucide/svelte/icons/scissors';
import Undo2 from '@lucide/svelte/icons/undo-2';
import RefreshCw from '@lucide/svelte/icons/refresh-cw';
import House from '@lucide/svelte/icons/house';
import Zap from '@lucide/svelte/icons/zap';
import Star from '@lucide/svelte/icons/star';
import Wifi from '@lucide/svelte/icons/wifi';
import Keyboard from '@lucide/svelte/icons/keyboard';

/** Icons offered for deck buttons, by stored name. */
export const deckIcons: Record<string, Component> = {
  play: Play, pause: Pause, 'skip-back': SkipBack, 'skip-forward': SkipForward,
  'volume-1': Volume1, 'volume-2': Volume2, 'volume-x': VolumeX, mic: Mic, 'mic-off': MicOff, headphones: Headphones,
  terminal: SquareTerminal, code: Code, globe: Globe, tv: Tv, video: Video, camera: Camera, image: Image,
  folder: Folder, file: FileText, download: Download, lock: Lock, moon: Moon, power: Power, sun: Sun, lightbulb: Lightbulb,
  monitor: Monitor, window: AppWindow, maximize: Maximize, mail: Mail, chat: MessageCircle, calendar: Calendar,
  bell: Bell, gamepad: Gamepad2, radio: Radio, search: Search, copy: Copy, clipboard: Clipboard, scissors: Scissors,
  undo: Undo2, refresh: RefreshCw, home: House, zap: Zap, star: Star, wifi: Wifi, keyboard: Keyboard,
};

export const deckColors = ['#d6ff4a', '#4ade80', '#5ac8fa', '#7c9cff', '#a78bfa', '#ff7ab6', '#ff5c5c', '#ff8a4c', '#ffc53d', '#e4e4e7'];
