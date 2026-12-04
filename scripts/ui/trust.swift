// trust.swift — 检查当前进程有没有「辅助功能」权限（合成点击/按键的前提）
// 输出：true / false
import ApplicationServices

print(AXIsProcessTrusted() ? "true" : "false")
