import SwiftUI

struct SearchField: View {
    @Binding var text: String
    var isFocused: FocusState<Bool>.Binding
    var prompt = tr("Films, series and people")
    var label = tr("Search films, series and people")
    var height = 52.0
    let submit: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 10) {
            IconView(.search, size: 22).foregroundStyle(theme.muted)
            TextField("", text: $text, prompt: Text(prompt).foregroundStyle(theme.muted))
                .textFieldStyle(.plain)
                .lettering(17)
                .foregroundStyle(theme.text)
                .focused(isFocused)
                .autocorrectionDisabled()
                .textInputAutocapitalization(.never)
                .submitLabel(.search)
                .onSubmit(submit)
                .accessibilityLabel(label)
                .accessibilityAddTraits(.isSearchField)
                #if os(macOS)
                .onExitCommand(perform: leave)
                #else
                .onKeyPress(.escape) { leave(); return .handled }
                #endif
            if !text.isEmpty {
                IconButton(tr("Clear"), .close, size: 19) {
                    text = ""
                    isFocused.wrappedValue = true
                }
                .foregroundStyle(theme.muted)
            }
        }
        .padding(.leading, 16)
        .padding(.trailing, text.isEmpty ? 16 : 4)
        .frame(minHeight: height)
        .background(theme.surface, in: .rect(cornerRadius: min(theme.corner, 26)))
        .contentShape(Rectangle())
        .onTapGesture { isFocused.wrappedValue = true }
    }

    /// Escape takes the words away first, and then the keyboard.
    private func leave() { if text.isEmpty { isFocused.wrappedValue = false } else { text = "" } }
}
