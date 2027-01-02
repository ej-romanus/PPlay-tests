// Stremio's open-source core, as PPlay sees it. Written by hand to match src/ffi.rs.
//
// The app sends commands and reads views, both as JSON. src/command.rs lists the commands and
// src/view.rs the views. Every function can be called from any thread, but `start`, `send`,
// `view`, `settle` and `stop` can take a while, so none of them belongs on the main thread.

#ifndef PPLAY_CORE_H
#define PPLAY_CORE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#if defined(__cplusplus)
extern "C" {
#endif

#pragma clang assume_nonnull begin

/// Lent for the length of a call: copy what has to last.
typedef struct {
    const uint8_t *_Nullable data;
    size_t length;
} pplay_core_text;

/// The caller's to keep. Give it back to `pplay_core_free`.
typedef struct {
    uint8_t *_Nullable data;
    size_t length;
} pplay_core_bytes;

typedef struct {
    pplay_core_text name;
    pplay_core_text value;
} pplay_core_header;

typedef struct {
    pplay_core_text method;
    pplay_core_text url;
    const pplay_core_header *headers;
    size_t header_count;
    pplay_core_text body;
} pplay_core_request;

/// Called from the core's own threads. Each must return at once and must not call back into
/// the core before it has.
typedef struct {
    /// Passed to every callback. Any thread may use it.
    void *_Nullable context;
    /// One bit for each view that may have changed, counted from the first in src/view.rs.
    void (*changed)(void *_Nullable context, uint32_t views);
    /// Something failed in the background. JSON, see src/notice.rs.
    void (*notice)(void *_Nullable context, pplay_core_text json);
    /// Send this request, then call `pplay_core_fetched` with the same number.
    void (*fetch)(void *_Nullable context, uint64_t number, const pplay_core_request *request);
} pplay_core_callbacks;

/// Reads what was saved in the folder and starts. Returns nothing, or why it couldn't. The files are
/// sealed with the key, which has 32 bytes, or stay open if it has none.
pplay_core_bytes pplay_core_start(const char *folder, pplay_core_text key, pplay_core_callbacks callbacks);

/// Runs one command. Returns nothing, or why it made no sense.
pplay_core_bytes pplay_core_send(pplay_core_text command);

/// One view, by its place in src/view.rs. `null` when there is nothing to show.
pplay_core_bytes pplay_core_view(uint32_t view);

/// Answers a request. With a problem, the status and the body are ignored.
void pplay_core_fetched(uint64_t number, uint16_t status, pplay_core_text body, pplay_core_text problem);

/// Waits until nothing is running or being saved. False if time ran out first.
bool pplay_core_settle(uint32_t milliseconds);

/// Settles, then lets go of everything. For tests.
void pplay_core_stop(void);

void pplay_core_free(pplay_core_bytes bytes);

#pragma clang assume_nonnull end

#if defined(__cplusplus)
}
#endif

#endif
