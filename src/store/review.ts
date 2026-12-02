import { create } from "zustand";
import * as ipc from "../lib/ipc";

interface ReviewState {
  due: ipc.ReviewCard[];
  loading: boolean;
  error: string | null;
  /** 评分进行中的卡片 id（防重复点击） */
  grading: Set<number>;
  load: () => Promise<void>;
  grade: (cardId: number, quality: number) => Promise<void>;
}

export const useReviewStore = create<ReviewState>((set, get) => ({
  due: [],
  loading: false,
  error: null,
  grading: new Set(),

  load: async () => {
    set({ loading: true, error: null });
    try {
      const due = await ipc.reviewDueList();
      set({ due, loading: false });
    } catch (e) {
      set({ error: String(e), loading: false });
    }
  },

  grade: async (cardId, quality) => {
    const { grading, due } = get();
    if (grading.has(cardId)) return; // 重复点击直接忽略，不产生重复 ReviewLog
    const next = new Set(grading);
    next.add(cardId);
    // 乐观更新：先把卡移出队列
    const backup = due;
    set({ grading: next, due: due.filter((c) => c.id !== cardId) });
    try {
      await ipc.reviewGrade(cardId, quality);
    } catch (e) {
      // 失败回滚 UI
      set({ due: backup, error: String(e) });
    } finally {
      const done = new Set(get().grading);
      done.delete(cardId);
      set({ grading: done });
    }
  },
}));
