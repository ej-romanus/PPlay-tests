import SwiftUI

/// A page to itself, with the artwork of something Home shows.
struct SignInPage: View {
    /// Goes on without an account.
    let leave: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    /// For someone who has no account yet.
    @State private var isNew = false

    /// Lines to read and boxes to fill in are no wider than on a phone.
    private var width: Double { min(440, measures.column) }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 17) {
                welcome
                VStack(spacing: 17) {
                    SignInForm(isNew: $isNew)
                    WordButton(tr("Continue without an account"), action: leave)
                }
                .frame(width: width)
                .padding(.horizontal, measures.margin)
            }
            .padding(.bottom, max(12, 34 - measures.safe.bottom))
            .frame(width: measures.page, alignment: .leading)
            .frame(minHeight: measures.pageHeight - measures.safe.bottom)
        }
        .scrollIndicators(.hidden)
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        .ignoresSafeArea(.container, edges: .top)
        .background(theme.background, ignoresSafeAreaEdges: .all)
    }

    /// Takes the height that the form leaves over. Its words lie on the artwork, whatever the size of the text.
    private var welcome: some View {
        VStack(alignment: .leading, spacing: 17) {
            Spacer(minLength: measures.top + 60)
            Logo(height: 44, front: .white, back: .white.opacity(0.5))
            Text(isNew ? tr("Make a Stremio account to keep your add-ons, library and progress. It’s free.") : tr("Sign in with your Stremio account to bring your add-ons, library and progress."))
                .lettering(17).lineSpacing(2)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: width, alignment: .leading)
        }
        .foregroundStyle(theme.heroText)
        .padding(.horizontal, measures.margin)
        .padding(.bottom, theme.isLight ? 17 : 0)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
        .background { theme.heroFade.gradient }
        .background(alignment: .top) {
            Artwork(address: HomeShelf.shared.artwork, size: CGSize(width: measures.page, height: max(500, measures.pageHeight * 0.62)),
                    anchor: UnitPoint(x: 0.5, y: 0.1))
        }
        .clipped()
    }
}

/// What has to be put right in the form before it can be sent.
enum SignInProblem: Equatable {
    case email, again, terms

    /// The first one. The fields for a new account only count for that.
    static func first(email: String, password: String, again: String, agrees: Bool, isNew: Bool) -> SignInProblem? {
        let sides = email.trimmingCharacters(in: .whitespaces).split(separator: "@", omittingEmptySubsequences: false)
        guard sides.count > 1, sides[0] != "", let place = sides.last, place.split(separator: ".").count > 1 else { return .email }
        guard isNew else { return nil }
        return again != password ? .again : agrees ? nil : .terms
    }

    var text: String {
        switch self {
        case .email: tr("That isn’t an email address.")
        case .again: tr("The two passwords aren’t the same.")
        case .terms: tr("Agree to the terms to go on.")
        }
    }
}

/// Below the field that it is about.
private struct ProblemLine: View {
    let problem: SignInProblem
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            IconView(.info, size: 15).foregroundStyle(theme.ink)
            Text(problem.text).lettering(14).foregroundStyle(theme.text)
        }
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .combine)
    }
}

private struct SignInForm: View {
    enum Field { case email, password, again }

    @Binding var isNew: Bool
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.openURL) private var openURL
    @State private var email = ""
    @State private var password = ""
    @State private var again = ""
    @State private var agrees = false
    /// Of what was wrong when the viewer wanted to go on.
    @State private var problem: SignInProblem?
    @FocusState private var field: Field?

    private var isBusy: Bool { core.account.state == .signingIn }

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            label(tr("Email"))
            TextField("", text: $email, prompt: Text("name@example.com").foregroundStyle(theme.muted))
                .textContentType(.username).keyboardType(.emailAddress).submitLabel(.next)
                .textInputAutocapitalization(.never).autocorrectionDisabled()
                .focused($field, equals: .email)
                .onSubmit { field = .password }
                .accessibilityLabel("Email")
                .boxed()
            if problem == .email { ProblemLine(problem: .email) }
        }
        .onAppear { if email.isEmpty, let ended = core.endedEmail { email = ended } }
        .onChange(of: email) { changed(.email) }
        .onChange(of: password) { changed(.again) }
        .onChange(of: again) { changed(.again) }
        .onChange(of: agrees) { changed(.terms) }
        VStack(alignment: .leading, spacing: 7) {
            HStack {
                label(tr("Password"))
                Spacer(minLength: 8)
                if !isNew, let page = Self.newPassword(for: email) {
                    WordButton(tr("Forgot password?"), size: 14) { openURL(page) }.padding(.vertical, -13)
                }
            }
            SecureField("", text: $password)
                .textContentType(isNew ? .newPassword : .password).submitLabel(isNew ? .next : .go).focused($field, equals: .password)
                .onSubmit { if isNew { field = .again } else { signIn() } }
                .accessibilityLabel("Password")
                .boxed()
        }
        if isNew { NewAccountFields(password: password, problem: problem, field: $field, again: $again, agrees: $agrees, done: signIn) }
        Button(action: signIn) {
            HStack(spacing: 10) {
                if isBusy { ProgressView().controlSize(.small) }
                Text(isNew ? isBusy ? tr("Making your account") : tr("Make account") : isBusy ? tr("Signing in") : tr("Sign in"))
            }
        }
        .buttonStyle(.theme(.main, height: 54, fills: true))
        .disabled(isBusy || email.isEmpty || password.isEmpty)
        .onDisappear {
            (password, again) = ("", "")
            core.drop(.signInFailed)
        }
        if let notice = core.notice(of: .signInFailed) { failed(notice) }
        WordButton(isNew ? tr("I have an account") : tr("Make an account")) { change(isNew: !isNew) }.disabled(isBusy)
        if isNew {
            EmptyView()
        } else if let code = core.signInCode {
            CodeCard(code: code)
        } else {
            VStack(spacing: 0) {
                WordButton(tr("Use a code instead")) { core.send(.requestCode) }.disabled(isBusy)
                Text("For accounts without a password, such as those made with Facebook or Apple.")
                    .lettering(14).foregroundStyle(theme.muted).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func label(_ text: String) -> some View { Text(text).lettering(14, .semibold).accessibilityHidden(true) }

    /// What went wrong, and the way on where there is one.
    @ViewBuilder private func failed(_ notice: CoreNotice) -> some View {
        let title = isNew ? tr("Your account couldn’t be made") : tr("You couldn’t be signed in"), text = notice.whyNotSignedIn(isOffline: core.isOffline)
        Message(icon: .info, title: title, text: text)
            .onAppear { AccessibilityNotification.Announcement("\(title). \(text)").post() }
        if notice.reason == .noAccount, !isNew {
            Button("Make an account") { change(isNew: true) }.buttonStyle(.theme(.tinted, fills: true))
        } else if notice.reason == .emailTaken, isNew {
            Button("Sign in instead") { change(isNew: false) }.buttonStyle(.theme(.tinted, fills: true))
        }
    }

    /// The address and the password stay.
    private func change(isNew: Bool) {
        core.drop(.signInFailed)
        problem = nil
        self.isNew = isNew
    }

    /// Something else stands in the field now, so what was said about it no longer counts.
    private func changed(_ about: SignInProblem) {
        if problem == about { problem = nil }
        core.drop(.signInFailed)
    }

    private func signIn() {
        guard !isBusy, !email.isEmpty, !password.isEmpty else { return }
        core.drop(.signInFailed)
        problem = SignInProblem.first(email: email, password: password, again: again, agrees: agrees, isNew: isNew)
        if let problem {
            field = switch problem {
            case .email: .email
            case .again: .again
            case .terms: nil
            }
            return AccessibilityNotification.Announcement(problem.text).post()
        }
        let address = email.trimmingCharacters(in: .whitespaces)
        core.send(isNew ? .signUp(email: address, password: password) : .signIn(email: address, password: password))
    }

    /// The same page as in the account's own web app.
    private static func newPassword(for email: String) -> URL? {
        let email = email.trimmingCharacters(in: .whitespaces), page = URL(string: "https://www.strem.io/reset-password/")
        return email.isEmpty ? page : page?.appending(path: email)
    }
}

/// What only a new account asks for.
private struct NewAccountFields: View {
    let password: String
    let problem: SignInProblem?
    let field: FocusState<SignInForm.Field?>.Binding
    @Binding var again: String
    @Binding var agrees: Bool
    let done: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.openURL) private var openURL

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            Text("Password again").lettering(14, .semibold).accessibilityHidden(true)
            SecureField("", text: $again)
                .textContentType(.newPassword).submitLabel(.done)
                .focused(field, equals: .again)
                .onSubmit(done)
                .accessibilityLabel("Password again")
                .boxed()
            if problem == .again { ProblemLine(problem: .again) }
            else if !again.isEmpty, !password.hasPrefix(again) {
                Text("The two passwords aren’t the same.").lettering(14).foregroundStyle(theme.muted)
            }
        }
        VStack(alignment: .leading, spacing: 0) {
            Toggle("I agree to Stremio’s terms and privacy policy", isOn: $agrees).toggleStyle(SwitchLook(inset: 0))
            if problem == .terms { ProblemLine(problem: .terms) }
            HStack(spacing: 20) {
                WordButton(tr("Terms"), size: 14) { openURL(URL(string: "https://www.stremio.com/tos")!) }
                WordButton(tr("Privacy policy"), size: 14) { openURL(URL(string: "https://www.stremio.com/privacy")!) }
            }
        }
    }
}

/// A code to approve on this device or another one.
private struct CodeCard: View {
    let code: SignInCode
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.openURL) private var openURL

    var body: some View {
        VStack(spacing: 12) {
            switch code.state {
            case .waiting, .loading, .empty:
                HStack(spacing: 10) {
                    ProgressView().controlSize(.small)
                    Text("Asking for a code").lettering(16)
                }
                .frame(minHeight: 44)
            case .failed:
                Text("No code came").lettering(16, .bold)
                Button("Try again") { core.send(.requestCode) }.buttonStyle(.theme(.tinted, fills: true))
            case .ready:
                Text(code.code ?? "").lettering(30, .bold).tracking(3).speechSpellsOutCharacters().textSelection(.enabled)
                    .accessibilityLabel(Text(tr("Code \(code.code ?? "")")).speechSpellsOutCharacters())
                if let link = code.link {
                    Button("Approve it in the browser") { openURL(link) }.buttonStyle(.theme(.tinted, fills: true))
                }
                Text("PPlay signs in by itself once the code is approved.")
                    .lettering(14).foregroundStyle(theme.muted).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .task(id: code.code) {
                        while !Task.isCancelled {
                            try? await Task.sleep(for: .seconds(3))
                            if !Task.isCancelled { core.send(.checkCode) }
                        }
                    }
            }
            WordButton(tr("Cancel")) { core.send(.cancelCode) }
        }
        .padding(14)
        .frame(maxWidth: .infinity)
        .background(theme.surface, in: .rect(cornerRadius: theme.stillCorner))
    }
}
