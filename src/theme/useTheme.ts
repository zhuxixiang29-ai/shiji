import { create } from "zustand";
import { getSetting, setSetting } from "../lib/ipc";

export type ThemeMode = "system" | "light" | "dark";
const STORAGE_KEY = "pg-theme";

function resolve(mode: ThemeMode): "light" | "dark" {
  if (mode !== "system") return mode;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function applyDom(mode: ThemeMode) {
  document.documentElement.dataset.theme = resolve(mode);
  document.documentElement.dataset.themeMode = mode;
}

function readLocal(): ThemeMode {
  try {
    const v = localStorage.getItem(STORAGE_KEY);
    if (v === "light" || v === "dark" || v === "system") return v;
  } catch {
    /* localStorage 不可用 */
  }
  return "system";
}

interface ThemeState {
  mode: ThemeMode;
  initialized: boolean;
  init: () => Promise<void>;
  setMode: (m: ThemeMode) => Promise<void>;
}

/**
 * 主题三态：system | light | dark。
 * 真源 = Setting 表；localStorage 兜底防闪烁（index.html 内联脚本先读 localStorage）。
 * 手动切换覆盖系统跟随；「跟随系统」用 matchMedia 实时响应 OS。
 */
export const useThemeStore = create<ThemeState>((set, get) => ({
  mode: readLocal(),
  initialized: false,

  init: async () => {
    let mode: ThemeMode = readLocal();
    try {
      const v = await getSetting("theme");
      if (v === "light" || v === "dark" || v === "system") mode = v;
    } catch {
      /* 数据库不可用时用 localStorage 值 */
    }
    applyDom(mode);
    set({ mode, initialized: true });

    window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
      if (get().mode === "system") applyDom("system");
    });
  },

  setMode: async (m) => {
    applyDom(m);
    set({ mode: m });
    try {
      localStorage.setItem(STORAGE_KEY, m);
    } catch {
      /* ignore */
    }
    try {
      await setSetting("theme", m);
    } catch {
      /* 数据库暂不可用：localStorage 已生效，重启后由本地值兜底 */
    }
  },
}));
