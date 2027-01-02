//! Sites whose ratings count.

use pplay_base::kept_enum;

kept_enum!(
    /// A site, or its audience, whose ratings a question or a list can go by.
    pub enum Rater {
        Imdb = "imdb", Metacritic = "metacritic", Tomatoes = "tomatoes", Audience = "audience", Letterboxd = "letterboxd", Trakt = "trakt", Tmdb = "tmdb",
        Ebert = "ebert", Anime = "anime",
        /// All of them in one number, as MDBList works it out.
        Together = "together",
    }
);

impl Rater {
    /// Names, which are the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Rater::Imdb => "IMDb",
            Rater::Metacritic => "Metacritic",
            Rater::Tomatoes => "Rotten Tomatoes",
            Rater::Audience => "Popcornmeter",
            Rater::Letterboxd => "Letterboxd",
            Rater::Trakt => "Trakt",
            Rater::Tmdb => "TMDB",
            Rater::Ebert => "RogerEbert.com",
            Rater::Anime => "MyAnimeList",
            Rater::Together => "MDBList",
        }
    }

    /// The highest that one can get there.
    pub fn top(self) -> f64 {
        match self {
            Rater::Imdb | Rater::Anime => 10.0,
            Rater::Letterboxd => 5.0,
            Rater::Ebert => 4.0,
            Rater::Metacritic | Rater::Tomatoes | Rater::Audience | Rater::Trakt | Rater::Tmdb | Rater::Together => 100.0,
        }
    }

    /// Written as people know it from there: "8.4", "97%", "4.2", "82".
    pub fn text(self, value: f64) -> String {
        match self {
            Rater::Imdb | Rater::Anime | Rater::Letterboxd | Rater::Ebert => format!("{value:.1}"),
            Rater::Tomatoes | Rater::Audience | Rater::Trakt | Rater::Tmdb => format!("{}%", value.round() as i64),
            Rater::Metacritic | Rater::Together => (value.round() as i64).to_string(),
        }
    }

    /// What MDBList calls it among a title's ratings.
    pub fn source(self) -> &'static str {
        match self {
            Rater::Imdb => "imdb",
            Rater::Metacritic => "metacritic",
            Rater::Tomatoes => "tomatoes",
            Rater::Audience => "popcorn",
            Rater::Letterboxd => "letterboxd",
            Rater::Trakt => "trakt",
            Rater::Tmdb => "tmdb",
            Rater::Ebert => "rogerebert",
            Rater::Anime => "myanimelist",
            Rater::Together => "score",
        }
    }

    /// The order MDBList can put everything it knows into. `None` where it can't.
    pub fn catalogue_order(self) -> Option<&'static str> {
        match self {
            Rater::Imdb => Some("imdbrating"),
            Rater::Metacritic => Some("metacritic"),
            Rater::Tomatoes => Some("rtomatoes"),
            Rater::Audience => Some("rtaudience"),
            Rater::Letterboxd => Some("letterrating"),
            Rater::Together => Some("score"),
            Rater::Trakt | Rater::Tmdb | Rater::Ebert | Rater::Anime => None,
        }
    }

    /// The order MDBList can put one list into. There "asc" brings the highest first.
    pub fn list_order(self) -> Option<&'static str> {
        match self {
            Rater::Ebert => Some("rogerebert"),
            Rater::Anime => Some("myanimelist"),
            _ => self.catalogue_order(),
        }
    }
}
