//! Asks the lists of skip times about one film or episode.

use std::pin::Pin;
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use pplay_base::exec::{Receiver, millis};
use pplay_base::net::{self, Ask, Cache};
use pplay_base::{TaskSlot, channel, sleep};
use serde_json::Value;

use super::{AnimeNumbers, FoundNumbers, SkipAnswer, SkipKind, SkipList, SkipMemory, SkipPart, SkipVote, VideoNumber};
use crate::anime::Site;
use crate::core::Url;
use crate::platform::Later;

/// What an address answers. Not finding anything is an answer too, so that is `None` without a second try.
pub type AskData = Rc<dyn Fn(Url) -> Later<Option<Vec<u8>>>>;

/// Asks the lists of skip times about one film or episode.
#[derive(Clone)]
pub struct SkipFinder {
    pub ask: AskData,
    /// One slow list must not hold up an opening that another already knows.
    pub patience: Duration,
}

impl Default for SkipFinder {
    fn default() -> SkipFinder {
        SkipFinder { ask: Rc::new(|address| Box::pin(SkipMemory::shared().ask(address, ask_network))), patience: Duration::from_millis(2500) }
    }
}

/// What is known so far, each time that a list has answered, and at the end once more. Letting go of it ends the asking.
pub struct FoundParts { found: Receiver<Vec<SkipPart>>, _work: TaskSlot }

impl FoundParts {
    /// `None` when nothing more will come.
    pub async fn next(&mut self) -> Option<Vec<SkipPart>> { self.found.next().await }
}

type Work<'a> = Pin<Box<dyn Future<Output = Step> + 'a>>;
enum Step { Answer(SkipAnswer), PatienceEnds }

/// The first of them that is ready, which then is gone from the list.
async fn next<T>(all: &mut Vec<Pin<Box<dyn Future<Output = T> + '_>>>) -> Option<T> {
    std::future::poll_fn(|context| {
        if all.is_empty() { return Poll::Ready(None) }
        for at in 0..all.len() {
            if let Poll::Ready(found) = all[at].as_mut().poll(context) { drop(all.swap_remove(at)); return Poll::Ready(Some(found)) }
        }
        Poll::Pending
    }).await
}

impl SkipFinder {
    pub fn parts(&self, video: VideoNumber, length: f64) -> FoundParts {
        let (finder, (tell, found), work) = (self.clone(), channel(), TaskSlot::new());
        work.start(async move { finder.find(&video, length, |parts| tell.send(parts)).await });
        FoundParts { found, _work: work }
    }

    /// So that it is on the device by the time the film plays, or for when there is no connection.
    pub async fn learn(&self, video: &VideoNumber) { self.find(video, 0.0, |_| {}).await }

    async fn find(&self, video: &VideoNumber, length: f64, tell: impl Fn(Vec<SkipPart>)) {
        let lists = SkipList::addresses(video, length);
        let mut waits = lists.len();
        let mut works: Vec<Work> = Vec::with_capacity(waits + 2);
        for (list, address) in lists { works.push(Box::pin(async move { Step::Answer(self.read(list, address, video, length).await) })) }
        if video.is_series && video.episode.unwrap_or(0) > 0 {
            waits += 1;
            works.push(Box::pin(async { Step::Answer(self.anime(video, length).await) }));
        }
        works.push(Box::pin(async { sleep(self.patience).await; Step::PatienceEnds }));

        let (mut found, mut has_no_opening, mut is_late) = (Vec::<SkipPart>::new(), false, false);
        while waits > 0 && let Some(step) = next(&mut works).await {
            match step {
                Step::PatienceEnds => {
                    is_late = true;
                    if found.is_empty() { continue }
                }
                Step::Answer(answer) => {
                    waits -= 1;
                    has_no_opening = has_no_opening || answer.has_no_opening;
                    let says_nothing = answer.parts.is_empty() && !answer.has_no_opening;
                    found.extend(answer.parts);
                    if says_nothing && waits > 0 { continue }
                }
            }
            // Someone checked that there is no opening. The least reliable list alone doesn't outweigh that.
            let is_wrong = has_no_opening && !found.iter().any(|part| part.kind == SkipKind::Opening && part.weight >= 0.89);
            let is_final = is_late || waits == 0;
            tell(if is_wrong {
                let others: Vec<SkipPart> = found.iter().filter(|part| part.kind != SkipKind::Opening).copied().collect();
                SkipVote::settled(&others, is_final)
            } else {
                SkipVote::settled(&found, is_final)
            });
        }
    }

    async fn read(&self, list: SkipList, address: Url, video: &VideoNumber, length: f64) -> SkipAnswer {
        list.read(json(&self.ask, address).await.as_ref(), video, length)
    }

    /// AniSkip knows anime best, by MyAnimeList's numbers. Those lists also say what it is called on IMDb.
    async fn anime(&self, video: &VideoNumber, length: f64) -> SkipAnswer {
        let ask = self.ask.clone();
        let numbers = AnimeNumbers { json: Rc::new(move |address| { let ask = ask.clone(); Box::pin(async move { json(&ask, address).await }) }) };
        let Some(known) = numbers.find(video).await else { return SkipAnswer::default() };
        let mut works: Vec<Pin<Box<dyn Future<Output = (bool, SkipAnswer)> + '_>>> = Vec::new();
        works.push(Box::pin(async { (true, self.ani_skip(&known, video, length).await) }));
        if let Some(title) = &known.imdb {
            for (list, address) in SkipList::addresses(title, length) {
                // TheIntroDB already knows it by its number on TMDB.
                if video.site == Site::Tmdb && list == SkipList::TheIntroDB { continue }
                works.push(Box::pin(async move { (false, self.read(list, address, title, length).await) }));
            }
        }
        let (mut answer, mut own) = (SkipAnswer::default(), SkipAnswer::default());
        while let Some((is_own, more)) = next(&mut works).await {
            if is_own { own = more; continue }
            answer.parts.extend(more.parts);
            answer.has_no_opening = answer.has_no_opening || more.has_no_opening;
        }
        answer.parts.extend(own.parts);
        answer
    }

    async fn ani_skip(&self, known: &FoundNumbers, video: &VideoNumber, length: f64) -> SkipAnswer {
        if known.anime <= 0 || known.episode <= 0 { return SkipAnswer::default() }
        let Some(address) = SkipList::ani_skip(known.anime, known.episode) else { return SkipAnswer::default() };
        self.read(SkipList::AniSkip, address, video, length).await
    }
}

async fn json(ask: &AskData, address: Url) -> Option<Value> { serde_json::from_slice(&ask(address).await?).ok() }

// MARK: The network

/// A server that is busy is asked once more. In the demo every request goes to its server, whose titles the lists don't know.
async fn ask_network(address: Url) -> Option<Vec<u8>> {
    for is_again in [false, true] {
        if is_again { millis(1200).await }
        let ask = Ask::get(address.clone()).timeout(Duration::from_secs(6)).total(Duration::from_secs(10)).cache(Cache::Ignore);
        let Ok(answer) = net::fetch(ask).await else { continue };
        if answer.status == 429 || answer.status >= 500 { continue }
        return if answer.is_ok() { Some(answer.body.into()) } else { None };
    }
    None
}
