//! A page to itself, with the artwork of something Home shows.

use std::time::Duration;

use pplay_base::net::Url;
use pplay_base::{Bind, State, sleep};
use pplay_logic::account::SignInProblem;

use crate::prelude::*;

/// A page to itself, with the artwork of something Home shows.
pub struct SignInPage {
    /// Goes on without an account.
    pub leave: Act,
}

impl View for SignInPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, leave) = (cx.theme(), cx.measures(), self.leave.clone());
        // For someone who has no account yet.
        let is_new = cx.state(|| false);
        // Lines to read and boxes to fill in are no wider than on a phone.
        let width = measures.column().min(440.0);
        let form = vstack(17.0, els![SignInForm { is_new }.el(), word_button(tr!("Continue without an account"), 16.0, move || leave())]).width(width).pad_x(measures.margin());
        let page = vstack(17.0, els![welcome(&theme, &measures, width, is_new.get()), form]).align(H::Leading)
            .pad_bottom(34.0).width(measures.page()).min_height(measures.page_height());
        scroll(Axis::Down, page).no_bar().el().background(color(theme.background))
    }
}

/// Takes the height that the form leaves over. Its words lie on the artwork, whatever the size of the text.
fn welcome(theme: &Theme, measures: &Measures, width: f64, is_new: bool) -> El {
    let words = if is_new { tr!("Make a Stremio account to keep your add-ons, library and progress. It’s free.") }
        else { tr!("Sign in with your Stremio account to bring your add-ons, library and progress.") };
    let art = Artwork { anchor: unit(0.5, 0.1), ..Artwork::new(crate::home::shelf_artwork(), size(measures.page(), (measures.page_height() * 0.62).max(500.0)), ArtShape::Plain) };
    vstack(17.0, els![
        spacer(measures.top() + 60.0),
        logo(44.0, Tone::WHITE, Tone::WHITE.opacity(0.5)),
        text(words).lettering(17.0, Regular).line_spacing(2.0).fixed(false, true).flex(Flexible { max_w: Some(width), align: Align::LEADING, ..flexible() }),
    ]).align(H::Leading).fg(theme.hero_text).pad_x(measures.margin()).pad_bottom(if theme.is_light() { 17.0 } else { 0.0 })
        .fill_all(Align::BOTTOM_LEADING)
        .background(faded(&theme.hero_fade))
        .background_at(Align::TOP, art.el())
        .clipped()
}

/// Below the field that it is about.
fn problem_line(problem: SignInProblem) -> El {
    part(move |cx| {
        let theme = cx.theme();
        hstack(6.0, els![icon(Icon::Info, 15.0).fg(theme.ink), text(problem.words()).lettering(14.0, Regular).fg(theme.text)]).align(V::FirstBaseline).fixed(false, true)
            .says(Says { is_whole: true, ..Says::default() })
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Field { Email, Password, Again }

/// What the viewer has filled in. All of it is `Copy`, so that the parts of the form can share it.
#[derive(Clone, Copy)]
struct Form {
    is_new: State<bool>,
    email: State<String>, password: State<String>, again: State<String>,
    agrees: State<bool>,
    /// Of what was wrong when the viewer wanted to go on.
    problem: State<Option<SignInProblem>>,
    field: State<Option<Field>>,
}

impl Form {
    fn focus(self, field: Field) -> Bind<bool> {
        Bind::new(move || self.field.get() == Some(field), move |is| if is { self.field.set(Some(field)) } else if self.field.peek() == Some(field) { self.field.set(None) })
    }

    /// The address and the password stay.
    fn change(self, is_new: bool) {
        Core::shared().drop_notice(NoticeKind::SignInFailed);
        self.problem.set(None);
        self.is_new.set(is_new);
    }

    /// Something else stands in the field now, so what was said about it no longer counts.
    fn changed(self, about: SignInProblem) {
        if self.problem.peek() == Some(about) { self.problem.set(None) }
        Core::shared().drop_notice(NoticeKind::SignInFailed);
    }

    fn sign_in(self) {
        let core = Core::shared();
        let (email, password, is_new) = (self.email.peek(), self.password.peek(), self.is_new.peek());
        if core.account.peek().state == AccountState::SigningIn || email.is_empty() || password.is_empty() { return }
        core.drop_notice(NoticeKind::SignInFailed);
        let problem = SignInProblem::first(&email, &password, &self.again.peek(), self.agrees.peek(), is_new);
        self.problem.set(problem);
        if let Some(problem) = problem {
            self.field.set(match problem { SignInProblem::Email => Some(Field::Email), SignInProblem::Again => Some(Field::Again), SignInProblem::Terms => None });
            return announce(&problem.words());
        }
        let email = email.trim().to_owned();
        core.send(if is_new { CoreCommand::SignUp { email, password } } else { CoreCommand::SignIn { email, password } });
    }
}

struct SignInForm { is_new: State<bool> }

impl View for SignInForm {
    fn body(&self, cx: &mut Cx) -> El {
        let core = Core::shared();
        let theme = cx.theme();
        let form = Form {
            is_new: self.is_new, email: cx.state(String::new), password: cx.state(String::new), again: cx.state(String::new), agrees: cx.state(|| false),
            problem: cx.state(|| None), field: cx.state(|| None),
        };
        let (is_new, is_busy) = (self.is_new.get(), core.account.get().state == AccountState::SigningIn);
        let (email, password, problem) = (form.email.get(), form.password.get(), form.problem.get());
        let begin = move || if form.email.peek().is_empty() { if let Some(ended) = core.ended_email.peek() { form.email.set(ended) } };
        let first = vstack(7.0, els![
            label(tr!("Email")),
            text_field(form.email.bind(), "name@example.com").prompt_color(theme.muted.into()).tint(theme.accent.into()).on_submit(move || form.field.set(Some(Field::Password))).el()
                .focused(form.focus(Field::Email)).accessibility_label(tr!("Email")).boxed().name("email"),
            (problem == Some(SignInProblem::Email)).then(|| problem_line(SignInProblem::Email)),
        ]).align(H::Leading).on_appear(begin)
            .on_change(email.clone(), move |_, _| form.changed(SignInProblem::Email)).on_change(password.clone(), move |_, _| form.changed(SignInProblem::Again))
            .on_change(form.again.get(), move |_, _| form.changed(SignInProblem::Again)).on_change(form.agrees.get(), move |_, _| form.changed(SignInProblem::Terms));
        let forgot = (!is_new).then(|| new_password(&email)).flatten().map(|page| word_button(tr!("Forgot password?"), 14.0, move || open_url(&page)).pad_y(-13.0));
        let second = vstack(7.0, els![
            hstack(8.0, els![label(tr!("Password")), spacer(8.0), forgot]),
            text_field(form.password.bind(), "").secret().tint(theme.accent.into()).on_submit(move || if form.is_new.peek() { form.field.set(Some(Field::Again)) } else { form.sign_in() }).el()
                .focused(form.focus(Field::Password)).accessibility_label(tr!("Password")).boxed().name("password"),
        ]).align(H::Leading);
        let words = match (is_new, is_busy) {
            (true, true) => tr!("Making your account"), (true, false) => tr!("Make account"),
            (false, true) => tr!("Signing in"), (false, false) => tr!("Sign in"),
        };
        let go = ThemeButton::new(ButtonLook::Main).height(54.0).fills()
            .button(move || form.sign_in(), hstack(10.0, els![is_busy.then(|| spinner(16.0, theme.on_accent)), text(words)]))
            .disabled(is_busy || email.is_empty() || password.is_empty())
            .on_disappear(move || {
                form.password.set(String::new());
                form.again.set(String::new());
                core.drop_notice(NoticeKind::SignInFailed);
            }).name("sign in");
        vstack(17.0, els![
            first, second,
            is_new.then(|| new_account_fields(form, &password, problem, &theme)),
            go,
            core.notice(NoticeKind::SignInFailed).map(|notice| failed(form, &notice, is_new)),
            word_button(if is_new { tr!("I have an account") } else { tr!("Make an account") }, 16.0, move || form.change(!form.is_new.peek())).disabled(is_busy),
            (!is_new).then(|| match core.sign_in_code.get() {
                Some(code) => code_card(code, &theme),
                None => vstack(0.0, els![
                    word_button(tr!("Use a code instead"), 16.0, move || core.send(CoreCommand::RequestCode {})).disabled(is_busy),
                    text(tr!("For accounts without a password, such as those made with Facebook or Apple.")).lettering(14.0, Regular).fg(theme.muted).text_align(H::Center).fixed(false, true),
                ]),
            }),
        ])
    }
}

fn label(words: String) -> El { text(words).lettering(14.0, SemiBold).accessibility_hidden(true) }

/// What went wrong, and the way on where there is one.
fn failed(form: Form, notice: &CoreNotice, is_new: bool) -> El {
    let title = if is_new { tr!("Your account couldn’t be made") } else { tr!("You couldn’t be signed in") };
    let words = notice.why_not_signed_in(Core::shared().is_offline.get());
    let said = format!("{title}. {words}");
    vstack(17.0, els![
        message(Icon::Info, title, words).on_appear(move || announce(&said)),
        (notice.reason == Some(Reason::NoAccount) && !is_new).then(|| ThemeButton::new(ButtonLook::Tinted).fills().button(move || form.change(true), text(tr!("Make an account")))),
        (notice.reason == Some(Reason::EmailTaken) && is_new).then(|| ThemeButton::new(ButtonLook::Tinted).fills().button(move || form.change(false), text(tr!("Sign in instead")))),
    ])
}

/// The same page as in the account's own web app.
fn new_password(email: &str) -> Option<Url> {
    let mut page = Url::parse("https://www.strem.io/reset-password/").ok()?;
    let email = email.trim();
    if !email.is_empty() { page.path_segments_mut().ok()?.pop_if_empty().push(email); }
    Some(page)
}

/// What only a new account asks for.
fn new_account_fields(form: Form, password: &str, problem: Option<SignInProblem>, theme: &Theme) -> El {
    let again = form.again.get();
    let differs = !again.is_empty() && !password.starts_with(&again);
    vstack(17.0, els![
        vstack(7.0, els![
            label(tr!("Password again")),
            text_field(form.again.bind(), "").secret().tint(theme.accent.into()).on_submit(move || form.sign_in()).el().focused(form.focus(Field::Again)).accessibility_label(tr!("Password again")).boxed(),
            if problem == Some(SignInProblem::Again) { Some(problem_line(SignInProblem::Again)) }
                else { differs.then(|| text(tr!("The two passwords aren’t the same.")).lettering(14.0, Regular).fg(theme.muted)) },
        ]).align(H::Leading),
        vstack(0.0, els![
            switch_line_in(form.agrees.bind(), 0.0, 54.0, text(tr!("I agree to Stremio’s terms and privacy policy"))),
            (problem == Some(SignInProblem::Terms)).then(|| problem_line(SignInProblem::Terms)),
            hstack(20.0, els![
                word_button(tr!("Terms"), 14.0, || open_link("https://www.stremio.com/tos")),
                word_button(tr!("Privacy policy"), 14.0, || open_link("https://www.stremio.com/privacy")),
            ]),
        ]).align(H::Leading),
    ])
}

/// A code to approve on this device or another one.
fn code_card(code: SignInCode, theme: &Theme) -> El {
    let core = Core::shared();
    let inside = match code.state {
        LoadState::Failed => vstack(12.0, els![
            text(tr!("No code came")).lettering(16.0, Bold),
            ThemeButton::new(ButtonLook::Tinted).fills().button(move || core.send(CoreCommand::RequestCode {}), text(tr!("Try again"))),
        ]),
        LoadState::Ready => {
            let (words, link) = (code.code.clone().unwrap_or_default(), code.link.clone());
            // Said letter by letter.
            let spelled = words.chars().map(String::from).collect::<Vec<_>>().join(" ");
            vstack(12.0, els![
                text(words.clone()).lettering(30.0, Bold).tracking(3.0).accessibility_label(tr!("Code %@", spelled)),
                link.map(|link| ThemeButton::new(ButtonLook::Tinted).fills().button(move || open_url(&link), text(tr!("Approve it in the browser")))),
                text(tr!("PPlay signs in by itself once the code is approved.")).lettering(14.0, Regular).fg(theme.muted).text_align(H::Center).fixed(false, true)
                    .task_id(words, move || async move { loop { sleep(Duration::from_secs(3)).await; core.send(CoreCommand::CheckCode {}) } }),
            ])
        }
        _ => hstack(10.0, els![spinner(16.0, theme.text), text(tr!("Asking for a code")).lettering(16.0, Regular)]).min_height(44.0),
    };
    vstack(12.0, els![inside, word_button(tr!("Cancel"), 16.0, move || core.send(CoreCommand::CancelCode {}))])
        .padding(14.0).fill_width(H::Center).back(theme.surface, Shape::rounded(theme.still_corner))
}
