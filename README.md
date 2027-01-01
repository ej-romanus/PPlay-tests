# Training a small network that enlarges drawings, on a graphics card

Everything here learns from made-up drawings only. No picture of a real film is in here, and none may be added.

## Set up
Python 3.10 to 3.13 in a folder of its own, then: torch with CUDA (the command from pytorch.org), numpy, scipy, opencv-python-headless, skia-python, imageio-ffmpeg. Unpack `svg.zip` here, so that `svg/av` and `svg/ic` lie beside the programs.

## 1. Drawings
    set OOF=.4& set TINT=.35& set SPIKES=1& set STREAKS=0& set J=8
    python make11.py 200000 200040 d1
    python pack.py d1
`make11.py FROM TO FOLDER` draws one scene for each number, stores it the way a stream is stored, and keeps 100 pieces of it. J is how many work at once. A number gives the same drawing every time, so take new ones for each folder. `pack.py` puts them into a few large files (about 130 KB a piece) and removes the small ones. Look at the first scenes: `y` is what the film shows, `Y` the answer (times 8, from 64 to 940).

## 2. Speed
    python tr13.py speed data=d1 mins=1.5 every=15 start=m4 LESSON
It prints steps a second. LESSON is:
    realw=.02 crisp=.85 gan=.0025 ganfrom=.1 steep=18 lr=6e-4 dark=0 calm=35 rim=9 fringe=.1 still=4.5 stillb=12 col=2 colg=6 mass=5 loose=2.4 tip=8 thin=1.3 faintw=.015 inv=50 two=.5 grey=1
DEV=cuda, mps or cpu picks the chip. It takes the graphics card by itself if torch finds it. Try b=16, 32 and 64 (pieces at once); pieces a second count, not steps.

## 3. Learning
    python tr13.py NAME data=d1:1+d2:1 mins=60 seed=1 start=m4 b=32 LESSON
Weights are written to n/NAME.pt once a minute. NAME.set (k=v ...) changes a number while it runs. A line "light nan" means it broke: stop it, take a smaller lr.

`wide.py m4 big0 128 7` makes a network of 128 filters and 7 more layers that begins like m4: to see what a large one could reach.

## Whose drawings
Vector drawings used beside the program's own (svg.zip), from npm: DiceBear lorelei, notionists, open-peeps (CC0 1.0), adventurer, micah, croodles, big-smile, personas, toon-head (CC BY 4.0), Noto emoji (Apache 2.0), Fluent emoji (MIT), game-icons (CC BY 3.0).

`tr14.py` is tr13.py with three more things to try: `teach=A+B` (larger networks, or several, whose own answer for the same piece counts too; `teachw` how much), `rep=1` (each layer learns as two smaller ones after each other and is saved as one, so the network stays as large as it was) and `opt=muon` with `mlr=.01` (steps that are even in all directions).

`tr15.py` is tr14.py with far fewer small steps for the processor, which kept the graphics card waiting: use it instead of tr13.py, it is called the same way.

`fetch.py drawings-1` loads the scenes that GitHub's machines drew (g0a to g12c, 40 scenes each, 0.7 GB each once unpacked), ready packed: data=g0a:1+g1a:1+...

`even=4` (tr15.py, 31 December, 20:55): grain as strong as in the answer, evenly over flat places. New for x1b.

## tr16.py: the same training, with the card busy all the time

`tr16.py` is called exactly like `tr15.py` (same options, NAME.set, weights and .critic files) and needs `step.py kernels.py pool.py tr15.py t2.py` beside it. It keeps the pieces on the card, records one whole step and repeats it with one call. It has been checked only on a processor so far: losses and gradients are the same as those of `tr15.py`. First run, with nothing else on the card: `python selftest.py data=DATA start=NAME sizes=64,96,128 sec=4`. Its last line is the finished call with the best size.
Good signs: `own kernels: as the slow way, apart by ...` and `recorded: a step is one call from now on`. If it says otherwise it goes on, only slower. After a CUDA error start it again with `own=0`, then `graph=0`.

`rsteep=0` (1 January 2027, step.py and kernels.py): real pictures with an answer are learned as they are, nothing pulls their edges steeper. With `realw=1` and pieces whose M marks only texture (paint, paper, leaves), the network stops turning texture into hard small lines. Such pieces come from your own pictures and never belong in here.
