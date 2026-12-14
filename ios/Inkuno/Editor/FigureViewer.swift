import SwiftUI
import InkunoMarkdown

/// The fullscreen viewer of one figure: Done on the left, Copy image and Share on the right, pinch to
/// zoom. Formulas render larger than in the note, as the prototype.
struct FigureViewer: View {
    /// The figure shown, for its title.
    let kind: FigureKind
    /// The figure's source, as its accessibility label.
    let source: String
    /// The note-size render, shown at once.
    let image: UIImage
    /// The renders, for the larger image zooming starts from.
    let cache: FigureCache
    /// The larger render: formulas at 30 pt, diagrams twice the column width.
    let largeRequest: FigureCache.Request
    /// Done: closes the viewer.
    let onDone: () -> Void
    /// A short notice for the stack ("Copied image").
    let onFlash: (String) -> Void

    @State private var large: UIImage?
    @State private var zoom: CGFloat = 1
    @State private var offset: CGSize = .zero
    @State private var copied = false
    @State private var observer: UUID?

    /// The image zooming starts from: the larger render once it lands.
    private var shown: UIImage {
        large ?? image
    }

    var body: some View {
        NavigationStack {
            ZStack {
                ScrollView([.horizontal, .vertical], showsIndicators: false) {
                    Image(uiImage: shown)
                        .resizable()
                        .aspectRatio(contentMode: .fit)
                        .accessibilityLabel(source)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
                .scaleEffect(zoom)
                .offset(offset)
                .gesture(MagnificationGesture()
                    .onChanged { zoom = min(3, max(0.5, $0)) }
                    .simultaneously(with: DragGesture()
                        .onChanged { offset = $0.translation }
                        .onEnded { _ in })
                )
                .onTapGesture(count: 2) {
                    zoom = 1
                    offset = .zero
                }
                if copied {
                    Text("Copied image")
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.toastInk)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                        .background(InkColor.toast, in: Capsule())
                        .transition(.opacity)
                }
            }
            .background(InkColor.sheet)
            .navigationTitle(kind == .mermaid ? "Diagram" : "Formula")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Done", action: onDone)
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        UIPasteboard.general.image = shown
                        onFlash("Copied image")
                        withAnimation { copied = true }
                        Task {
                            try? await Task.sleep(for: .seconds(2))
                            withAnimation { copied = false }
                        }
                    } label: {
                        Image(systemName: "doc.on.doc")
                    }
                    .accessibilityLabel("Copy image")
                }
                ToolbarItem(placement: .topBarTrailing) {
                    ShareLink(item: Image(uiImage: shown), preview: SharePreview(kind == .mermaid ? "Diagram" : "Formula"))
                }
            }
        }
        .onAppear {
            if case .ready(let image, _) = cache.entry(for: largeRequest) {
                large = image
            } else {
                observer = cache.observeChanges { [cache, largeRequest] in
                    if case .ready(let image, _) = cache.entry(for: largeRequest) {
                        large = image
                    }
                }
            }
        }
        .onDisappear {
            if let observer {
                cache.removeObserver(observer)
            }
        }
    }
}
