#pragma once
// What the app may use of the FFmpeg and libass that come with mpv, for videos Apple's player shows.
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

// ---- Sound ----
// Decodes one Matroska sound track to whole samples, for formats Apple can't play.
typedef struct smpv_sound smpv_sound;
smpv_sound *smpv_sound_open(const char *codec,const uint8_t *priv,int size,int rate,int channels,int bits);
// Samples of all channels in FLAC's order, the value in the top bits. Returns how many there
// are for each channel, which can be none, or -1 if the packet is damaged.
int smpv_sound_decode(smpv_sound *s,const uint8_t *packet,int size,const int32_t **samples);
// Asks for this from the start, however the first packet looks. Otherwise the first one decides.
void smpv_sound_want(smpv_sound *s,int rate,int channels);
int smpv_sound_rate(const smpv_sound *s);      // 0 until something was decoded
int smpv_sound_channels(const smpv_sound *s);
int smpv_sound_bits(const smpv_sound *s);
void smpv_sound_close(smpv_sound *s);

// Lossless, one block at a time. Every block has the same number of samples.
typedef struct smpv_flac smpv_flac;
smpv_flac *smpv_flac_open(int rate,int channels,int bits,int block);
const uint8_t *smpv_flac_info(const smpv_flac *f);           // 34 bytes
int smpv_flac_encode(smpv_flac *f,const int32_t *samples,const uint8_t **data);
void smpv_flac_close(smpv_flac *f);

// AAC in stereo, which every receiver knows. Blocks of 1024 samples, in the same order and form as above, of one channel or two.
typedef struct smpv_aac smpv_aac;
smpv_aac *smpv_aac_open(int rate,int channels);
int smpv_aac_setup(const smpv_aac *a,const uint8_t **data);  // what MP4 stores of it
// at says where the block starts, and then where what comes out does, which is two blocks earlier. 0 while there is nothing yet.
int smpv_aac_encode(smpv_aac *a,const int32_t *samples,int64_t *at,const uint8_t **data);
void smpv_aac_close(smpv_aac *a);

// ---- Subtitles ----
// One track. Styled text, plain text or pictures. Not safe to use from two threads at once.
typedef struct smpv_subs smpv_subs;
typedef struct smpv_look {
    const char *font;
    double font_size,scale,spacing,border,shadow,blur;
    uint32_t color,border_color,back_color;    // 0xRRGGBBAA
    int bold,italic;
    int border_style;                          // libass: 1 outline, 3 a box for each line, 4 one box
    int align_x,align_y;                       // -1, 0 or 1, from the top left
    int margin_x,margin_y,pos;                 // pos goes from 0 at the top to 100
    int covered;                               // what lies over the lower edge, in hundredths, for styled text
    double side;                               // how far right of the middle, as a part of the picture's width. Not for pictures
    // Anywhere on the screen, instead of pos and side. The middle of the lines is at x, and y says how the room is shared out that
    // they leave: 0 is at the top, 1 at the bottom. All of these are parts of the screen. Near a side they break into more lines.
    int free;
    double x,y,roof,floor;                     // they stay between roof and floor. A floor of 0 is the lower edge
    double wide;                               // how wide they may be, whatever breaks they bring themselves. 0 leaves both to them
    int part;                                  // 0 alone, 1 above a second language, 2 that one
    double other;                              // how large the other of the two is next to this one
    int override;                              // for styled text: 0 no, 1 lightly, 2 size only, 3 always, 4 only what people say
    int margins;                               // may use the black bars
    int fix_timing,gray;
    int bt709;                                 // the video is ordinary HD, see corrected()
    double gain;                               // 1 is the screen's ordinary white
} smpv_look;
// Part of the screen, in pixels of the size given to smpv_subs_frame. Colours are BGRA, already
// multiplied by their opacity. When drawn, w and h can differ from the picture's own size.
typedef struct smpv_rect { double x,y,w,h; int width,height,stride; const uint8_t *data; } smpv_rect;

enum { SMPV_STYLED=0, SMPV_PLAIN=1, SMPV_PICTURES=2 };
// plain: 1 throws a styled track's own look away. With 2, plain lines only have what is said, without sounds and names.
smpv_subs *smpv_subs_open(const char *codec,const uint8_t *priv,int size,int plain,const char *fonts,const char *family);
// A whole subtitle file of any kind.
smpv_subs *smpv_subs_file(const uint8_t *data,int64_t size,const char *name,int plain,const char *fonts,const char *family);
int smpv_subs_kind(const smpv_subs *s);
// Takes out of a line what is only for those who can't hear it, as plain does with 2. Breaks are \N and tags stand in {}. Returns whether anything is left.
int smpv_only_said(char *text);
// Gives every line there is, as the text of an ASS event, in milliseconds. A length of 0 or less isn't known.
void smpv_subs_each(const smpv_subs *s,void *to,void (*give)(void *to,const char *text,int64_t start,int64_t length));
void smpv_subs_font(smpv_subs *s,const char *name,const uint8_t *data,int size);
void smpv_subs_look(smpv_subs *s,const smpv_look *look);
// The screen, the bars around the picture, and the size the video is stored at.
void smpv_subs_frame(smpv_subs *s,int w,int h,int top,int bottom,int left,int right,int video_w,int video_h);
// Milliseconds. A negative duration means until the next one.
void smpv_subs_add(smpv_subs *s,const uint8_t *data,int size,int64_t start,int64_t duration);
// For a plain track whose lines come from mpv: all there is to show, one after another, as styled text.
void smpv_subs_say(smpv_subs *s,const char *lines);
// Forgets every line, not the look.
void smpv_subs_clear(smpv_subs *s);
// Returns -1 if nothing changed since the last call, or how many rectangles to show now.
int smpv_subs_draw(smpv_subs *s,int64_t now,smpv_rect *rects,int most);
void smpv_subs_close(smpv_subs *s);

#ifdef __cplusplus
}
#endif
