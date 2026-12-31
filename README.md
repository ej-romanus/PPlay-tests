# Training the network that enlarges films, on a graphics card

It makes brightness twice as large and gives every dot of a film a colour. It learns from single pictures of Netflix's open films (Cosmos Laundromat, Nocturne, Chimera, El Fuente, Sol Levante, Sparks, Meridian), which `get.py` fetches itself, and from drawings that `draw.py` makes. **No picture of a film is in here, and none may be added or passed on**: some of them are CC BY-NC-ND. Only weights (`n/*.pt`) go back.

Needs: Python with torch (CUDA), numpy, pillow, imageio-ffmpeg. `film.py` takes the card by itself.

## 1. Pieces (processor and internet, about 9 GB on the disk for f1+f2)
    python get.py nocturne+sol+sparks+clips+draw f1 4
    python pack.py f1
    python get.py chimera f2 4
    python pack.py f2
The last number is how many places are worked on at once. It can be stopped and started again, what is there stays. What pack.py has packed isn't fetched again, so a first part can be packed as f1 and the rest go on into f1b with the same command. f1: about 1,170 places and some 10 GB to load; f2: 169 places and 18 GB, only if the connection is quick. A few places that say "flat" are right (black pictures); errors on more than one in twenty are not. For a trial: `set FEW=4` first, then `python get.py nocturne+clips+draw try 2`.

## 2. Speed, a minute each
    python film.py v1 data=f1 start=B1 mins=1 b=16 every=20 lr=1e-5
    python film.py v2 data=f1 start=s1 mins=1 b=64 every=20 lr=1e-5
    python film.py v3 data=f1 start=s1 mins=1 b=128 every=20 lr=1e-5
    python film.py v4 data=f1 start=s1 mins=1 b=256 every=20 lr=1e-5
Pieces a second count. "waiting 0" means that the card waits for the disk: take T=10. Out of memory: half of b.

## 3. The large ones, which show what is possible at all
    python film.py L1 data=f1+f2 start=B1 mins=40 b=16 lr=1.5e-4
    python film.py K1 data=f1+f2 start=B2 mins=30 b=16 lr=1.5e-4
(only `data=f1` if there is no f2). Each minute it says how close it is to films it never learns from. That number has to rise. The best b from step 2; with twice the b take 1.4 times the lr.

## 4. The small one, taught by them
    python teach.py f1 L1 K1
    python teach.py f2 L1 K1
    python film.py s3 data=f1+f2 start=s1 mins=60 b=64 lr=4e-4 kt=.7 kl=.3
For s3 take the b with the most pieces a second: b=128 with lr=5.5e-4, b=256 with lr=7e-4.

Weights are in n/NAME.pt, written once a minute. "broken" means a smaller lr is needed.

## Whose work
ArtCNN's networks (MIT licence, Artoriuz), from which these started. n/B1 and n/B2 are its R8F64 and R8F64 Chroma, trained on; n/s1 is cut from its C4F16 and C4F32 Chroma.
