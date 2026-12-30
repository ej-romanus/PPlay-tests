import SwiftUI

struct SearchField: View {
    @Binding var text: String
    var isFocused: FocusState<Bool>.Binding
    var prompt = tr("Films, series and people")
    var label = tr("Search films, series and people")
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
        .frame(minHeight: 52)
        .background(theme.surface, in: .rect(cornerRadius: min(theme.corner, 26)))
        .contentShape(Rectangle())
        .onTapGesture { isFocused.wrappedValue = true }
    }
}
