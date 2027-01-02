//! Finding titles by what people type: by name, by questions and by descriptions in everyday words.

mod answers;
mod asked_rows;
mod asking;
mod described_rows;
mod discover_page;
mod discover_shown;
mod discover_trail;
mod discovering;
mod facts;
mod known_names;
pub mod panel_search;
mod question;
mod question_lists;
mod recent_searches;
mod search_ideas;
mod search_name;
mod search_page;
mod search_results;
mod search_shown;
mod search_words;
mod spelling;
mod title_finder;
mod typed;
mod wish_lists;
mod wish_topic;
mod wish_words;
mod wished;

pub use answers::{Answer, Answers, Entry, Lack, Part};
pub use asked_rows::{AskedRows, LackSaid};
pub use asking::{AnswerWords, Asking, Wish};
pub use described_rows::{DescribeStrip, DescribedRows};
pub use discover_page::{DiscoverLack, DiscoverMenu, DiscoverPage};
pub use discover_shown::{GenrePicture, Standing};
pub use discover_trail::DiscoverTrail;
pub use facts::{Fact, FactTable};
pub use known_names::SearchNames;
pub use panel_search::{PanelSearch, SearchStep};
pub use question::{Meaning, Name, Question, QuestionOrder, Role};
pub use recent_searches::RecentSearches;
pub use search_ideas::{FoundIdeas, GenreGrid, SearchIdeas};
pub use search_name::{NameFit, NameMatch, SearchName};
pub use search_page::{Finders, SearchPage, SearchWish};
pub use search_results::{DescribedView, LackView, LackWords, SearchAsked, SearchEnd, SearchHead, SearchPlan, SearchResults};
pub use search_shown::{SearchGroup, SearchLack, SearchShown};
pub use search_words::SearchWords;
pub use spelling::{Spelling, Surprise};
pub use title_finder::{SearchFound, Shelf, TitleFinder, TitleFit};
pub use typed::Typed;
pub use wish_topic::WishTopic;
pub use wish_words::{Like, Said, WishWords};
pub use wished::{DescribedFinder, DescribedRow, Findings, Wished};

#[cfg(test)]
mod answers_tests;
#[cfg(test)]
mod question_tests;
#[cfg(test)]
mod results_tests;
#[cfg(test)]
mod shown_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod title_finder_tests;
#[cfg(test)]
mod wish_words_tests;
#[cfg(test)]
mod wished_tests;
