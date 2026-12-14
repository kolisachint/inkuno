// The Rust core's bindings (InkunoCore) and the Markdown package (InkunoMarkdown) both name these
// types. This module means the package's: a declaration here wins over both imports.
import InkunoMarkdown

typealias EnterOutcome = InkunoMarkdown.EnterOutcome
typealias LineKind = InkunoMarkdown.LineKind
typealias LineLayout = InkunoMarkdown.LineLayout
typealias StyleRun = InkunoMarkdown.StyleRun
