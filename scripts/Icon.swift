import AppKit

// Render each size at native resolution, including the small Finder variants.
let destination = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
for size in [16, 32, 128, 256, 512] {
  for scale in [1, 2] {
    let width = size * scale
    let rep = NSBitmapImageRep(
      bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: width,
      bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
      colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    let context = NSGraphicsContext(bitmapImageRep: rep)!
    NSGraphicsContext.current = context
    context.cgContext.scaleBy(x: CGFloat(width) / 1024, y: CGFloat(width) / 1024)
    let base = NSBezierPath(
      roundedRect: NSRect(x: 68, y: 68, width: 888, height: 888), xRadius: 210, yRadius: 210)
    NSGradient(
      starting: NSColor(srgbRed: 0.05, green: 0.10, blue: 0.18, alpha: 1),
      ending: NSColor(srgbRed: 0.08, green: 0.31, blue: 0.36, alpha: 1))!.draw(in: base, angle: 70)
    NSColor.white.withAlphaComponent(0.18).setStroke()
    base.lineWidth = 5
    base.stroke()
    let center = NSPoint(x: 512, y: 512)
    for n in 0..<6 {
      let angle = Double(n) * .pi / 3 + .pi / 6
      let point = NSPoint(x: 512 + 246 * cos(angle), y: 512 + 246 * sin(angle))
      let link = NSBezierPath()
      link.move(to: center)
      link.line(to: point)
      link.lineWidth = 30
      NSColor(srgbRed: 0.26, green: 0.73, blue: 0.79, alpha: 1).setStroke()
      link.stroke()
      NSColor(
        srgbRed: 0.12 + 0.05 * Double(n), green: 0.86, blue: 0.82 + 0.02 * Double(n), alpha: 1
      ).setFill()
      NSBezierPath(ovalIn: NSRect(x: point.x - 82, y: point.y - 82, width: 164, height: 164)).fill()
    }
    NSColor.white.setFill()
    NSBezierPath(ovalIn: NSRect(x: 409, y: 409, width: 206, height: 206)).fill()
    context.flushGraphics()
    NSGraphicsContext.restoreGraphicsState()
    let suffix = scale == 2 ? "@2x" : ""
    let filename = "icon_\(size)x\(size)\(suffix).png"
    try rep.representation(using: .png, properties: [:])!.write(
      to: destination.appendingPathComponent(filename))
  }
}
