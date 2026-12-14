import SwiftUI
import InkunoMarkdown

/// The blocks the slash sheet inserts, and the backlink, which opens the backlink picker (`BacklinkPicker`) instead.
enum SlashItem: CaseIterable, Identifiable {
    case heading, bullet, numbered, task, quote, code, table, math, mermaid, divider, backlink

    var id: Self { self }

    var title: String {
        switch self {
        case .heading: return "Heading"
        case .bullet: return "Bullet list"
        case .numbered: return "Numbered list"
        case .task: return "Task"
        case .quote: return "Quote"
        case .code: return "Code block"
        case .table: return "Table"
        case .math: return "Math"
        case .mermaid: return "Mermaid"
        case .divider: return "Divider"
        case .backlink: return "Backlink"
        }
    }

    /// The item opens the backlink picker, which writes a link to a note, an HTML page or a picture of the vault,
    /// instead of inserting a block.
    var opensBacklinkPicker: Bool {
        self == .backlink
    }

    var symbol: String {
        switch self {
        case .heading: return "textformat.size"
        case .bullet: return "list.bullet"
        case .numbered: return "list.number"
        case .task: return "checkmark.square"
        case .quote: return "text.quote"
        case .code: return "chevron.left.forwardslash.chevron.right"
        case .table: return "tablecells"
        case .math: return "function"
        // "flowchart" needs iOS 18; the app runs on 17.
        case .mermaid: return "arrow.branch"
        case .divider: return "minus"
        case .backlink: return "link"
        }
    }

    /// The id of the block in the core's table (`InkunoCore.slashBlocks()`), which writes its Markdown and places
    /// the caret. `heading` is the level-2 heading the iPhone has always inserted. `backlink` is the core's picker
    /// command, not a block: `insertBlock` leaves the text as it is for it (the note opens the picker instead).
    var blockId: String {
        switch self {
        case .heading: return "h2"
        case .bullet: return "list"
        case .numbered: return "num"
        case .task: return "todo"
        case .quote: return "quote"
        case .code: return "code"
        case .table: return "table"
        case .math: return "math"
        case .mermaid: return "mermaid"
        case .divider: return "rule"
        case .backlink: return "backlink"
        }
    }
}

/// Three columns of block kinds, presented as a medium sheet by the note.
struct SlashSheet: View {
    let onPick: (SlashItem) -> Void

    private let columns = Array(repeating: GridItem(.flexible(), spacing: InkMetrics.gridGap), count: 3)

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVGrid(columns: columns, spacing: InkMetrics.gridGap) {
                    ForEach(SlashItem.allCases) { item in
                        Button {
                            onPick(item)
                        } label: {
                            tile(for: item)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(InkMetrics.cardMarginH)
            }
            .background(InkColor.sheet)
            .navigationTitle("Insert block")
            .navigationBarTitleDisplayMode(.inline)
        }
    }

    private func tile(for item: SlashItem) -> some View {
        VStack(spacing: 6) {
            Image(systemName: item.symbol)
                .font(InkType.scaled(22, weight: .medium))
                .foregroundStyle(InkColor.icon)
            Text(item.title)
                .font(InkType.caption)
                .foregroundStyle(InkColor.ink)
        }
        .frame(maxWidth: .infinity, minHeight: InkMetrics.tileMinHeight)
        .background(InkColor.chip, in: RoundedRectangle(cornerRadius: InkRadius.card, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: InkRadius.card, style: .continuous)
                .stroke(InkColor.chipLine, lineWidth: 1)
        )
        .accessibilityLabel(item.title)
    }
}
