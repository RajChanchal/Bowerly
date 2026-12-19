import { create } from "zustand";
import { api, DEFAULT_SETTINGS, type Settings } from "@/lib/api";
import { changeLanguage, detectLanguage } from "@/i18n";

interface SettingsState {
  settings: Settings;
  loaded: boolean;
  load: () => Promise<void>;
  update: (patch: Partial<Settings>) => Promise<void>;
}

export const useSettings = create<SettingsState>((set, get) => ({
  settings: DEFAULT_SETTINGS,
  loaded: false,
  async load() {
    const settings = await api.getSettings();
    await changeLanguage(settings.language ?? detectLanguage());
    set({ settings, loaded: true });
  },
  async update(patch) {
    const prev = get().settings;
    const optimistic = { ...prev, ...patch };
    set({ settings: optimistic });
    if (patch.language && patch.language !== prev.language) await changeLanguage(patch.language);
    try {
      set({ settings: await api.setSettings(optimistic) });
    } catch (e) {
      set({ settings: prev });
      if (patch.language) await changeLanguage(prev.language ?? detectLanguage());
      throw e;
    }
  },
}));
