//! The answer to a question.

use crate::home::{RankedPoster, blank_strip, home_section};
use crate::lists::{KeyLine, list_menu};
use crate::prelude::*;
use crate::search::Opened;
use crate::title::HasTitleMenu;
use pplay_logic::lists::Rater;
use pplay_logic::search::{Answer, AnswerWords, AskedRows as Said, Asking, Entry, Part, Question, QuestionOrder};

/// The answer to a question: the first one large, and the others beside each other with their numbers.
pub struct AskedRows {
    pub asking: Rc<Asking>,
    /// Another site than the one in the question.
    pub rater: Bind<Option<Rater>>,
    pub on_open: Opened,
}

impl View for AskedRows {
    fn body(&self, cx: &mut Cx) -> El {
        let (measures, asking) = (cx.measures(), &self.asking);
        let Some(question) = asking.question.get() else { return empty() };
        let (answer, is_looking) = (asking.answer.get().map(Rc::new), asking.is_looking.get());
        let head = Said::has_head(&question, answer.as_deref()).then(|| vstack(12.0, els![
            (question.order == QuestionOrder::Rating).then(|| self.raters(&question)),
            answer.as_ref().and_then(|answer| answer.lack.clone()).map(|lack| {
                let said = Said::lack(lack);
                match said.button { Some(button) => KeyLine { text: said.text, button }.el(), None => remark(said.text) }
            }),
        ]).align(H::Leading));
        let rows = match &answer {
            Some(answer) => for_each(0..answer.parts.len(), |at| answer.parts[*at].r#type, |at| {
                AnswerRow { answer: answer.clone(), at, on_open: self.on_open.clone() }.el().opacity(if is_looking { 0.6 } else { 1.0 })
            }),
            None => for_each(question.types(), |one| one.to_string(), |one| {
                home_section(AnswerWords::heading(&question, None), blank_strip(measures.top_poster(), false)).note(Some(AnswerWords::about(&question, &one, None).into())).el()
            }),
        };
        vstack(measures.row_gap(), els![head, rows]).align(H::Leading)
    }
}

impl AskedRows {
    fn raters(&self, question: &Question) -> El {
        let rater = self.rater.clone();
        list_menu(tr!("Rated by"), self.asking.raters(), |rater| rater.name().to_owned(), question.rater.unwrap_or(Rater::Imdb), move |new| rater.set(Some(new))).in_margins()
    }
}

struct AnswerRow { answer: Rc<Answer>, at: usize, on_open: Opened }

impl AnswerRow {
    fn part(&self) -> &Part { &self.answer.parts[self.at] }

    fn opens(&self, poster: &Poster) -> impl Fn() + 'static + use<> { let (open, name) = (self.on_open.clone(), poster.name.clone()); move || open(&name) }

    fn spoken(&self, number: usize, entry: &Entry) -> Says {
        Says { label: Some(AnswerWords::spoken(number, entry, self.part().rater).into()), role: Some(Role::Button), is_whole: true, ..Says::default() }
    }

    fn first(&self, cx: &mut Cx, entry: &Entry) -> El {
        let (theme, measures, poster) = (cx.theme(), cx.measures(), &entry.poster);
        let (size, title) = (measures.top_poster(), TitleRef::from(poster));
        let words = vstack(6.0, els![
            text(poster.name.as_str()).title_lettering_for(if measures.kind() == MeasuresKind::Phone { 28.0 } else { 36.0 }, &poster.name).fg(theme.text).line_limit(4).minimum_scale_factor(0.7),
            entry.value.clone().map(|value| AnswerValue { value, rater: self.part().rater, size: 20.0 }),
            Said::facts(poster).map(|facts| text(facts).lettering(15.0, Regular).fg(theme.muted).line_limit(2)),
        ]).align(H::Leading).text_align(H::Leading).flex(Flexible { max_w: Some(420.0), align: Align::LEADING, ..flexible() });
        let parts = els![PosterView::new(Some(title.clone())).size(size), words];
        let label = if cx.text_size().is_accessibility() { vstack(12.0, parts).align(H::Leading) } else { hstack(18.0, parts) };
        let pictured = title.clone();
        title_card(title, move || TitlePicture::new(pictured.clone(), size).el(), label).preview(Some(poster.clone())).on_open(self.opens(poster)).el()
            .says(self.spoken(1, entry)).title_menu(poster)
    }

    fn others(&self, cx: &mut Cx) -> El {
        let (size, part) = (cx.measures().ranked_poster(), self.part());
        strip(for_each(part.entries.iter().enumerate().skip(1), |(_, entry)| entry.poster.key(), |(place, entry)| {
            let (poster, title) = (&entry.poster, TitleRef::from(&entry.poster));
            let value = entry.value.clone().or_else(|| poster.release.clone()).unwrap_or_else(|| " ".into());
            let label = vstack(7.0, els![
                RankedPoster { number: place as i64 + 1, poster: poster.clone() },
                AnswerValue { value, rater: part.rater, size: 15.0 }.el().width_at(size.w, H::Leading),
            ]).align(H::Trailing);
            let pictured = title.clone();
            title_card(title, move || TitlePicture::new(pictured.clone(), size).el(), label).preview(Some(poster.clone())).on_open(self.opens(poster)).el()
                .says(self.spoken(place + 1, entry)).title_menu(poster)
        }))
            // Another answer begins at its left end again.
            .id(part.entries.first().map(|entry| entry.poster.key()))
    }
}

impl View for AnswerRow {
    fn body(&self, cx: &mut Cx) -> El {
        let (question, part) = (&self.answer.question, self.part());
        let content = vstack(18.0, els![
            part.entries.first().map(|first| self.first(cx, first).in_margins()),
            (part.entries.len() > 1).then(|| self.others(cx)),
        ]).align(H::Leading);
        home_section(AnswerWords::heading(question, part.rater), content).note(Some(AnswerWords::about(question, part.r#type, self.answer.person.as_deref()).into())).el()
    }
}

/// "97%" with the site's own mark, or a length, a year and so on.
struct AnswerValue { value: String, rater: Option<Rater>, size: f64 }

impl View for AnswerValue {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size) = (cx.theme(), self.size);
        let high = if self.rater == Some(Rater::Letterboxd) { size * 0.7 } else { size };
        hstack(6.0, els![
            text(self.value.as_str()).lettering(size, Bold).fg(theme.text),
            match (Said::mark(self.rater, &self.value), self.rater) {
                (Some(mark), _) => Some(named_icon(mark, high * 4.0, high)),
                (None, Some(rater)) => Some(text(rater.name()).lettering(size * 0.85, SemiBold).fg(theme.muted)),
                _ => None,
            },
        ]).line_limit(1).minimum_scale_factor(0.7)
    }
}
