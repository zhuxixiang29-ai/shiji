import { create } from "zustand";
import * as ipc from "../lib/ipc";

interface PathState {
  paths: ipc.Path[];
  current: { path: ipc.Path; milestones: ipc.Milestone[] } | null;
  nextActions: ipc.PathNextAction[];
  filter: ipc.PathStatus | null;
  loading: boolean;
  error: string | null;
  load: (status?: ipc.PathStatus | null) => Promise<void>;
  loadDetail: (id: number) => Promise<void>;
  loadNextActions: () => Promise<void>;
  toggleMilestone: (id: number, done: boolean) => Promise<void>;
}

export const usePathStore = create<PathState>((set, get) => ({
  paths: [],
  current: null,
  nextActions: [],
  filter: null,
  loading: false,
  error: null,

  load: async (status = null) => {
    set({ loading: true, error: null, filter: status });
    try {
      const paths = await ipc.pathList(status ?? undefined);
      set({ paths, loading: false });
    } catch (e) {
      set({ error: String(e), loading: false });
    }
  },

  loadDetail: async (id) => {
    try {
      const current = await ipc.pathGet(id);
      set({ current });
    } catch (e) {
      set({ error: String(e) });
    }
  },

  loadNextActions: async () => {
    try {
      set({ nextActions: await ipc.pathNextActions() });
    } catch (e) {
      set({ error: String(e) });
    }
  },

  toggleMilestone: async (id, done) => {
    const current = get().current;
    if (!current) return;
    // 乐观更新
    set({
      current: {
        ...current,
        milestones: current.milestones.map((m) =>
          m.id === id ? { ...m, done } : m
        ),
      },
    });
    try {
      await ipc.milestoneToggle(id, done);
      await get().loadNextActions(); // 首页「下一步」同步更新
    } catch (e) {
      // 失败回滚
      set({
        current: {
          ...current,
          milestones: current.milestones.map((m) =>
            m.id === id ? { ...m, done: !done } : m
          ),
        },
        error: String(e),
      });
    }
  },
}));
