#if os(macOS)
import SwiftUI

// What only iPhone and iPad have. The shared screens ask for it, and here it does something else or nothing.

extension View {
    /// Covers the whole window when it is put on a window's outermost screen, which is where the film's cover is.
    func fullScreenCover<Item: Identifiable, Cover: View>(item: Binding<Item?>, onDismiss: (() -> Void)? = nil,
                                                          @ViewBuilder content: @escaping (Item) -> Cover) -> some View {
        modifier(WindowCover(item: item, onDismiss: onDismiss, cover: content))
    }

    func keyboardType(_ type: TouchKeyboard) -> some View { self }
    func textInputAutocapitalization(_ capitals: TouchCapitals?) -> some View { self }
    func navigationBarTitleDisplayMode(_ mode: BarTitle) -> some View { self }
    func statusBarHidden(_ hidden: Bool) -> some View { self }
}

enum TouchKeyboard { case URL, emailAddress, numberPad, decimalPad, webSearch }
enum TouchCapitals { case never, words, sentences, characters }
enum BarTitle { case automatic, inline, large }

private struct WindowCover<Item: Identifiable, Cover: View>: ViewModifier {
    @Binding var item: Item?
    let onDismiss: (() -> Void)?
    let cover: (Item) -> Cover

    /// While the film is in the small window, what is below can be used.
    private var covers: Bool { item != nil && !PlayingNow.shared.isAside }

    func body(content: Content) -> some View {
        ZStack {
            content
                .disabled(covers)
                .accessibilityHidden(covers)
            if let item {
                cover(item)
                    .modifier(FadesIn())
                    .environment(\.closeCover, CloseCover {
                        guard self.item?.id == item.id else { return }      // another one may have come in between
                        self.item = nil
                        onDismiss?()
                    })
                    .safeAreaPadding(.top, TitleBar.below)
                    .id(item.id)
            }
        }
    }
}

/// It isn't faded out, because the next film's player would come up while this one's is still there.
private struct FadesIn: ViewModifier {
    @State private var isUp = false

    func body(content: Content) -> some View {
        content
            .opacity(isUp ? 1 : 0)
            .onAppear { withAnimation(.easeOut(duration: 0.3)) { isUp = true } }
    }
}

/// Like SwiftUI's `dismiss`, which would close the whole window.
struct CloseCover {
    var action: () -> Void = {}
    func callAsFunction() { action() }
}

private struct CloseCoverKey: EnvironmentKey {
    static var defaultValue: CloseCover { CloseCover() }
}

extension EnvironmentValues {
    var closeCover: CloseCover {
        get { self[CloseCoverKey.self] }
        set { self[CloseCoverKey.self] = newValue }
    }
}
#endif
