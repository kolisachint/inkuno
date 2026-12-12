// Usage: swift scripts/macos-icon-preview.swift <Inkuno.app> <output-dir>
//
// Draws the app's Finder/Dock icon as macOS shows it in the light and the dark look, to
// icon-light.png and icon-dark.png, so a CI run shows what the icon looks like on that macOS.
// On macOS 26 and later both come from Assets.car; before that both are the .icns.
// It also prints each picture's mean brightness (0 black to 1 white), so the log shows the
// dark look really is darker without opening the pictures.
import AppKit

let args = CommandLine.arguments
guard args.count == 3 else {
    FileHandle.standardError.write("usage: macos-icon-preview.swift <app> <output-dir>\n".data(using: .utf8)!)
    exit(2)
}
let appPath = args[1]
let outDir = URL(fileURLWithPath: args[2], isDirectory: true)
try FileManager.default.createDirectory(at: outDir, withIntermediateDirectories: true)

let size = 512

/// Mean of (r+g+b)/3 over the pixels the icon covers (alpha above one half).
func meanBrightness(_ rep: NSBitmapImageRep) -> Double {
    var total = 0.0
    var count = 0
    for y in stride(from: 0, to: rep.pixelsHigh, by: 4) {
        for x in stride(from: 0, to: rep.pixelsWide, by: 4) {
            guard let c = rep.colorAt(x: x, y: y)?.usingColorSpace(.deviceRGB), c.alphaComponent > 0.5
            else { continue }
            total += Double(c.redComponent + c.greenComponent + c.blueComponent) / 3
            count += 1
        }
    }
    return count == 0 ? 0 : total / Double(count)
}
for (name, look) in [("light", NSAppearance.Name.aqua), ("dark", NSAppearance.Name.darkAqua)] {
    guard let appearance = NSAppearance(named: look) else { continue }
    NSApplication.shared.appearance = appearance
    var png: Data?
    appearance.performAsCurrentDrawingAppearance {
        let icon = NSWorkspace.shared.icon(forFile: appPath)
        guard let rep = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
        else { return }
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
        icon.draw(in: NSRect(x: 0, y: 0, width: size, height: size))
        NSGraphicsContext.restoreGraphicsState()
        png = rep.representation(using: .png, properties: [:])
        print("\(name): mean brightness \(String(format: "%.3f", meanBrightness(rep)))")
    }
    guard let data = png else {
        FileHandle.standardError.write("could not draw the \(name) icon\n".data(using: .utf8)!)
        exit(1)
    }
    let file = outDir.appendingPathComponent("icon-\(name).png")
    try data.write(to: file)
    print("wrote \(file.path)")
}
