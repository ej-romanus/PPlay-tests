# The height in Dolby TrueHD

FFmpeg decodes the 7.1 in a TrueHD track and leaves out its Atmos part, which holds up to sixteen sounds and where each is in the room. This small library decodes those with [truehd](https://docs.rs/truehd) and places them on 7.1 speakers and four overhead.

- `src/lib.rs` has the calls the app makes, and moves each sound between the places the film gives.
- `src/stream.rs` gets the sounds and their places out of the track.
- `src/place.rs` decides which speakers play a sound. Dolby's own rules for this aren't public, so placement is close to theirs and not the same. A sound is as loud wherever it is. How the film wants to be mixed for smaller rooms is not followed.
- `src/film.rs` writes TrueHD with noise and moving sounds for the tests.

## Building

`scripts/libraries.sh` builds it from Xcode. It needs Rust with the targets `aarch64-apple-ios` and `aarch64-apple-ios-sim`:

```bash
cargo build --locked --release --target aarch64-apple-ios
```

This makes `libsmpvatmos.a`, which has no C in it and needs nothing beyond the system's own library. All of Rust's standard library is in there too, so only the five `_smpv_atmos_` calls should be visible outside it. Otherwise it may clash with another library written in Rust.

Don't build it with `panic=abort`: a mistake in the decoder would then end the app, so it refuses.

## Calling it

```c
void *smpv_atmos_open(void);
int smpv_atmos_feed(void *decoder, const uint8_t *packet, int size, const int32_t **samples);
int smpv_atmos_late(const void *decoder);
int smpv_atmos_rate(const void *decoder);
void smpv_atmos_close(void *decoder);
```

- `open` gives a decoder, or null.
- `feed` takes one packet of the track and gives how many samples each channel got. They are 24-bit numbers in the upper part of 32 bits, with the twelve channels taking turns: L R C LFE Ls Rs Lb Rb Ltf Rtf Ltr Rtr. This is the order of `kAudioChannelLayoutTag_Atmos_7_1_4`. `samples` belongs to the decoder and is good until the next call to `feed` or `close`.
- `feed` gives 0 while it waits: up to 128 packets for a place where a decoder can start, and then up to 240 packets for the first time the film says where the sounds are.
- `feed` gives -1 for a damaged packet, one larger than 256 KB, or a mistake in the decoder. It can be called again, and starts anew.
- `feed` gives -2 when there are no sounds with a place, or the rate isn't 48 kHz.
- `late` says how many of the samples just given belong before the start of the packet they came with. They are those from while it waited.
- `rate` is the sample rate, or 0 before the first sound.
- After a jump in the film, `close` the decoder and `open` another.

A decoder may move between threads, but only one may use it at a time. Different decoders have nothing in common. The thread needs 256 KB of stack, and any thread has that on iOS.

Nothing in here ends the app, and nothing goes back to 7.1 by itself. The app does that: at once after -2, and after 400 packets in a row without sound, which is a third of a second.

## Tests

`cargo test --release` runs them. With `ATMOS_SAMPLE` set to `truehd/atmos.thd` from FFmpeg's sample suite, they check a real film too. `cargo test --release -- cost --ignored --nocapture` measures the speed.
