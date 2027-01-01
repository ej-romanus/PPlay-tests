# How PPlay knows what goes with what

`App/Taste/` ships a small table with a place for some 12,500 films and series. Titles that the same people love lie close together. Home, "More like this", "What shall I watch?" and search compare places, on the device.

- **Films** lie where the ratings of [MovieLens](https://grouplens.org/datasets/movielens/) put them: 33.8 million ratings by 330,000 viewers, half by who likes what, half by what viewers say a film is like.
- **Series and newer films** aren't in there. `tags.json` describes 1,410 of them in the words of `vocab.txt`, and `clusters.txt` holds 110 collections that belong together. Both, and `judged.json` (how good a title is, 0 to 4), were written by Claude, from what it knows. A line on how well this works: for films that MovieLens knows too, `build.py` prints how close the words come to the real place.
- **Everything else** gets a place from its genres, country and decade, with `TasteGuess.json`.

## Making it anew

`make.sh` needs Python with numpy, scipy and polars, and a folder in `TASTE_DATA` with

- `ml/ml-latest/`, unpacked from https://files.grouplens.org/datasets/movielens/ml-latest.zip
- `raw/title.ratings.tsv.gz` from https://datasets.imdbws.com. It only settles which title is meant when several share a name. Nothing of it is shipped.
- `raw/manifest.json` and `raw/cinemeta.json.gz`: Cinemeta's manifest, and its lists as `{"movie|top|Action|0": [titles]}`, by type, list, genre or year, and page.

To add a series, write its words into `tags.json` under its IMDb number, or its name into a collection.

## Is it better?

`make.sh measure` takes viewers that the table has never seen, shows it a few films they liked, and counts how many of the 20 it then suggests are ones they liked too. Measured in December 2026:

| | from 1 film | from 10 films |
|---|---|---|
| Before, by genres, makers, cast and story | 9% | 11 to 14% |
| This table | 29% | 41 to 43% |

What made it worse and was taken out: mixing the old way in, guessing places from the words of a description, and counting the closest favourites double. What is in although the measure doesn't care for it: newer titles first, and a little chance each day. The measure only knows what people had already found by themselves.

"More like this" asks something else: what is alike, and not what the same people love. So `AlikeOrder` also counts shared genres, shared collections and the same story, and quality hardly counts there. Judged with lists of similar titles by hand for 17 films and series, that found a third more of them.

The measure knows nothing about series, because MovieLens hardly has any. Those rows were only read by eye.

## Conditions

MovieLens may be used and passed on, also changed, but not for anything that makes money, and it has to be named. `App/Taste/MovieLens ratings.txt` says so in the app too. If PPlay is ever sold, the table has to be made from something else first.
