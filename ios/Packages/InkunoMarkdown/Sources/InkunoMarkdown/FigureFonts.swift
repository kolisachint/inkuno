import Foundation
import InkunoCore

/// The bundled text faces the figure engine draws with (Mermaid labels, math): Inter for prose
/// and JetBrains Mono for code, SIL OFL, bundled straight from `crates/inkuno-ui/assets/fonts` (`project.yml`).
/// The simulator has no readable system fonts, so without these the diagrams render blank labels.
/// Registered once at startup (`InkunoApp`), before any render: the core builds its font database
/// on the first render only.
public enum FigureFonts {
    private static var registered = false

    /// The bundled faces and the family each draws as.
    public static let faces: [(file: String, family: String)] = [
        ("Inter-Regular", "Inter"),
        ("Inter-Bold", "Inter"),
        ("JetBrainsMono[wght]", "JetBrains Mono"),
        ("JetBrainsMono-Bold", "JetBrains Mono"),
    ]

    /// The text face the figures draw with.
    public static let sans = "Inter"
    /// The code face the figures draw with.
    public static let mono = "JetBrains Mono"

    /// Passes the bundled font bytes to the core and draws every figure's text with them.
    /// Later calls do nothing: the core keeps the first registration.
    public static func registerOnce(bundle: Bundle = .main) {
        guard !registered else { return }
        registered = true
        let fonts = faces.compactMap { face in
            bundle.url(forResource: face.file, withExtension: "ttf")
                ?? bundle.url(forResource: face.file, withExtension: "otf")
        }.compactMap { url in
            try? Data(contentsOf: url)
        }
        registerFigureFonts(fonts: fonts, sans: sans, mono: mono)
    }
}
