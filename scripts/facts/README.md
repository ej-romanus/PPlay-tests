# Facts about films and series

Three tables out of Wikidata (CC0), for questions like "the highest rated film on Metacritic" or "westerns that won an Oscar". Made on 31 December 2026.

    cd scripts/facts && python3 facts.py && python3 people.py && python3 names.py

`python3 ship.py` then writes the tables that the app has out of these three, and only those are kept in the repository.

This asks `qlever.dev`, a copy of Wikidata, for about 40 lists and keeps the answers in `build/facts`. Remove that folder to ask again. The server allows 30 seconds of work a minute and 10 minutes an hour, so the scripts sometimes wait. `titles.py` says which titles are in: those with a Metacritic score, and those that at least 21 (films) or 16 (series) Wikipedias write about.

The columns are separated by tabs, and an empty one means that Wikidata doesn't know.

- **`facts.tsv`**: IMDb number (without `tt` and zeros), `M` or `S`, English name, year, minutes (films), countries (two letters each, up to 3), genres (a letter each), who made it (up to 3), who is in it (up to 6, the most famous first), Oscars, `1` for Best Picture, Emmys (series), Metacritic, Rotten Tomatoes (percent), box office in million dollars, seasons, number of Wikipedias. People are the numbers of `people.tsv`, separated by spaces.
- **`people.tsv`**: number (Wikidata's without `Q`), name, picture on Wikimedia Commons, a few words, number of Wikipedias.
- **`names.tsv`**: IMDb number, and up to 8 names in the app's other languages, separated by `|`. A name that more than 3 titles share is left out.

Genres: A Action, V Adventure, N Animation, B Biography, C Comedy, K Crime, O Documentary, D Drama, F Family, Y Fantasy, I History, H Horror, M Music, Q Mystery, R Romance, S Sci-Fi, P Sport, T Thriller, W War, E Western.

What is weak: few series have a score, many have no creator, and their Emmys are incomplete. Who is most famous comes first, even with a small part.
