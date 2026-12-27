# "Like HDR releases"

An ordinary film is shown the way its HDR version would most likely have been made (`HDRRecipe.swift`, drawn by `SMPVLift`). A title whose two versions were compared gets a recipe of its own, and a few others that of their studio. Of the rest, anime gets one recipe, and everything else, drawn or filmed, another. They depend only on the tone of a dot, and leave the colours alone.

Found on 27 December 2026 in 39 films that are sold in both ways, 80 pictures of each. Average ΔE ITP to the real HDR version, held at 1,000 nits. 1 is what an eye can just see. The figures are for the whole picture, and in brackets for even areas only: in pictures this small, dots on edges are mixed from two tones, which adds about 1.

| | 9 anime films | 14 filmed | 16 drawn elsewhere |
| --- | ---: | ---: | ---: |
| Now, without a recipe of its own | 9.5 | 8.2 | 14.9 |
| With a recipe of its own | 3.7 | 5.3 | 7.0 |

The 30 that aren't anime are at 11.8 (10.8) together, or 6.2 (5.1) with recipes of their own, and at 23.7 (23.1) as the ordinary picture with white at 100 nits and gamma 2.4. For anime nothing is learned but the choice of a standard. For the others the curve was learned from the first 16, and the 14 that came later are its test (16.5): eleven of those are drawn, and most went their own way. Learned again from all 30 it stays where it was (11.77 instead of 11.79), and a curve for drawn films alone is no better (15.0).

A recipe of its own is six figures, learned from half of a film's pictures and scored on the other half. That is about the best that one curve for a whole film can do: with the right brightness for each picture as well it would be one or two points less, and 4.4 instead of 13.7 in one film whose scenes were made in two ways. The app has these in `HDRRecipes.json`, by the title's number at IMDb. The list stays out of the public copy.

It only matters where someone plays the ordinary copy of a film that is also sold in HDR. A film that never was has no real version to come close to.

**A studio's recipe.** Three films that one studio made since 2024 share a curve: scored with what the other two say, they are at 10.3 on average instead of 22.3. Older films of that studio don't fit it. So two of its films that nobody compared borrow from these (`"like"` in the list). No other studio of which there are several films is of one mind so far.

## Four recipes

Most of the films follow one of these closely, picture after picture:

1. **The film recipe**, a fixed curve: 1.5 to 2 times as bright up to the middle tones, white at 450 nits. Twelve of the thirty others are at 2 to 7, six of them at 3 to 5 before the curve had been learned from any of them. Also one anime film, at 3.1 instead of 34. It looks like the usual way of making an ordinary version from an HDR one, backwards.
2. **The ordinary picture at 100 nits with gamma 2.2.** Six anime films, at 3 to 7 (2.3 to 6.7).
3. **The same with gamma 2.4.** Two anime films, at 2 and 6 (1.1 and 4.8), and three of the others, at 8 to 9 instead of 19 to 28.
4. **The ordinary picture twice as bright**, with white at 203 nits and gamma 2.4. That is what the ITU (BT.2408) says ordinary pictures should get in HDR programmes. Four of the others, at 5, 6, 8 and 11 instead of 11, 11, 9 and 13. Only recipes of single titles make use of it so far.

Which one a film got can't be seen in its ordinary version, so anime gets the second, which most have, and all others the first. The remaining eleven follow none of the four closely.

## Tried and left out

- **Holding back** pictures that are white all over, and white words on black, so that they don't dazzle. Real releases don't: white pictures are at 410 to 460 nits there, where the curve puts them, and credits are at least as bright as it makes them. Without it such pictures in one film went from 10.4 to 3.1.
- **A guess for each scene.** "AI scene brightness", begun by EJ with Codex, was a model of four numbers that set it from how bright and colourful a picture is. Learned again from these films it came no closer (7.69 instead of 7.64, and 9.84 instead of 9.79 in anime). So that choice is gone, and who had it gets "Like HDR releases".
- **Seeing it in the ordinary version.** 16 figures of its pictures (brightness, contrast, blacks, whites, colour) are nearly alike in two anime films by one director that got different recipes. A small network that looks at the pictures and finds its own variables was no better than the two fixed recipes on films it hadn't seen, with 20 films (7.8 instead of 7.9), with 25, and with 39 (11.3, as the recipes), also when it was told the year. With more freedom it came closer to the films it knew (7.7 to 6.9) and not to the others: these are too few to learn that from.
- **Stronger colours.** The colours of the recipes are within 5% of the real ones at nearly every tone.
- **The five open films by Netflix** that the first curve came from (Sol Levante, Cosmos Laundromat, Meridian, Sparks, Nocturne). They were made to show HDR off, scene by scene, and are far brighter than what is sold. How they were read is in this folder's history (`collect.py`, `films.py`, `train.py`).

Not known: how it looks on a real screen. Which films they are is not written here, because the tests' copy of this code is public.

## Learning it again

"HDR training frames" in PPlay and `frames/Take HDR frames.command` take tiny pictures from two copies of a film, for films one owns or may use. Those pictures never go into the repository.

```sh
python3 -m pip install numpy scipy
python3 releases.py "$anime" "$others"     # two folders of them: the figures for all titles
python3 releases.py titles "$films" ../../../App/Player/Look/HDRRecipes.json     # a recipe for each title in the list
```
