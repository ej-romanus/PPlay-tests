# How PPlay knows when a line is spoken

Two small networks work on the device, with nothing sent anywhere:

- **`App/Player/Tracks/Speech.bin`** is [Silero VAD 6.3](https://github.com/snakers4/silero-vad) (MIT). It hears, 31 times a second, how likely it is that somebody speaks, in any language. `Engine/Apple/SpeechNet.h` runs it, and `scripts/models/speech.py` makes the file.
- **`App/Player/Tracks/Lines.bin`** is PPlay's own, with 4,373 numbers. From how speech and loudness go it tells how much speaks for a line that is there, begins or ends at each moment. `App/Player/Tracks/LineNet.swift` runs it.

`Speech.fit` follows a file's lines through the film, for every place up to 90 seconds away and for the usual frame rates. It reckons with breaks that only the film has, and with the file belonging to another film. Then `Speech.beginning` puts each line where somebody begins to speak, within a second of where the file as a whole has it.

## How well it works

On 24 made-up films that it wasn't trained on, right and at least 99% sure after so many seconds of sound, against the way before it:

| Heard | 60 s | 90 s | 120 s | 180 s | 300 s |
|---|---|---|---|---|---|
| Before | 3% | 12% | 21% | 34% | 46% |
| Now | 21% | 54% | 75% | 96% | 100% |

- None of 1,008 files of other films were taken for right (at 95%).
- After a break that only the film has, it is sure again after 46 to 106 seconds.
- Lines that were 0.3 or 0.6 seconds off on their own are 0.02 off after they were put one by one (the middle one), and 1 to 2% are worse than before.
- Real films were only three, with little talk in two of them: Tears of Steel, Sintel and Meridian. Lines of Meridian's Danish file begin within 0.2 seconds of the professional English ones in 71% of cases, and in 48% before they were put one by one.

## Making it anew

Everything goes by the folder `/tmp/speech-lab`, and needs Python with numpy, scipy, jax, optax and onnxruntime, and FFmpeg.

- `fleurs/`: speech in six languages from [FLEURS](https://huggingface.co/datasets/google/fleurs) (CC BY 4.0), `/tmp/esc`: noises from [ESC-50](https://github.com/karolpiczak/ESC-50), and `films/`: the open films with their subtitles
- `/tmp/r_czech-anime-subtitles` and `/tmp/wwdc`: subtitle files of other films. Only their times are read, and nothing of them is shipped.

1. `syn.py 0` to `syn.py 159` make films of people talking over music and noises, with lines as translators time them. Films 0 to 23 are for checking, those from 100 on for training.
2. `train.py 5000` trains `net2.pkl`, and `pack.py` makes the app's file of it.
3. `check.py` writes `films.bin`. `check.swift`, compiled as `main.swift` with `LineNet.swift`, `Speech.swift` and `SubtitleFit.swift`, runs the app's own code on it (`run right 0 1 > r0.txt`, `run other 0 1 > o0.txt`), and `sum.py` counts.

Tried and dropped: more training with a higher rate (no better), and having the second network place single lines (worse than hearing where speech begins).
