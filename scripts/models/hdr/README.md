# How bright a scene is in HDR

"Like HDR releases" draws every ordinary film with one curve (`SMPVLift`). "AI scene brightness" adds a very small model on top: from how bright a picture is, how colourful, and how much of it is bright it guesses whether that scene was made brighter or darker than the curve, by at most one stop. It is four numbers (`SceneWeights.h`), worked out on the graphics chip together with what is measured anyway, and steady for as long as a scene lasts.

The idea, the shader and `collect.py` come from a version that EJ had made with Codex. The curve and the weights were learned again here from ten times as many pictures.

## What it reaches

Average ΔE ITP to the real HDR version, held at 1,000 nits. 1 is what an eye can just see. Each film by a model that never saw it, all films alike.

| | 36 scenes of 5 films | 4 whole films |
| --- | ---: | ---: |
| Until December 2026 | 29.4 | 18.3 |
| Codex | 28.0 | |
| The new curve | 27.3 | 16.4 |
| The new curve and the scenes | 26.6 | 16.8 |
| The right brightness for every picture | 14.0 | |
| The right curve for every picture | 10.1 | |

The curve was chosen with all five films in view, so its own figures are a little too good (learned without the film: about 27.7 and 17.2). The 36 scenes were picked by Netflix because they are hard. The scenes help there and in Cosmos Laundromat, and cost a little in calm films, so both ways stay a choice.

Tried and no better on films they hadn't seen: 23 figures or a histogram with 24 hidden units (three films much better, the anime far worse), figures compared with the rest of the film, pretrained picture features, brightest value of a scene. An ordinary picture doesn't show how bright its HDR version was: the brighter a scene is there, the more it is pressed down here.

## Learning it again

```sh
python3 -m pip install numpy scipy av opencv-python-headless
python3 collect.py "$scratch/scenes" --count 24     # the 36 scenes, a few minutes
python3 films.py "$scratch/films"                   # the whole films, about 4 GB
python3 train.py "$scratch/scenes" "$scratch/films"
```

`frames/Take HDR frames.command` takes tiny pictures from two copies of a film on a Mac, for films one owns or may use. Add them with `--local`. Pictures never go into the repository.

## Whose films

[Netflix Open Content](https://opencontent.netflix.com/): Sol Levante (with Production I.G), Meridian, Nocturne and Sparks © Netflix, Cosmos Laundromat © Blender Foundation. That page says CC BY 4.0, but the README of its test material lists Sparks, Meridian and Sol Levante as CC BY-NC-ND 4.0. So ask before anything learned from them is published. Only four numbers and a curve are in the app, no pictures.
