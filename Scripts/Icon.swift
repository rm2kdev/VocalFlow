import AppKit
let folder = URL(fileURLWithPath: CommandLine.arguments[1])
for size in [16, 32, 128, 256, 512] {
    for scale in [1,2] {
        let pixels = size * scale
        let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
        let t = AffineTransform(scale: CGFloat(pixels) / 1024)
        (t as NSAffineTransform).concat()
        let bg = NSBezierPath(roundedRect: NSRect(x: 80,y: 80,width: 864,height: 864), xRadius: 200,yRadius: 200)
        NSGradient(starting: NSColor(srgbRed: 0.03,green: 0.12,blue: 0.17,alpha: 1),
                   ending: NSColor(srgbRed: 0.06,green: 0.37,blue: 0.34,alpha: 1))!.draw(in: bg, angle: 65)
        for (index, height) in [130,290,440,210,510,345,152].enumerated() {
            NSColor(srgbRed: 0.36 + Double(index)*0.06, green: 0.97, blue: 0.8, alpha: 1).setFill()
            NSBezierPath(roundedRect: NSRect(x: 240 + index*82, y: 512-height/2, width: 52, height: height), xRadius: 26, yRadius: 26).fill()
        }
        NSGraphicsContext.restoreGraphicsState()
        let suffix = scale == 1 ? "" : "@2x"
        try rep.representation(using: .png, properties: [:])!.write(to: folder.appending(path: "icon_\(size)x\(size)\(suffix).png"))
    }
}
