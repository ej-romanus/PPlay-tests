# The height in DTS:X

A track with DTS:X is DTS-HD Master Audio in 7.1, with four more channels for the speakers overhead at the end of every packet. FFmpeg 9.1 knows that they are there and leaves them out. This library decodes them too, with FFmpeg's own DTS decoder and a change to it.

- `heights.patch` is that change, from [FFmpegBuild](https://github.com/superuser404notfound/FFmpegBuild). It gives the four beside the 7.1. FFmpeg itself has had a change like it since October 2026, without the films made for IMAX, so with a later FFmpeg it is worth a look whether the patch can go.
- `dtsx.c` has the calls the app makes. Films also put the height in the speakers below, for players without any. It takes that out again, and puts the speakers in Apple's order.
- `build.sh` gets FFmpeg, builds only its DTS decoder, and makes one file with nothing but the calls visible. mpv has an FFmpeg of its own, and the two may not mix.
- `tests/film.h` writes DTS:X with noise for the tests.

## What it can't do

- Sounds that move around the room, which some films have besides the four, stay in the 7.1, where the film put them for other players.
- How loud the height is in the speakers below goes by the kind of DTS:X, and the film doesn't say it. It is known for ordinary films and three kinds for IMAX (D0, D1 and D3). For D4 nobody has measured it, so that one plays as 7.1.

## Calling it

```c
smpv_dtsx *smpv_dtsx_open(int sure);
int smpv_dtsx_feed(smpv_dtsx *decoder, const uint8_t *packet, int size, const int32_t **samples);
int smpv_dtsx_rate(const smpv_dtsx *decoder);
void smpv_dtsx_close(smpv_dtsx *decoder);
```

- `open` gives a decoder, or null. `sure` says that the track is known to have height.
- `feed` takes one packet of the track and gives how many samples each channel got. They are 24-bit numbers in the upper part of 32 bits, with the twelve channels taking turns: L R C LFE Ls Rs Lb Rb Ltf Rtf Ltr Rtr. This is the order of `kAudioChannelLayoutTag_Atmos_7_1_4`. `samples` belongs to the decoder and is good until the next call to `feed` or `close`.
- `feed` gives -1 for a damaged packet or one larger than 256 KB. It can be called again.
- `feed` gives -2 when the rate isn't 48 kHz, or, unless it is `sure`, after eight packets without height. When it is `sure`, those play with silence overhead.
- The first two packets, about 20 ms, are silent. They are built on sound from before them, which a new decoder doesn't have.
- After a jump in the film, `close` the decoder and `open` another.

## Tests

`test.sh` builds it for this computer, on a Mac or on Linux, and runs the tests. With a DTS track by itself as argument it says how loud each speaker is.
