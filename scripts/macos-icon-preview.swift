// Usage: swift scripts/macos-icon-preview.swift <Inkuno.app> <output-dir>
//
// Draws the app's Finder/Dock icon as macOS shows it in the light and the dark look, to
// icon-light.png and icon-dark.png, so a CI run shows what the icon looks like on that macOS.
// On macOS 26 and later both come from Assets.car; before that both are the .icns.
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
    }
    guard let data = png else {
        FileHandle.standardError.write("could not draw the \(name) icon\n".data(using: .utf8)!)
        exit(1)
    }
    let file = outDir.appendingPathComponent("icon-\(name).png")
    try data.write(to: file)
    print("wrote \(file.path)")
}
