import InkunoCore
import SwiftUI
import UIKit
import InkunoMarkdown

extension View {
    /// The floating tab bar under a tab's page (Home, Notes and its folders, Tasks, Settings, Trash): the page's lists
    /// end above it and scroll under it. The pill itself reaches down into the bottom safe area, hovering just above
    /// the home indicator as the system's floating bars do (`InkTabBarInset`).
    func inkTabBar() -> some View {
        modifier(InkTabBarInset())
    }
}

/// Puts the tab bar in the bottom safe area inset, dropped into the room the home indicator takes: the pill's bottom
/// sits `InkTabBar.homeIndicatorGap` above the indicator line, while the inset the page is given stays the bar's full
/// height, so lists and scroll views still end clear of the pill.
private struct InkTabBarInset: ViewModifier {
    /// The room the bottom safe area (the home indicator) takes: read off the page's own frame, which fills the screen.
    @State private var bottomSafeArea: CGFloat = 0

    func body(content: Content) -> some View {
        content
            .background {
                GeometryReader { proxy in
                    Color.clear.preference(key: BottomSafeAreaKey.self, value: proxy.safeAreaInsets.bottom)
                }
            }
            .onPreferenceChange(BottomSafeAreaKey.self) { bottomSafeArea = $0 }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                InkTabBar(bottomSafeArea: bottomSafeArea)
            }
    }
}

/// The bottom safe area inset of the screen, from the page's background reader up to `InkTabBarInset`.
private struct BottomSafeAreaKey: PreferenceKey {
    static var defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}

/// The tab bar (prototype v6.2 `#tabbar`): a rounded pill with Home, Notes, Tasks and Search, each an icon over a small
/// label, the tab on screen in the accent on the selected wash; the open-notes button floats beside it. Search opens
/// the palette with the keyboard up. The bar steps aside while the keyboard is up (prototype v6.2 row 10).
struct InkTabBar: View {
    @Environment(Navigator.self) private var nav
    /// The room the screen's bottom safe area takes (the home indicator): read by `InkTabBarInset`.
    var bottomSafeArea: CGFloat = 0
    /// The on-screen keyboard is up (a hardware keyboard's small bar does not count).
    @State private var keyboardUp = false

    /// The room between the pill's bottom and the screen's bottom edge when the bar sits in the safe area (no home
    /// indicator to clear).
    private static let bottomPadding: CGFloat = 4
    /// The home indicator line sits this far above the screen's bottom edge (its 5 pt bar, 8 pt up).
    private static let homeIndicatorLine: CGFloat = 13
    /// The room kept between the pill's bottom and the home indicator line.
    private static let homeIndicatorGap: CGFloat = 8

    /// How far the bar drops into the bottom safe area: down to `homeIndicatorGap` above the home indicator line,
    /// and no further (a device with no home indicator keeps the bar's own bottom room).
    private var drop: CGFloat {
        max(0, bottomSafeArea + Self.bottomPadding - Self.homeIndicatorLine - Self.homeIndicatorGap)
    }

    var body: some View {
        // A stack, not a Group: it stays on screen while empty, so it still hears the keyboard go.
        VStack(spacing: 0) {
            if !keyboardUp {
                bar
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { note in
            let frame = (note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? NSValue)?.cgRectValue ?? .zero
            keyboardUp = frame.height > 120
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in
            keyboardUp = false
        }
    }

    private var bar: some View {
        HStack(spacing: 10) {
            HStack(spacing: 0) {
                place(.home, title: "Home", symbol: "house")
                place(.notes, title: "Notes", symbol: "folder")
                place(.tasks, title: "Tasks", symbol: "checkmark.square")
                placeButton(title: "Search", symbol: "magnifyingglass", selected: false, id: "tab-search") {
                    nav.requestSearch()
                }
            }
            .padding(4)
            .frame(height: 62)
            .background(FloatingBarBackground(shape: Capsule()))
            OpenNotesButton(size: 62, floating: true)
        }
        .padding(.horizontal, 14)
        .padding(.top, 6)
        // Negative room under the bar: its content is drawn down into the safe area, as far as `drop` says.
        .padding(.bottom, Self.bottomPadding - drop)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("tab-bar")
    }

    /// A tab: a tap shows it, or takes the tab on screen back to its first page (`Navigator.select`).
    private func place(_ tab: AppTab, title: String, symbol: String) -> some View {
        placeButton(title: title, symbol: symbol, selected: nav.tab == tab, id: "tab-\(tab.rawValue)") {
            nav.select(tab)
        }
    }

    /// One button of the pill: the icon (22 pt) over its label (10.5 pt SemiBold), soft, or in the accent on the
    /// selected wash when its tab is on screen.
    private func placeButton(
        title: String, symbol: String, selected: Bool, id: String, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            VStack(spacing: 2) {
                Image(systemName: symbol)
                    .font(.system(size: 20, weight: .regular))
                    .frame(height: 24)
                Text(title)
                    .font(InkType.scaled(10.5, weight: .semibold, style: .caption2))
                    .lineLimit(1)
            }
            .foregroundStyle(selected ? InkColor.accent : InkColor.soft)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background {
                if selected {
                    Capsule().fill(InkColor.selected)
                }
            }
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityIdentifier(id)
    }
}

/// The ground of a floating bar or button: the sheet colour over a blur, a hairline rim and a soft shadow (the
/// prototype's `color-mix(var(--sheet) 82%)` with `backdrop-filter`).
struct FloatingBarBackground<S: InsettableShape>: View {
    let shape: S

    var body: some View {
        shape
            .fill(.ultraThinMaterial)
            .overlay(shape.fill(InkColor.sheet.opacity(0.82)))
            .overlay(shape.strokeBorder(InkColor.hairline, lineWidth: 1))
            .shadow(color: .black.opacity(0.06), radius: 1, y: 1)
            .shadow(color: .black.opacity(0.12), radius: 15, y: 10)
    }
}

/// The open-notes button (prototype v6.2 `.ntab`): two squares with the count of open notes in the front one. Beside
/// the tab bar on a tab's page, inside the note bar on a note. It shows the open-notes overlay.
struct OpenNotesButton: View {
    @Environment(Navigator.self) private var nav
    /// The button's width and height.
    var size: CGFloat = 44
    /// A round floating button of its own (beside the tab bar), not a button inside a bar.
    var floating = false

    var body: some View {
        let count = nav.openNotes.count
        Button {
            nav.showOpenNotes = true
        } label: {
            ZStack {
                OpenNotesGlyph()
                    .stroke(style: StrokeStyle(lineWidth: 1.6, lineCap: .round, lineJoin: .round))
                    .frame(width: 22, height: 22)
                Text("\(count)")
                    .font(.system(size: 9.5, weight: .bold))
                    .monospacedDigit()
                    .offset(x: 1.8, y: 1.8)
            }
            .foregroundStyle(InkColor.ink)
            .frame(width: size, height: size)
            .background {
                if floating {
                    FloatingBarBackground(shape: Circle())
                }
            }
            .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(countLabel(n: UInt64(clamping: count), one: "open note", many: "open notes"))
        .accessibilityIdentifier("open-notes")
    }
}

/// The prototype's `tabs` icon on its 18-unit grid: a front square, and the corner of the one behind it.
struct OpenNotesGlyph: Shape {
    func path(in rect: CGRect) -> Path {
        let s = min(rect.width, rect.height) / 18
        let x = rect.minX, y = rect.minY
        var path = Path()
        path.addRoundedRect(
            in: CGRect(x: x + 5.5 * s, y: y + 5.5 * s, width: 10 * s, height: 10 * s),
            cornerSize: CGSize(width: 2.2 * s, height: 2.2 * s)
        )
        path.move(to: CGPoint(x: x + 12.5 * s, y: y + 3 * s))
        path.addLine(to: CGPoint(x: x + 4.7 * s, y: y + 3 * s))
        path.addQuadCurve(to: CGPoint(x: x + 3 * s, y: y + 4.7 * s), control: CGPoint(x: x + 3 * s, y: y + 3 * s))
        path.addLine(to: CGPoint(x: x + 3 * s, y: y + 12.5 * s))
        return path
    }
}

/// The open notes (prototype v6.2 `tabsHTML`), like Safari's tab view: a full-screen overlay over the app, with a
/// header (the count, and Done) and a two-column grid of cards, Home always first, then each open note with its folder
/// and the start of its text, the note on screen outlined in the accent. A tap goes to the card at once, with no slide;
/// its × takes it off the list. RootView shows it over the tab bar, with a short fade (`Navigator.showOpenNotes`).
struct OpenNotesOverlay: View {
    @Environment(VaultStore.self) private var vault
    @Environment(Navigator.self) private var nav
    /// The start of each open note's text, read when the overlay shows.
    @State private var excerpts: [URL: String] = [:]
    /// The first line of each scratch note among the open notes, read off the main thread with the excerpts.
    @State private var scratchTitles: [URL: String] = [:]

    /// The open notes still on disk.
    private var notes: [URL] {
        nav.openNotes.urls.filter { FileManager.default.fileExists(atPath: $0.path) }
    }

    var body: some View {
        let shown = notes
        let current = nav.currentNote?.standardizedFileURL
        VStack(spacing: 0) {
            header(count: shown.count)
            ScrollView {
                LazyVGrid(
                    columns: [GridItem(.flexible(), spacing: 12), GridItem(.flexible(), spacing: 12)],
                    spacing: 12
                ) {
                    card(title: "Home", line: "Today, tasks and recent notes", current: false, close: nil) {
                        open { nav.goHome() }
                    }
                    ForEach(shown, id: \.self) { url in
                        card(
                            title: title(of: url),
                            line: line(of: url),
                            current: url == current,
                            close: { nav.closeOpenNote(url) }
                        ) {
                            open { nav.goToNote(url) }
                        }
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 8)
            }
        }
        .background(InkColor.ground.ignoresSafeArea())
        .accessibilityAddTraits(.isModal)
        .onAppear {
            // A focused editor under the overlay would keep the keyboard up and take the typing.
            UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        }
        .task(id: shown) { await loadExcerpts(shown) }
    }

    /// The header: the count of open notes, and Done, which hides the overlay.
    private func header(count: Int) -> some View {
        HStack(spacing: 12) {
            Text(countLabel(n: UInt64(clamping: count), one: "open note", many: "open notes"))
                .font(InkType.scaled(17, weight: .semibold))
                .foregroundStyle(InkColor.ink)
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            Button("Done") { nav.showOpenNotes = false }
                .fontWeight(.semibold)
                .accessibilityIdentifier("open-notes.done")
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
    }

    /// One card: its title (15 pt SemiBold), a soft line under it, and a close button at its top right.
    private func card(
        title: String, line: String, current: Bool, close: (() -> Void)?, action: @escaping () -> Void
    ) -> some View {
        let shape = RoundedRectangle(cornerRadius: InkRadius.card, style: .continuous)
        return ZStack(alignment: .topTrailing) {
            Button(action: action) {
                VStack(alignment: .leading, spacing: 6) {
                    Text(title)
                        .font(InkType.scaled(15, weight: .semibold))
                        .foregroundStyle(InkColor.ink)
                        .lineLimit(2)
                        .padding(.trailing, close == nil ? 0 : 24)
                    Text(line)
                        .font(InkType.scaled(12.5))
                        .lineSpacing(2)
                        .foregroundStyle(InkColor.soft)
                        .lineLimit(5)
                    Spacer(minLength: 0)
                }
                .padding(EdgeInsets(top: 14, leading: 12, bottom: 14, trailing: 12))
                .frame(maxWidth: .infinity, minHeight: 150, maxHeight: 150, alignment: .topLeading)
                .background(InkColor.sheet, in: shape)
                .overlay(shape.strokeBorder(current ? InkColor.accent : InkColor.hairline, lineWidth: current ? 2 : 1))
                .contentShape(shape)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("open-note-card")
            .accessibilityAddTraits(current ? .isSelected : [])
            if let close {
                Button(action: close) {
                    Image(systemName: "xmark")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundStyle(InkColor.soft)
                        .frame(width: 26, height: 26)
                        .background(InkColor.selected, in: Circle())
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Close \(title)")
            }
        }
    }

    /// A card's title: the note's name, or a scratch note's first line (read with the excerpts; its name until
    /// then, as `FileOps.title` reads only the URL).
    private func title(of url: URL) -> String {
        let scratch = ScratchStore.folder(forVault: vault.vaultURL)
        if ScratchStore.holds(url, in: scratch), let title = scratchTitles[url] {
            return title
        }
        return FileOps.title(of: url)
    }

    /// A card's line: where the note sits, then the start of its text.
    private func line(of url: URL) -> String {
        let place = NoteLocation.of(url, root: vault.vaultURL, scratchFolder: ScratchStore.folder(forVault: vault.vaultURL)).label
        let excerpt = excerpts[url] ?? ""
        return excerpt.isEmpty ? place : "\(place) · \(excerpt)"
    }

    /// Goes to a card at once, with no slide: `go` runs in a transaction that disables animations, then the overlay
    /// hides (its fade animates, over the page that is already there).
    private func open(_ go: () -> Void) {
        var transaction = Transaction()
        transaction.disablesAnimations = true
        withTransaction(transaction, go)
        nav.showOpenNotes = false
    }

    /// Reads the start of each open note's text off the main thread, several at once (the first 1 KB, or the whole
    /// note when that holds no text line), and the title of each scratch note among them. A note already read is
    /// not read again.
    private func loadExcerpts(_ notes: [URL]) async {
        let vault = self.vault
        let scratchFolder = ScratchStore.folder(forVault: vault.vaultURL)
        let scratch = notes.filter { ScratchStore.holds($0, in: scratchFolder) }
        let titles = await Task.detached(priority: .userInitiated) {
            Dictionary(uniqueKeysWithValues: scratch.map { ($0, ScratchStore.title(of: $0)) })
        }.value
        guard !Task.isCancelled else { return }
        for (url, title) in titles { scratchTitles[url] = title }

        let unread = notes.filter { excerpts[$0] == nil }
        let results = await withTaskGroup(of: (URL, String?).self) { group in
            for url in unread {
                group.addTask {
                    guard let head = try? await vault.readNotePrefixInBackground(at: url, limit: 1024) else {
                        return (url, nil)
                    }
                    var excerpt = NoteExcerpt.of(head.text)
                    if excerpt.isEmpty, !head.complete, let text = try? await vault.readNoteInBackground(at: url) {
                        excerpt = NoteExcerpt.of(text)
                    }
                    return (url, excerpt)
                }
            }
            var found: [(URL, String?)] = []
            for await result in group { found.append(result) }
            return found
        }
        guard !Task.isCancelled else { return }
        for (url, excerpt) in results {
            guard let excerpt else { continue }
            excerpts[url] = excerpt
        }
    }
}

/// The path of a folder in a menu (prototype v6.2 `locMenu`): Notes, then each folder down to `folder`, indented. Each
/// opens that folder in the Notes tab, with the folders above it under Back.
struct FolderPathItems: View {
    @Environment(VaultStore.self) private var vault
    @Environment(Navigator.self) private var nav
    /// The folder whose path is shown; nil (the top of the vault): Notes alone.
    let folder: URL?

    var body: some View {
        if let root = vault.vaultURL {
            Button {
                nav.showFolder(nil, root: root)
            } label: {
                Label("Notes", systemImage: "folder")
            }
            ForEach(Array(chain(root: root).enumerated()), id: \.offset) { depth, url in
                Button {
                    nav.showFolder(url, root: root)
                } label: {
                    Label(Self.indented(url.lastPathComponent, depth: depth + 1), systemImage: "folder")
                }
            }
        }
    }

    private func chain(root: URL) -> [URL] {
        folder.map { FolderPath.chain(to: $0, root: root) } ?? []
    }

    /// A folder's name in the menu, indented one em space per level under Notes (a menu has no indentation of its own).
    static func indented(_ name: String, depth: Int) -> String {
        String(repeating: "\u{2003}", count: depth) + name
    }
}
