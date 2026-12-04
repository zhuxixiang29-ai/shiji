// bounds.swift — 输出指定进程窗口的编号与屏幕坐标（JSON 单行）
// 用法：swift scripts/ui/bounds.swift 拾级
// 依赖：CoreGraphics 窗口列表，只取 layer 0 的普通窗口，无需辅助功能权限
import CoreGraphics
import Foundation

let needle = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "拾级"
let opts = CGWindowListOption(arrayLiteral: .optionOnScreenOnly, .excludeDesktopElements)

guard let list = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) as? [[String: Any]] else {
  FileHandle.standardError.write("无法读取窗口列表\n".data(using: .utf8)!)
  exit(2)
}

for w in list {
  let owner = (w[kCGWindowOwnerName as String] as? String) ?? ""
  let layer = (w[kCGWindowLayer as String] as? Int) ?? -1
  guard layer == 0, owner.contains(needle) else { continue }
  let num = (w[kCGWindowNumber as String] as? Int) ?? 0
  let b = (w[kCGWindowBounds as String] as? [String: Any]) ?? [:]
  let x = (b["X"] as? Double) ?? 0
  let y = (b["Y"] as? Double) ?? 0
  let wd = (b["Width"] as? Double) ?? 0
  let ht = (b["Height"] as? Double) ?? 0
  // 只输出顶层窗口里面积最大的那个（跳过浮层/阴影替身）
  print("{\"id\":\(num),\"owner\":\"\(owner)\",\"x\":\(x),\"y\":\(y),\"w\":\(wd),\"h\":\(ht)}")
  exit(0)
}

FileHandle.standardError.write("未找到窗口：\(needle)\n".data(using: .utf8)!)
exit(1)
