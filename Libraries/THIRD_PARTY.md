# Third-party software in PPlay's own libraries

## libPPTorrent.a

The Go standard library (BSD-3-Clause) and the modules in `Libraries/Torrents/LICENSES.txt`, all unchanged, each with its version and licence. `Libraries/Torrents/go.sum` pins what each one holds, and `Libraries/Torrents/licenses.sh` writes the list again after a change.

Some are under the MPL-2.0, which asks that whoever gets the app can also get their source. The list says where that is. Should one of them ever be changed, the changed files have to be published too.

## libPPlayAtmos.a

See `Libraries/Atmos/CREDITS.txt`.

## libPPlayDTSX.a

The DTS decoder of FFmpeg (LGPL 2.1 or later), changed by `Libraries/DTSX/heights.patch`. `Libraries/DTSX/CREDITS.txt` says whose it is, and `Libraries/DTSX/build.sh` pins the version and builds it again.

## libPPlayCore.a

stremio-core (MIT) and the crates in `Libraries/Core/LICENSES.txt`, all unchanged, each with its version and licence. `Libraries/Core/Cargo.lock` pins what each one holds, and `Libraries/Core/licenses.sh` writes the list again after a change.
