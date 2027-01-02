//! The notices of the open-source software in the app, from the texts that are built into it.

use pplay_logic::settings::read_licences;

use crate::prelude::*;
use crate::shell::follow;

/// The notices of the open-source software in the app, from the texts that are built into it.
pub struct AcknowledgementsPage { pub go_back: Option<Act> }

impl View for AcknowledgementsPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, licences) = (cx.theme(), cx.state(Vec::<Licence>::new));
        let note = |words: String| {
            let (plain, links) = split_links(&words);
            let prose = text(plain).lettering(16.0, Regular).line_spacing(2.0).fg(theme.muted).fixed(false, true);
            if links.is_empty() { return prose.in_margins() }
            let buttons = custom(Wrap { gap: 16.0, line_gap: 0.0 }, links.into_iter().map(|(label, url)| {
                word_button(label, 14.0, move || open_link(&url))
            }).collect());
            vstack(2.0, els![prose, buttons]).align(H::Leading).in_margins()
        };
        let rows = licences.get().into_iter().enumerate().map(|(place, licence)| {
            let name = licence.name.clone();
            let step = SettingsStep::Licence(licence);
            group(els![(place > 0).then(rule), row_line(name).button(move || follow(step.clone()))]).id(place)
        }).collect::<Vec<El>>();
        let shape = Shape::rounded(theme.still_corner);
        let list = lazy_vstack(0.0, rows).align(H::Leading).back(theme.surface, shape.clone()).clip_shape(shape).in_margins();
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Acknowledgements"), els![
            note(tr!("PPlay runs on stremio-core, the open-source core of Stremio. Copyright © 2019 SmartCode OOD, under the MIT License. PPlay isn’t made or endorsed by Stremio.")),
            note(tr!("Some posters of series and pictures of episodes come from [TVmaze](https://www.tvmaze.com), under the licence [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).")),
            note(tr!("Who played in what, and which films belong together, comes from Wikidata. Pictures of actors come from [Wikimedia Commons](https://commons.wikimedia.org), by way of [Wikidata](https://www.wikidata.org). Each has its author and its licence there, under the actor’s name.")),
            note(tr!("Suggestions go by the ratings that viewers left on [MovieLens](https://movielens.org), from the University of Minnesota, which has nothing to do with PPlay. Your taste is worked out on this device.")),
            list,
        ]) }.el()
            .task(move || async move {
                if licences.peek_with(Vec::is_empty) { licences.set(blocking(read_licences).await) }
            })
    }
}

fn split_links(words: &str) -> (String, Vec<(String, String)>) {
    let (mut plain, mut links, mut rest) = (String::with_capacity(words.len()), Vec::new(), words);
    while let Some(open) = rest.find('[') {
        let Some(mid) = rest[open + 1..].find("](").map(|at| open + 1 + at) else { break };
        let Some(close) = rest[mid + 2..].find(')').map(|at| mid + 2 + at) else { break };
        plain.push_str(&rest[..open]);
        let (label, url) = (&rest[open + 1..mid], &rest[mid + 2..close]);
        plain.push_str(label);
        links.push((label.to_owned(), url.to_owned()));
        rest = &rest[close + 1..];
    }
    plain.push_str(rest);
    (plain, links)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_markdown_links_without_leaving_brackets() {
        let (plain, links) = split_links("From [TVmaze](https://www.tvmaze.com), under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).");
        assert_eq!(plain, "From TVmaze, under CC BY-SA 4.0.");
        assert_eq!(links, vec![
            ("TVmaze".to_owned(), "https://www.tvmaze.com".to_owned()),
            ("CC BY-SA 4.0".to_owned(), "https://creativecommons.org/licenses/by-sa/4.0/".to_owned()),
        ]);
    }
}
