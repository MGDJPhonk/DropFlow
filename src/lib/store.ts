import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { setLocale, type Locale } from "../i18n";
import type { SystemStatus } from "./api";

export type Theme = "light" | "dark" | "system";

export type ProjectSummary = {
  id: string;
  name: string;
  artist_name: string | null;
  created_at: string;
  updated_at: string;
  audio_count: number;
  video_count: number;
};

export type Settings = {
  theme: Theme;
  default_project_dir: string | null;
  default_resolution: string;
  default_fps: number;
  hw_accel: string;
  render_quality: string;
  max_parallel_jobs: number;
  pixabay_api_key_set: boolean;
  language: string;
  onboarding_complete: boolean;
  notifications_enabled: boolean;
  reminder_minutes_default: number;
  auto_update_check: boolean;
  update_repo: string;
  ffmpeg_source: string;
  whisper_language: string;
  whisper_model: string;
};

type AppState = {
  theme: Theme;
  resolvedTheme: "light" | "dark";
  settings: Settings | null;
  projects: ProjectSummary[];
  system: SystemStatus | null;
  loading: boolean;
  error: string | null;
  hydrate: () => Promise<void>;
  refreshProjects: () => Promise<void>;
  refreshSystem: () => Promise<void>;
  refreshSettings: () => Promise<void>;
  setTheme: (theme: Theme) => Promise<void>;
};

function resolveTheme(theme: Theme): "light" | "dark" {
  if (theme === "system") {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return theme;
}

export const useAppStore = create<AppState>((set, get) => ({
  theme: "light",
  resolvedTheme: "light",
  settings: null,
  projects: [],
  system: null,
  loading: false,
  error: null,

  hydrate: async () => {
    if (get().settings) return;
    await get().refreshSettings();
    await Promise.all([get().refreshProjects(), get().refreshSystem()]);
  },

  refreshSettings: async () => {
    try {
      const settings = await invoke<Settings>("get_settings");
      const theme = settings.theme ?? "light";
      if (settings.language && ["en", "es", "fr"].includes(settings.language)) {
        setLocale(settings.language as Locale);
      }
      set({ settings, theme, resolvedTheme: resolveTheme(theme), error: null });
    } catch (e) {
      // running in browser/dev without tauri backend: keep defaults
      console.warn("get_settings:", e);
      set({ error: String(e) });
    }
  },

  refreshProjects: async () => {
    try {
      const projects = await invoke<ProjectSummary[]>("list_projects");
      set({ projects, error: null });
    } catch (e) {
      console.warn("list_projects:", e);
    }
  },

  refreshSystem: async () => {
    try {
      const system = await invoke<SystemStatus>("get_system_status");
      set({ system });
    } catch (e) {
      console.warn("get_system_status:", e);
    }
  },

  setTheme: async (theme: Theme) => {
    set({ theme, resolvedTheme: resolveTheme(theme) });
    try {
      await invoke("set_setting", { key: "theme", value: JSON.stringify(theme) });
    } catch (e) {
      console.warn("set_setting theme:", e);
    }
  },
}));
