//! What is known about a title: how it is rated, what it is like, and what plays next.

mod alike;
mod callout;
mod data_limit;
mod episode_list;
mod more_like_this;
mod alike_library;
mod alike_order;
mod next_up;
mod open_scores;
mod opened_file;
mod opinion_line;
mod popular_lists;
mod ratings;
mod ratings_key;
mod ratings_view;
mod season_download;
mod shown_sources;
mod source_chooser;
mod source_facts;
mod source_row;
mod source_sheet;
mod source_taste;
mod source_text;
mod stray_files;
mod title_about;
mod title_download;
mod title_menu;
mod title_page;
mod title_parts;
mod title_sources;
mod title_words;
mod trailer;
mod whole_artwork;

pub use alike::{AlikeGenres, AlikeTitle};
pub use callout::{Callout, CalloutFacts, CalloutTitle, FindAbout, Prize};
pub use data_limit::{DataLimit, DearData};
pub use episode_list::{EpisodeAct, EpisodeLine, EpisodeList, EpisodeRow, EpisodeText, SeasonChange};
pub use more_like_this::MoreLikeThis;
pub use alike_library::AlikeLibrary;
pub use alike_order::AlikeOrder;
pub use next_up::NextUp;
pub use open_scores::OpenScores;
pub use opened_file::{OpenedFile, OpenedFiles};
pub use opinion_line::{Burst, OpinionLine};
pub use popular_lists::{PopularLists, PopularPage};
pub use ratings::{KeyAnswer, OpenScore, Rating, RatingSite, Ratings, RatingsLibrary};
pub use ratings_key::RatingsKey;
pub use ratings_view::{KeyStep, PageRatings, RatingsPage};
pub use season_download::SeasonOffer;
pub use shown_sources::{ShownSources, SourceOrder, SourcePart, SourceWish};
pub use source_chooser::{FrameFailures, FramePair, SourceChoice, SourceChooser, SourceList, SourceWords};
pub use source_facts::{Edition, FrameRange, Making, Picture, Quality, Reader, SourceFacts};
pub use source_row::SourceRow;
pub use source_sheet::{SheetAct, SheetLine, SheetNotice, SheetStart, SourceSheet};
pub use source_taste::{GivenUp, KeptSources, SlowSizes, SourceAim, SourceTaste};
pub use stray_files::{StrayFiles, WantedFile};
pub use title_about::{TitleAbout, TitleFact};
pub use title_download::{DownloadAnswer, DownloadQuestion, TitleDownload};
pub use title_menu::{BegunTitle, MenuAct, MenuLine, TitleMenu};
pub use title_page::{PageOffers, PageParts, PageWaits, TitlePage};
pub use title_parts::{ComingLine, ComingOffer, EndsLine, NoticeWords, PlayButton, SourceLine, SourceLineAct, SourceLinePlace, Synopsis, TitleAct, TitleAction,
    slow_words, watched_part};
pub use title_sources::{AsksForAdvice, AsksForSources, PageStand, SourceStep, SourcesReader, TitleSources};
pub use title_words::{EpisodePart, Season, TitleWords};
pub use trailer::{Trailer, TrailerFault, TrailerState, TrailerStep};
pub use whole_artwork::{Unroll, Unrolled, WholeArtwork};
pub(crate) use source_text::{Field, SourceText, first_letters};

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod alike_tests;
