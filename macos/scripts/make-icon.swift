// Renders the macOS app icon from the square iOS artwork: macOS icons sit on a rounded
// rectangle with transparent margin (1024 canvas, 824 body), unlike full-bleed iOS icons.
// Usage: swift make-icon.swift <source.png> <out.png>
import AppKit

let args = CommandLine.arguments
guard args.count == 3, let source = NSImage(contentsOfFile: args[1]) else {
    FileHandle.standardError.write(Data("usage: make-icon.swift <source.png> <out.png>\n".utf8))
    exit(1)
}

let canvas = 1024
let body = CGRect(x: 100, y: 100, width: 824, height: 824)
guard let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: canvas, pixelsHigh: canvas,
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
) else { exit(1) }

NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
let shadow = NSShadow()
shadow.shadowColor = NSColor.black.withAlphaComponent(0.35)
shadow.shadowBlurRadius = 18
shadow.shadowOffset = NSSize(width: 0, height: -8)
let path = NSBezierPath(roundedRect: body, xRadius: 185, yRadius: 185)
NSGraphicsContext.saveGraphicsState()
shadow.set()
NSColor(red: 0x0D / 255, green: 0x0F / 255, blue: 0x15 / 255, alpha: 1).setFill()
path.fill()
NSGraphicsContext.restoreGraphicsState()
path.addClip()
source.draw(in: body, from: .zero, operation: .sourceOver, fraction: 1)
NSGraphicsContext.restoreGraphicsState()

guard let png = rep.representation(using: .png, properties: [:]) else { exit(1) }
try png.write(to: URL(fileURLWithPath: args[2]))
