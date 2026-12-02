import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";

export type NotifyResult = "sent" | "denied" | "unsupported";

/** 桌面通知：失败降级为应用内提醒（返回 denied 由调用方展示 banner）。 */
export async function notify(title: string, body: string): Promise<NotifyResult> {
  try {
    let granted = await isPermissionGranted();
    if (!granted) {
      const perm = await requestPermission();
      granted = perm === "granted";
    }
    if (!granted) return "denied";
    sendNotification({ title, body });
    return "sent";
  } catch {
    return "unsupported";
  }
}
