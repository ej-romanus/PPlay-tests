// The torrent engine's C interface. Call these off the main thread.
#ifndef PPTORRENT_H
#define PPTORRENT_H

#include <stdint.h>

#ifndef __clang__
#define _Nonnull
#define _Nullable
#endif

#ifdef __cplusplus
extern "C" {
#endif

/// Starts the engine and returns its port on 127.0.0.1. While it is running,
/// returns the current port and ignores the configuration.
///
/// `configJSON` needs `cacheDir` (an absolute path) and `token` (at least 16
/// characters that are safe in a URL); README.md lists the rest. If it cannot
/// start, returns 0 and sets `*error` to a message to free with PPTorrentFree.
int32_t PPTorrentStart(const char *_Nonnull configJSON,
                       char *_Nullable *_Nullable error);

/// Ends every stream and connection. Finished pieces stay on disk. Safe to call
/// when the engine is not running.
void PPTorrentStop(void);

/// Changes `uploadBytesPerS` while the engine runs: how much others may get from
/// this device, or nothing below 0.
void PPTorrentSetUpload(int64_t bytesPerSecond);

/// Frees a message from PPTorrentStart.
void PPTorrentFree(char *_Nullable message);

#ifdef __cplusplus
}
#endif

#endif
