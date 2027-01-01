#pragma once
// What the files of SMPVRemux share. Nothing else uses it.
#import "SMPVRemux.h"
#import "PPRemux.h"
#import "PictureWords.h"
#import "PPParts.h"
#import <CoreMedia/CoreMedia.h>
#import <VideoToolbox/VideoToolbox.h>
#include "Matroska.h"
#include "Mp4Lines.h"
#include "Mp4Probe.h"
#include "FilmSource.h"
#include "Redraw.h"
#include "DolbyConvert.h"
#include "DolbyStore.h"
#include "SoundConvert.h"
#include <arpa/inet.h>
#include <atomic>
#include <fcntl.h>
#include <map>
#include <memory>
#include <netinet/in.h>
#include <poll.h>
#include <set>
#include <sys/socket.h>
#include <unistd.h>
#include <zlib.h>
#include <CommonCrypto/CommonDigest.h>
#include "Places.h"
#import "SMPVRangeReader.h"

// One playlist entry, starting at a keyframe. The index leaves some out. A loose piece stands for a stretch without any. It starts
// at its time, but its pictures have to be read from the last keyframe before that, and mkv::fit hides those that come too early.
struct Piece { double start,length; mkv::Cue cue; bool loose; };

inline NSData *Wrapped(mkv::Bytes &&b) {
    if (b.empty()) return NSData.data;
    auto *owned=new mkv::Bytes(std::move(b));
    return [[NSData alloc] initWithBytesNoCopy:&(*owned)[0] length:owned->size() deallocator:^(void *,NSUInteger){ delete owned; }];
}

@interface SMPVPiece : NSObject {
@public
    // Parts to send in order: the picture with the chosen sound, then every sound on its own. More come until ended.
    std::vector<std::vector<NSData *>> lanes;
    BOOL ended, failed;
    BOOL blind;                      // the picture has made room for others
    NSArray<NSData *> *captions;     // WebVTT
    NSArray<NSData *> *quiet;        // the same with only what is said
    NSUInteger bytes;
    // Sound to convert waits here until the player asks for it. Usually only one track is.
    std::vector<std::vector<sound::Packet>> packets;
    std::vector<mkv::Bytes> sound;
    std::vector<NSData *> converted;
    std::vector<bool> joined;        // whether it follows on from the piece before
}
@end

// Everything in the subtitle tracks for one piece, pictures too.
@interface SMPVLines : NSObject {
@public
    std::vector<std::vector<sound::Packet>> packets;   // by track, in ticks
    std::vector<std::vector<int64_t>> durations;       // milliseconds, or -1
    mkv::Bytes data;
}
@end

// A version of an audio track with sound options. There are two of each kind, because the player holds on to what it
// has of the one it plays. A change goes into the other.
struct Slot {
    size_t source;                   // which of the file's own
    bool pair;                       // mixed down to stereo
    shape::Look look;
    double delay=0;
    size_t with=SIZE_MAX;            // the one whose options this always has. For receivers there is AAC beside each version
    bool fixed=false;                // stays what it is
    bool filled=false;
    unsigned turn=0;                 // which use of it this is
    uint64_t used=0;                 // the lowest was used longest ago
};

static const uint64_t kLargestPiece=240ull<<20, kLargestEnd=16u<<20, kLargestStill=8u<<20, kLargestRest=48u<<20;
static const NSUInteger kCacheBytes=64u<<20, kLineBytes=48u<<20, kWarmBytes=48u<<20;
static const double kLongestPiece=60, kLongestLoose=12;
static const double kInHand=25;              // seconds of film. AVPlayer keeps at least 30, so with less it is behind
static const uint64_t kLargestLook=48ull<<20;

// A subtitle file. Its lines are read when the first of them is wanted.
struct Offered {
    struct Line { double from,to; std::string text, quiet; };
    NSURL *file;
    std::string name, language;
    bool read=false;
    CFTimeInterval tried=-1e9;               // when it last didn't come
    std::vector<Line> lines;                 // as they are styled
    NSData *data;
    bool quiet=false;                        // the lines are only what is said
    bool spare=false;                        // its file is the one in `lent`
};

@interface SMPVRemux () {
    SMPVRangeReader *_reader;
    NSURL *_url;
    NSDictionary<NSString *,NSString *> *_headers;
    PPParts *_parts;                         // for what comes in parts
    std::unique_ptr<film::Source> _source;   // reads what isn't an MKV
    dispatch_queue_t _work;                  // inspection, then the index, then opening
    BOOL _inspected, _indexed;               // these five are only used on _work
    NSString *_problem;
    NSData *_cues, *_chapters;
    places::Start _recalled, _learned;         // what is remembered of the file from the last time, if it is the same, and what to remember
    BOOL _remembered;                        // that is done
    uint64_t _cuesAt, _chaptersAt, _media;   // the index, the chapters, and the first thing after the track list
    std::vector<mkv::Track> _sounds;         // every audio track, in file order
    uint64_t _moov;                          // an MP4's header
    double _start;
    uint64_t _segment, _end;                 // Matroska segment payload
    double _scale, _duration;                // nanoseconds per tick, seconds
    mkv::Track _video, _marks;               // the second as the file has it, for telling keyframes
    BOOL _drawsAgain;                        // the pictures have to be decoded and stored again. `_redraws` would be the property, which the app sets later
    std::shared_ptr<const film::Redraw> _redraw;
    std::atomic<double> _drew;               // when some of it was last stored again
    std::atomic<int> _voicing;               // how many pieces of sound are being converted right now
    // The end of the last pieces that were, from their last keyframe on. Guarded by _condition.
    std::map<size_t,std::shared_ptr<const std::vector<std::pair<mkv::Bytes,int64_t>>>> _ends;
    playback::Film _film;
    std::string _strip;                      // for the converter, with _nalLength
    unsigned _nalLength;
    std::vector<mkv::Track> _audio;          // playable tracks only, then their versions with sound options
    size_t _own;                             // how many of those are the file's own
    std::vector<mkv::Track> _shapes;         // how each of _sounds is stored again, or no entry if it can't be
    std::vector<Slot> _slots;                // from _audio[_own] on
    std::vector<unsigned> _wide;             // channels of the file's own once they are decoded, or 0
    // For a receiver: which of _audio stands at each place of the list of sounds. The first is the film as it is, and each group after it is for those
    // that know less. All have the same sounds in the same order.
    std::vector<std::vector<size_t>> _groups;
    BOOL _offersSlots;                       // what setSound:delay: chooses between is in the playlist
    // These four are guarded by _condition.
    shape::Look _look;
    double _late;
    uint64_t _uses;
    std::map<size_t,std::shared_ptr<const shape::Shaper>> _known;     // how loud each track was found to be
    BOOL _travels;                           // the chosen sound is stored with the picture
    std::vector<mkv::Track> _captions;       // what Apple's player can show: text, and pictures that can be read
    NSMutableDictionary<NSNumber *,PictureWords *> *_words;     // by place in _captions
    std::vector<int> _captionOptions;        // file order to _captions, or -1
    std::vector<Offered> _offered;           // subtitle files, after _captions
    int _chosen;                             // index into _audio, or -1
    std::vector<Piece> _pieces;
    std::atomic<uint64_t> _beyond;           // how much of the piece after it one needed at most, for pictures that lean on its keyframe
    std::vector<int64_t> _keys;              // the times in the index, in ticks, while the film opens
    // For finding loose pieces, guarded by _condition: where clusters are, by tick, and where to read a piece from, once that is known
    std::map<int64_t,uint64_t> _places;
    std::map<size_t,uint64_t> _edges;
    double _apart;                           // about how many seconds lie between keyframes. Most films have one every few seconds
    // What of the last loose piece belongs to the next, and where in the file that is. Guarded like that too, as is the third
    NSData *_rest;
    uint64_t _restAt;
    std::shared_ptr<const std::vector<std::pair<mkv::Bytes,int64_t>>> _still;    // the latest from a keyframe on, for a piece without pictures
    std::string _token, _master;
    uint16_t _port;
    std::atomic<bool> _closed;
    NSCondition *_condition;
    NSMutableDictionary<NSNumber *,SMPVPiece *> *_cache;
    NSMutableArray<NSNumber *> *_recent;
    std::map<size_t,int> _waiting;           // connections interested in each piece
    NSMutableDictionary<NSNumber *,SMPVPiece *> *_making;     // still arriving
    dispatch_queue_t _makers;
    NSMutableIndexSet *_clients;
    size_t _latest;                          // last piece the player asked for
    size_t _early;                           // the one that is fetched before it is asked for, see makeAhead:
    std::atomic<double> _answers;            // how long the server takes to answer for a piece, going by the last ones, or 0
    uint64_t _warmFrom, _warmTo;             // what was fetched ahead for the start, in the file
    std::map<std::pair<size_t,size_t>,std::shared_ptr<sound::Tail>> _tails;   // by track and piece
    std::map<std::pair<size_t,size_t>,int> _converting;
    std::set<std::pair<size_t,size_t>> _broken;                 // whose converting ended before it was done
    std::map<size_t,std::vector<int64_t>> _grids;               // by place in _audio: where its frames lie, in its own units. A film that was joined has several
    std::set<std::pair<size_t,size_t>> _heard;                  // what was listened to for voices
    std::unique_ptr<ear::Ear> _ear;                             // and with what, for which of the sounds
    NSInteger _earOf;
    std::mutex _hearing;
    std::vector<mkv::Track> _lines;          // every subtitle track, in file order
    NSMutableDictionary<NSNumber *,SMPVLines *> *_said;   // by piece
    std::map<std::pair<size_t,size_t>,lines::Reader> _read;     // of a track, before a piece
    SMPVLines *_ahead;                       // what is known of the whole film from the start
    std::map<size_t,std::vector<Offered::Line>> _aheadText;     // the same by place in _captions, as WebVTT
    uint64_t _attached;                      // where the fonts are, or 0
    mkv::Track _second;                      // Dolby Vision's second layer where it has a track of its own, or number 0
    std::shared_ptr<dolby::Store> _layer;    // that layer from either place, if somebody draws it
}
@property(atomic,readwrite) NSInteger dolbyProfile;
@property(atomic,readwrite) BOOL matroska, live, interrupted, convertsDolby, raised, canSimplify;
@property(atomic,readwrite,copy) NSArray<PPRemuxTrack *> *audioTracks, *subtitleTracks;
@property(atomic,readwrite,copy) NSString *codecs, *made;
@end

// What the files call of each other.
@interface SMPVRemux (Between)
// SMPVRemuxReading.mm
- (NSData *)element:(uint32_t)wanted at:(uint64_t)offset;
- (NSData *)element:(uint32_t)wanted at:(uint64_t)offset cut:(BOOL)cut;
- (void)listenForHeight;
- (NSString *)readTracks;
- (void)warm:(uint64_t)from count:(uint64_t)count;
- (NSString *)readIndex;
- (uint64_t)guess:(int64_t)tick after:(std::pair<int64_t,uint64_t> *)after before:(std::pair<int64_t,uint64_t> *)before;
- (BOOL)clusterBefore:(int64_t)tick into:(uint64_t &)found while:(BOOL (^)(void))wanted;
- (BOOL)isSimple;
- (NSString *)choosePicture;
- (NSString *)chooseAudio:(NSInteger)audioIndex;
- (void)offerLess:(const std::vector<size_t> &)kept;
// SMPVRemuxSound.mm
- (size_t)versionOf:(size_t)source;
- (unsigned)channelsOf:(size_t)source;
- (NSInteger)ownIndex:(NSInteger)index;
- (BOOL)soundTravels;
- (BOOL)copies:(size_t)track;
- (BOOL)sendSound:(size_t)track of:(size_t)index while:(BOOL (^)(void))wanted to:(BOOL (^)(NSData *))give;
// SMPVRemuxPieces.mm
- (NSData *)clusters:(size_t)index arrived:(void (^)(NSData *))arrived while:(BOOL (^)(void))wanted peeks:(BOOL)peeks;
- (BOOL)find:(size_t)index from:(uint64_t &)from size:(uint64_t &)size while:(BOOL (^)(void))wanted;
- (BOOL)pause:(BOOL (^)(void))wanted;
- (BOOL)with:(size_t)index picture:(BOOL)picture do:(BOOL (^)(SMPVPiece *))work;
- (BOOL)send:(size_t)lane of:(size_t)index while:(BOOL (^)(void))wanted to:(BOOL (^)(NSData *))give;
- (BOOL)holds:(NSInteger)track of:(size_t)index;
// SMPVRemuxWords.mm
- (NSData *)captionHead;
- (void)add:(const mkv::Track &)track line:(mkv::Bytes)line from:(double)start lasting:(double)length to:(mkv::Cues &)all quiet:(mkv::Cues &)quiet;
- (BOOL)sendCaptions:(size_t)track of:(size_t)index while:(BOOL (^)(void))wanted to:(BOOL (^)(NSData *))give;
- (void)prepareWords;
- (void)keep:(SMPVLines *)lines for:(size_t)index;
// SMPVRemuxServer.mm
- (void)writeMaster;
- (void)gatherLive;
- (NSString *)listen;
@end
