import { create } from "zustand";
import * as ipc from "../lib/ipc";

interface SkillState {
  skills: ipc.Skill[];
  radar: ipc.RadarAxis[];
  selectedId: number | null;
  loading: boolean;
  error: string | null;
  load: () => Promise<void>;
  select: (id: number | null) => void;
  setLevel: (id: number, level: number) => Promise<void>;
}

export const useSkillStore = create<SkillState>((set, get) => ({
  skills: [],
  radar: [],
  selectedId: null,
  loading: false,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const [skills, radar] = await Promise.all([ipc.skillTree(), ipc.skillRadar()]);
      set({ skills, radar, loading: false });
    } catch (e) {
      set({ error: String(e), loading: false });
    }
  },

  select: (id) => set({ selectedId: id }),

  setLevel: async (id, level) => {
    const backup = get().skills;
    // 乐观更新 + 雷达即时联动
    set({
      skills: backup.map((s) => (s.id === id ? { ...s, level } : s)),
    });
    try {
      await ipc.skillUpdate({ id, level });
      set({ radar: await ipc.skillRadar() }); // 雷达轴同步
    } catch (e) {
      set({ skills: backup, error: String(e) });
    }
  },
}));
