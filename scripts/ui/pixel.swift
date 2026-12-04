// pixel.swift — 读 PNG 指定像素的亮度，用于判断侧栏哪一行处于选中态
// 用法：swift scripts/ui/pixel.swift shot.png 100,132 100,178 ...
// 输出：每行一个 "x,y=LUM"（0-255），解析失败则输出 ERR
import CoreGraphics
import Foundation
import ImageIO

guard CommandLine.arguments.count > 2 else {
  FileHandle.standardError.write("用法：pixel.swift <png> <x,y> [...]\n".data(using: .utf8)!)
  exit(2)
}

let pngPath = CommandLine.arguments[1]
guard let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: pngPath) as CFURL, nil),
      let img = CGImageSourceCreateImageAtIndex(src, 0, nil) else {
  FileHandle.standardError.write("读不到图片：\(pngPath)\n".data(using: .utf8)!)
  exit(1)
}

let w = img.width
let h = img.height
var buf = [UInt8](repeating: 0, count: w * h * 4)
guard let ctx = CGContext(
  data: &buf, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
  space: CGColorSpaceCreateDeviceRGB(),
  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
) else {
  FileHandle.standardError.write("建上下文失败\n".data(using: .utf8)!)
  exit(1)
}
// 统一画到 0,0 起点，避免原图 origin 造成上下颠倒
ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))

for arg in CommandLine.arguments.dropFirst(2) {
  let parts = arg.split(separator: ",")
  guard parts.count == 2, let px = Int(parts[0]), let py = Int(parts[1]) else {
    print("\(arg)=ERR")
    continue
  }
  guard px >= 0, px < w, py >= 0, py < h else {
    print("\(arg)=OOB")
    continue
  }
  // 实测：CGBitmapContext 里行序就是自上而下，x,y 直接当左上角原点用，不需要翻转
  let i = (py * w + px) * 4
  let r = Double(buf[i]), g = Double(buf[i + 1]), b = Double(buf[i + 2])
  let lum = Int((0.2126 * r + 0.7152 * g + 0.0722 * b).rounded())
  print("\(arg)=\(lum):\(Int(r)),\(Int(g)),\(Int(b))")
}
