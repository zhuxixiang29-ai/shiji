import { invoke } from "@tauri-apps/api/core";

export interface PendingConflict {
  rel_path: string;
  fields: Record<string, string>;
}

/** 技能等级变更后同步到关联笔记；返回第一个冲突（通常 0 或 1 个）。 */
export async function vaultSyncSkillLevel(
  skillId: number,
  level: number
): Promise<PendingConflict | null> {
  try {
    const conflicts = await invoke<PendingConflict[]>("vault_sync_skill_level", {
      skillId,
      level,
    });
    return conflicts[0] ?? null;
  } catch {
    return null; // vault 未配置或不可读：静默降级
  }
}
