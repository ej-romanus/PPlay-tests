// The playlists, and the server that only this device reaches.
#import "SMPVRemuxParts.h"
#include <mutex>
#include <strings.h>

@implementation SMPVRemux (Server)

static std::string quoted(std::string s) {
    s.erase(std::remove_if(s.begin(),s.end(),[](unsigned char c){ return c=='"' || c<32; }),s.end());
    return "\""+s+"\"";
}

// What playlists want languages to be called: as short as it goes. MKVs use three letters, and for some languages those of libraries, which nothing else
// knows. Nothing for one that isn't known.
static std::string spoken(const mkv::Track &t) {
    static const std::map<std::string,std::string> known={{"afr","af"},{"alb","sq"},{"amh","am"},{"ara","ar"},{"arm","hy"},{"aze","az"},{"baq","eu"},{"bel","be"},{"ben","bn"},
        {"bos","bs"},{"bul","bg"},{"bur","my"},{"cat","ca"},{"ces","cs"},{"chi","zh"},{"cym","cy"},{"cze","cs"},{"dan","da"},{"deu","de"},{"dut","nl"},{"ell","el"},{"eng","en"},
        {"est","et"},{"eus","eu"},{"fas","fa"},{"fin","fi"},{"fra","fr"},{"fre","fr"},{"geo","ka"},{"ger","de"},{"gle","ga"},{"glg","gl"},{"gre","el"},{"guj","gu"},{"heb","he"},
        {"hin","hi"},{"hrv","hr"},{"hun","hu"},{"hye","hy"},{"ice","is"},{"ind","id"},{"isl","is"},{"ita","it"},{"jpn","ja"},{"kan","kn"},{"kat","ka"},{"kaz","kk"},{"khm","km"},
        {"kor","ko"},{"kur","ku"},{"lao","lo"},{"lat","la"},{"lav","lv"},{"lit","lt"},{"mac","mk"},{"mal","ml"},{"mar","mr"},{"may","ms"},{"mkd","mk"},{"mon","mn"},{"msa","ms"},
        {"mya","my"},{"nep","ne"},{"nld","nl"},{"nno","nn"},{"nob","nb"},{"nor","no"},{"pan","pa"},{"per","fa"},{"pol","pl"},{"por","pt"},{"pob","pt-BR"},{"ron","ro"},{"rum","ro"},
        {"rus","ru"},{"sin","si"},{"slk","sk"},{"slo","sk"},{"slv","sl"},{"som","so"},{"spa","es"},{"sqi","sq"},{"srp","sr"},{"swa","sw"},{"swe","sv"},{"tam","ta"},{"tel","te"},
        {"tgl","tl"},{"tha","th"},{"tur","tr"},{"ukr","uk"},{"urd","ur"},{"uzb","uz"},{"vie","vi"},{"wel","cy"},{"zho","zh"},{"zul","zu"}};
    std::string all=t.tag.empty() ? t.language : t.tag;
    std::replace(all.begin(),all.end(),'_','-');
    const size_t cut=std::min(all.find('-'),all.size());
    std::string first=all.substr(0,cut);
    std::transform(first.begin(),first.end(),first.begin(),[](unsigned char c) { return (char)tolower(c); });
    if (const auto found=known.find(first);found!=known.end()) first=found->second;
    const auto plain=[](unsigned char c) { return isalnum(c) || c=='-'; };
    if (first.size()<2 || first.size()>5 || !std::all_of(first.begin(),first.end(),[](unsigned char c) { return isalpha(c) || c=='-'; }) || !std::all_of(all.begin(),all.end(),plain)) return "";
    for (const char *none : {"und","mis","mul","zxx","qaa"}) if (first==none) return "";
    return first+all.substr(cut);
}
// What the people call it who speak it, or its English name.
static std::string calledThere(const std::string &tag) {
    NSString *code=@(tag.c_str());
    for (NSString *place in @[code,@"en"]) {
        NSString *name=[[NSLocale localeWithLocaleIdentifier:place] displayNameForKey:NSLocaleIdentifier value:code];
        if (name.length && ![name isEqualToString:code]) return [[name substringToIndex:1].uppercaseString stringByAppendingString:[name substringFromIndex:1]].UTF8String;
    }
    return tag;
}

// How many bits a second it takes, at most and on average, without the sound.
- (std::pair<uint64_t,uint64_t>)pace {
    if (_redraw) return {(uint64_t)(_redraw->megabits*1.5e6),(uint64_t)(_redraw->megabits*1e6)};
    const double fps=_video.defaultDuration ? 1e9/_video.defaultDuration : 24;
    // Nobody knows it of a stream.
    if (self.live || _end<=_segment) { const double usual=MIN(MAX(_video.width*(double)_video.height*fps*.15,2e6),40e6); return {(uint64_t)(usual*2),(uint64_t)usual}; }
    const double mean=(_end-_segment)*8/_duration;
    double most=_source ? mean*2 : mean;
    for (size_t i=0;!_source && i+1<_pieces.size();i++) if (const Piece &here=_pieces[i], &next=_pieces[i+1]; !here.loose && !next.loose && here.length>=1 && next.cue.cluster>here.cue.cluster)
        most=MAX(most,(next.cue.cluster-here.cue.cluster)*8/here.length);
    return {(uint64_t)MAX(most,100000),(uint64_t)MAX(mean,100000)};
}

// The list for a receiver, which knows nothing of this app and refuses what it has never heard of. So each group of sounds has a line of its own that only
// names what is in there.
- (void)writeListAbroad {
    auto unique=[](std::string label,std::set<std::string> &used) {
        label.erase(std::remove_if(label.begin(),label.end(),[](unsigned char c) { return c=='"' || c<32; }),label.end());
        if (![NSString stringWithUTF8String:label.c_str()]) label="Track";
        std::string name=label;
        for (int i=2;!used.insert(name).second;i++) name=label+" "+std::to_string(i);
        return name;
    };
    std::string m="#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n";
    if (!self.live && _start>2 && _start<_duration-2) m+="#EXT-X-START:TIME-OFFSET="+std::to_string(_start)+",PRECISE=YES\n";
    // Without names nothing says what a group is for, so there is only one.
    const size_t groups=_audio.empty() ? 0 : self.unnamed ? 1 : _groups.size();
    std::vector<std::string> codecs(MAX(groups,1));
    for (size_t g=0;g<groups;g++) {
        std::set<std::string> used;
        for (size_t i=0;i<_groups[g].size();i++) {
            const size_t at=_groups[g][i];
            const mkv::Track &own=_audio[i], &out=_audio[at];
            const std::string tag=spoken(own);
            m+="#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"sound"+std::to_string(g)+"\",NAME="+quoted(unique(own.name.empty() ? tag.empty() ? "Audio" : calledThere(tag) : own.name,used))+
                (tag.empty() ? "" : ",LANGUAGE="+quoted(tag))+",CHANNELS="+quoted(out.channelLabel)+",AUTOSELECT="+(i<_own || (int)i==_chosen ? "YES" : "NO")+
                ",DEFAULT="+((int)i==_chosen ? "YES" : "NO")+",URI=\"a"+std::to_string(at)+".m3u8\"\n";
            if ((","+codecs[g]+",").find(","+out.codecString+",")==std::string::npos) codecs[g]+=(codecs[g].empty() ? "" : ",")+out.codecString;
        }
    }
    size_t captions=0;
    if (self.receiver==1) {
        std::set<std::string> used;
        auto offer=[&](const mkv::Track &t) {
            const std::string tag=spoken(t), language=tag.empty() ? "" : calledThere(tag);
            m+="#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME="+quoted(unique(language.empty() ? t.name.empty() ? "Subtitles" : t.name : t.name.empty() ? language : language+", "+t.name,used))+
                (tag.empty() ? "" : ",LANGUAGE="+quoted(tag))+(t.forced ? ",AUTOSELECT=YES,DEFAULT=NO,FORCED=YES" : ",AUTOSELECT=NO,DEFAULT=NO,FORCED=NO")+
                ",URI=\"s"+std::to_string(captions++)+".m3u8\"\n";
        };
        for (auto &t : _captions) offer(t);
        for (auto &file : _offered) { mkv::Track t; t.name=file.name; t.language=file.language; offer(t); }
    }
    const int profile=_video.dolbyProfile(), base=_video.dolbyBase();
    const auto *setup=(const uint8_t *)_video.priv.data();
    const bool usual=_video.codec=="V_MPEGH/ISO/HEVC" && profile!=5 && _video.priv.size()>=23 && ((setup[1]&31)==1 || (setup[1]&31)==2) && setup[12]<=153;
    const std::string picture=usual && (_drawsAgain || self.receiver>1) ? mkv::plainHEVC(_video) : _video.codecString;
    // The first list can also end up in this device, with only its sound elsewhere. There the true rate would make it collect for seconds more before it starts,
    // and as all its lines say the same, nobody chooses by that. The others go by what is true.
    const uint64_t low=MAX(100000,(uint64_t)((_end-_segment)*8/_duration)/20);
    const auto pace=self.receiver==1 ? std::pair<uint64_t,uint64_t>{low*2,low} : [self pace];
    const uint64_t sound=self.receiver==1 || _audio.empty() ? 0 : 300000;
    std::string lines;
    for (size_t g=0;g<MAX(groups,1);g++) {
        std::string about="BANDWIDTH="+std::to_string(pace.first+sound)+",AVERAGE-BANDWIDTH="+std::to_string(pace.second+sound);
        if (groups>1) about+=",SCORE="+std::to_string(groups-g)+".0";
        if (!self.unnamed) about+=",CODECS="+quoted(picture+(codecs[g].empty() ? "" : ",")+codecs[g]);
        if (!self.unnamed && profile==8 && (base==1 || base==4)) {
            char s[40]; snprintf(s,sizeof s,"dvh1.08.%02d/%s",_video.dolbyLevel(),base==1 ? "db1p" : "db4h");
            about+=",SUPPLEMENTAL-CODECS="+quoted(s);
        }
        if (profile==5 || base==1 || _video.transfer==16) about+=",VIDEO-RANGE=PQ";
        else if (base==4 || _video.transfer==18) about+=",VIDEO-RANGE=HLG";
        if (!self.unnamed) about+=",RESOLUTION="+std::to_string(_video.width)+"x"+std::to_string(_video.height);
        if (!self.unnamed && _video.defaultDuration>1000000) { char s[24]; snprintf(s,sizeof s,",FRAME-RATE=%.3f",1e9/_video.defaultDuration); about+=s; }
        if (groups) about+=",AUDIO=\"sound"+std::to_string(g)+"\"";
        about+=",CLOSED-CAPTIONS=NONE";
        if (captions) about+=",SUBTITLES=\"subs\"";
        m+="#EXT-X-STREAM-INF:"+about+"\nv.m3u8\n";
        lines+=(g ? " or " : "")+about;
    }
    std::string all=picture;
    for (auto &each : codecs) if (!each.empty()) all+=","+each;
    self.codecs=@(all.c_str());
    self.made=[NSString stringWithFormat:@"%s%s as %s, for a receiver (%ld), %s",_marks.codec.c_str(),_marks.interlaced ? " interlaced" : "",_video.codecString.c_str(),(long)self.receiver,lines.c_str()];
    _master=m;
}

- (void)writeMaster {
    if (self.receiver) return [self writeListAbroad];
    NSMutableArray<NSString *> *audioLabels=[NSMutableArray array], *subtitleLabels=[NSMutableArray array];
    auto unique=[](std::string label,NSMutableArray<NSString *> *used) {
        NSString *base=@(label.c_str()) ?: @"Track", *name=base;
        for (int i=2;[used containsObject:name];i++) name=[NSString stringWithFormat:@"%@ %d",base,i];
        [used addObject:name];
        return std::string(name.UTF8String);
    };
    std::string m="#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n", codecs=_drawsAgain ? mkv::plainHEVC(_video) : _video.codecString;
    // Open at the resume point instead of loading the beginning first.
    if (!self.live && _start>2 && _start<_duration-2) m+="#EXT-X-START:TIME-OFFSET="+std::to_string(_start)+",PRECISE=YES\n";
    for (size_t i=0;i<_audio.size();i++) {
        const auto &t=_audio[i];
        std::string label=t.name.empty() ? (t.language=="und" ? "Audio" : t.language) : t.name;
        // Names must be unique within a group.
        label=unique(label,audioLabels);
        m+="#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"audio\",NAME="+quoted(label)+",LANGUAGE="+quoted(t.language)+
            ",CHANNELS="+quoted(t.channelLabel)+",AUTOSELECT="+(i<_own || (int)i==_chosen ? "YES" : "NO")+",DEFAULT="+((int)i==_chosen ? "YES" : "NO");
        // One that travels with the video has no address of its own.
        if ((int)i!=_chosen || !_travels) m+=",URI=\"a"+std::to_string(i)+".m3u8\"";
        m+="\n";
        if (codecs.find(t.codecString)==std::string::npos) codecs+=","+t.codecString;
    }
    size_t captions=0;
    auto offer=[&](const std::string &name,const std::string &spoken) {
        std::string language=spoken=="und" ? "Subtitles" : spoken;
        std::string label=unique(name.empty() ? language : language+", "+name,subtitleLabels);
        m+="#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME="+quoted(label)+",LANGUAGE="+quoted(spoken)+
            ",AUTOSELECT=NO,DEFAULT=NO,FORCED=NO,URI=\"s"+std::to_string(captions++)+".m3u8\"\n";
    };
    for (auto &t : _captions) offer(t.name,t.language);
    for (auto &file : _offered) offer(file.name,file.language);
    // There is only one version to choose, so this decides nothing except how much AVPlayer collects
    // before it starts. By the film's real rate it would take seconds more.
    const uint64_t rate=MAX(100000,(uint64_t)((_end-_segment)*8/_duration)/20);
    std::string about="BANDWIDTH="+std::to_string(rate*2)+",AVERAGE-BANDWIDTH="+std::to_string(rate);
    // Without this, the size and the rate, AVPlayer looks at the film itself. That takes longer, but it can't refuse the film for
    // what it is told.
    if (!self.unnamed) about+=",CODECS="+quoted(codecs);
    int profile=_video.dolbyProfile(), base=_video.dolbyBase(), level=_video.dolbyLevel();
    if (!self.unnamed && profile==8 && (base==1 || base==4)) {
        char s[40]; snprintf(s,sizeof s,"dvh1.08.%02d/%s",level,base==1 ? "db1p" : "db4h");
        about+=",SUPPLEMENTAL-CODECS="+quoted(s);
    }
    if (profile==5 || base==1 || _video.transfer==16) about+=",VIDEO-RANGE=PQ";
    else if (base==4 || _video.transfer==18) about+=",VIDEO-RANGE=HLG";
    if (!self.unnamed) about+=",RESOLUTION="+std::to_string(_video.width)+"x"+std::to_string(_video.height);
    if (!self.unnamed && _video.defaultDuration>1000000) { char s[24]; snprintf(s,sizeof s,",FRAME-RATE=%.3f",1e9/_video.defaultDuration); about+=s; }
    if (!_audio.empty()) about+=",AUDIO=\"audio\"";
    about+=",CLOSED-CAPTIONS=NONE";     // otherwise AVPlayer offers an empty CC track
    if (captions) about+=",SUBTITLES=\"subs\"";
    m+="#EXT-X-STREAM-INF:"+about+"\nv.m3u8\n";
    self.codecs=@(codecs.c_str());
    self.made=@((_marks.codec+(_marks.interlaced ? " interlaced" : "")+" as "+_video.codecString+", "+about).c_str());
    _master=m;
}

// A receiver gets two pieces of a live stream as one, of four seconds: some hang when they are shorter. Its list only has whole ones.
static const size_t kPair=2, kFirstPairs=3;
- (BOOL)pairs { return self.live && self.receiver; }
// It starts with three of them, which take a while to come in.
- (void)gatherLive {
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    while (!_closed && CFAbsoluteTimeGetCurrent()-began<20) {
        const film::Source::There there=_source->there();
        if (there.ended || there.to>=(there.from+kPair-1)/kPair*kPair+kPair*kFirstPairs) return;
        [NSThread sleepForTimeInterval:.05];
    }
}
- (std::string)livePairs:(const std::string &)prefix {
    const double length=_pieces[0].length;
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    film::Source::There there=_source->there();
    size_t from=0, to=0;
    while (true) {
        from=(there.from+kPair-1)/kPair*kPair;
        // What is left over at the end goes out by itself.
        to=there.ended ? there.to : there.to/kPair*kPair;
        if (to>=from+kPair || there.ended || _closed || CFAbsoluteTimeGetCurrent()-began>8) break;
        [NSThread sleepForTimeInterval:.05];
        there=_source->there();
    }
    char line[96];
    std::string s="#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:"+std::to_string((int)ceil(length*kPair))+"\n#EXT-X-MEDIA-SEQUENCE:"+std::to_string(from/kPair)+"\n#EXT-X-INDEPENDENT-SEGMENTS\n";
    if (prefix[0]!='s') s+="#EXT-X-MAP:URI=\""+prefix+".mp4\"\n";
    for (size_t i=from;i<to;i+=kPair) {
        snprintf(line,sizeof line,"#EXTINF:%.5f,\n%s_%zu.%s\n",length*(double)MIN(kPair,to-i),prefix.c_str(),i,prefix[0]=='s' ? "vtt" : "m4s");
        s+=line;
    }
    if (there.ended) s+="#EXT-X-ENDLIST\n";
    return s;
}

// Grows while the stream goes on. AVPlayer asks for it again every few seconds.
- (std::string)livePlaylist:(const std::string &)prefix {
    if ([self pairs]) return [self livePairs:prefix];
    const double length=_pieces[0].length;
    // It wants to have three times this many seconds before it starts.
    const int most=(int)ceil(length);
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    film::Source::There there=_source->there();
    while (there.to-there.from<4 && !there.ended && !_closed && CFAbsoluteTimeGetCurrent()-began<8) {
        [NSThread sleepForTimeInterval:.05];
        there=_source->there();
    }
    char line[96];
    std::string s="#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:"+std::to_string(most)+"\n#EXT-X-MEDIA-SEQUENCE:"+std::to_string(there.from)+"\n#EXT-X-INDEPENDENT-SEGMENTS\n";
    if (prefix[0]!='s') s+="#EXT-X-MAP:URI=\""+prefix+".mp4\"\n";
    for (size_t i=there.from;i<there.to;i++) {
        snprintf(line,sizeof line,"#EXTINF:%.5f,\n%s_%zu.%s\n",length,prefix.c_str(),i,prefix[0]=='s' ? "vtt" : "m4s");
        s+=line;
    }
    // One that broke off is opened again by the app, once everything that came has played.
    if (there.ended) s+="#EXT-X-ENDLIST\n";
    return s;
}

- (std::string)playlist:(const std::string &)prefix {
    if (self.live) return [self livePlaylist:prefix];
    double longest=1;
    for (auto &p : _pieces) longest=MAX(longest,p.length);
    std::string s="#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:"+std::to_string((int)ceil(longest))+
        "\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n";
    if (prefix[0]!='s') s+="#EXT-X-MAP:URI=\""+prefix+".mp4\"\n";
    char line[96];
    // As long as its pictures are shown. Rounded where a piece starts, or a thousand small differences would add up.
    auto starts=[&](size_t i) {
        const double at=_pieces[i].start;
        return round((_video.grid.each>0 ? _video.grid.time(_video.grid.place(at*1e9))/1e9 : at)*1e5)/1e5;
    };
    for (size_t i=0;i<_pieces.size();i++) {
        const double length=_video.grid.each>0 ? MAX(.001,(i+1<_pieces.size() ? starts(i+1) : _duration)-starts(i)) : _pieces[i].length;
        snprintf(line,sizeof line,"#EXTINF:%.5f,\n%s_%zu.%s\n",length,prefix.c_str(),i,prefix[0]=='s' ? "vtt" : "m4s");
        s+=line;
    }
    return s+"#EXT-X-ENDLIST\n";
}

#pragma mark - Loopback server

- (int)bindSocket {
    int fd=socket(AF_INET,SOCK_STREAM,0), yes=1;
    if (fd<0) return -1;
    setsockopt(fd,SOL_SOCKET,SO_REUSEADDR,&yes,sizeof yes);
    sockaddr_in a{};
    a.sin_len=sizeof a; a.sin_family=AF_INET; a.sin_port=htons(_port); a.sin_addr.s_addr=htonl(INADDR_LOOPBACK);
    socklen_t n=sizeof a;
    if (bind(fd,(sockaddr *)&a,n) || ::listen(fd,16) || getsockname(fd,(sockaddr *)&a,&n)) { close(fd); return -1; }
    _port=ntohs(a.sin_port);
    return fd;
}

- (NSString *)listen {
    // Other apps can reach loopback. An unguessable path keeps the stream private.
    _token=NSUUID.UUID.UUIDString.UTF8String;
    int fd=[self bindSocket];
    if (fd<0) return @"Local playback could not start";
    // Only this thread closes the listener, so its number is never reused underneath it.
    __weak SMPVRemux *weak=self;
    NSThread *thread=[[NSThread alloc] initWithBlock:^{
        int listener=fd;
        while (true) @autoreleasepool {
            pollfd ready{listener,POLLIN,0};
            int events=listener<0 ? 0 : poll(&ready,1,500);
            SMPVRemux *owner=weak;
            if (!owner || owner->_closed) { if (listener>=0) close(listener); return; }
            if (!events && listener>=0) continue;
            int client=listener<0 ? -1 : accept(listener,NULL,NULL);
            if (client>=0) {
                int yes=1;
                setsockopt(client,SOL_SOCKET,SO_NOSIGPIPE,&yes,sizeof yes);
                timeval idle{60,0};
                setsockopt(client,SOL_SOCKET,SO_RCVTIMEO,&idle,sizeof idle);
                // A television that is paused can leave the rest of a piece lying for long.
                if (owner.receiver) idle.tv_sec=600;
                setsockopt(client,SOL_SOCKET,SO_SNDTIMEO,&idle,sizeof idle);
                NSThread *worker=[[NSThread alloc] initWithBlock:^{
                    [owner->_condition lock];
                    [owner->_clients addIndex:(NSUInteger)client];
                    BOOL closed=owner->_closed;
                    [owner->_condition unlock];
                    if (!closed) @autoreleasepool { [owner serve:client]; }
                    [owner->_condition lock];
                    [owner->_clients removeIndex:(NSUInteger)client];
                    [owner->_condition unlock];
                    close(client);
                }];
                worker.stackSize=1<<20;
                [worker start];
                continue;
            }
            if (errno==EINTR || errno==ECONNABORTED || errno==EAGAIN) continue;
            // iOS can reclaim sockets while the app is suspended. Return on the same port.
            if (listener>=0) close(listener);
            [NSThread sleepForTimeInterval:.25];
            listener=[owner bindSocket];
        }
    }];
    thread.name=@"remux";
    [thread start];
    return nil;
}

static BOOL transmit(int fd,const void *data,size_t n) {
    const char *p=(const char *)data;
    while (n) {
        ssize_t k=send(fd,p,n,0);
        if (k<0 && errno==EINTR) continue;
        if (k<=0) return NO;
        p+=k; n-=(size_t)k;
    }
    return YES;
}
static BOOL chunk(int fd,const void *data,size_t n) {
    char size[24]; int k=snprintf(size,sizeof size,"%zx\r\n",n);
    return transmit(fd,size,(size_t)k) && transmit(fd,data,n) && transmit(fd,"\r\n",2);
}

// An answer whose length isn't known yet. Nothing waits for a slow visitor that others wait for, and it never stays silent for long.
struct Answer {
    const int fd;
    std::mutex lock;
    std::string held;                        // what the visitor hasn't taken yet
    size_t gone=0;                           // how much of that it has
    CFTimeInterval beat=CFAbsoluteTimeGetCurrent();
    bool over=false;
    explicit Answer(int fd) : fd(fd) {}
    // As much as it takes right now. The socket itself is told not to wait, because Apple's systems wait for room even with MSG_DONTWAIT.
    bool push() {
        if (gone>=held.size()) return true;
        const int ways=fcntl(fd,F_GETFL);
        fcntl(fd,F_SETFL,ways|O_NONBLOCK);
        const bool there=pour();
        fcntl(fd,F_SETFL,ways);
        return there;
    }
    bool pour() {
        while (gone<held.size()) {
            const ssize_t k=send(fd,held.data()+gone,held.size()-gone,0);
            if (k<0 && errno==EINTR) continue;
            if (k<0 && (errno==EAGAIN || errno==EWOULDBLOCK)) return true;
            if (k<=0) return false;
            gone+=(size_t)k;
            beat=CFAbsoluteTimeGetCurrent();
        }
        held.clear(); gone=0;
        return true;
    }
    bool add(const void *data,size_t n) {
        char size[24]; snprintf(size,sizeof size,"%zx\r\n",n);
        held+=size; held.append((const char *)data,n); held+="\r\n";
        return push();
    }
    bool settle() {
        const bool sent=transmit(fd,held.data()+gone,held.size()-gone);
        held.clear(); gone=0;
        return sent;
    }
    bool give(const void *data,size_t n,bool waits) {
        std::lock_guard<std::mutex> alone(lock);
        if (!n) return true;
        beat=CFAbsoluteTimeGetCurrent();
        if (waits) return settle() && chunk(fd,data,n);
        return add(data,n);
    }
    // Something that means nothing, after three silent seconds.
    bool breathe(const char *data,size_t n) {
        std::lock_guard<std::mutex> alone(lock);
        if (over) return true;
        if (!push()) return false;
        if (!held.empty() || CFAbsoluteTimeGetCurrent()-beat<=3) return true;
        beat=CFAbsoluteTimeGetCurrent();
        return add(data,n);
    }
    // whole: nothing is missing. Otherwise the connection is cut, and that tells the player so.
    bool finish(bool whole) {
        std::lock_guard<std::mutex> alone(lock);
        over=true;
        return whole && settle() && transmit(fd,"0\r\n\r\n",5);
    }
};

// Which bytes are asked for, in a request's own words. YES if it asks for a part. from is past the end when there is no such part.
static bool part(const std::string &request,size_t size,size_t &from,size_t &to) {
    for (size_t at=request.find("\r\n");at!=std::string::npos;at=request.find("\r\n",at)) {
        at+=2;
        if (strncasecmp(request.c_str()+at,"range:",6)) continue;
        const char *p=request.c_str()+at+6;
        while (*p==' ') p++;
        if (strncasecmp(p,"bytes=",6)) return false;
        p+=6;
        char *end=nullptr;
        if (*p=='-') {
            if (!isdigit((unsigned char)p[1])) return false;
            const unsigned long long last=strtoull(p+1,&end,10);
            if (*end==',') return false;
            from=last ? size-(size_t)MIN((unsigned long long)size,last) : size; to=size;
            return true;
        }
        if (!isdigit((unsigned char)*p)) return false;
        const unsigned long long first=strtoull(p,&end,10);
        if (*end!='-') return false;
        p=end+1;
        const unsigned long long last=isdigit((unsigned char)*p) ? strtoull(p,&end,10) : ULLONG_MAX;
        if (last<first || *(end=isdigit((unsigned char)*p) ? end : (char *)p)==',') return false;
        from=(size_t)MIN((unsigned long long)size,first); to=last<size ? (size_t)last+1 : size;
        return true;
    }
    return false;
}

// Something that is all there. NO when the visitor has gone.
static BOOL sendWhole(int fd,const std::string &request,const char *type,NSArray<NSData *> *parts,BOOL head) {
    size_t size=0, from=0, to=0;
    for (NSData *each in parts) size+=each.length;
    const bool some=part(request,size,from,to), none=some && from>=to;
    if (!some) to=size;
    std::string reply=none ? "HTTP/1.1 416 Range Not Satisfiable\r\n" : some ? "HTTP/1.1 206 Partial Content\r\n" : "HTTP/1.1 200 OK\r\n";
    if (none) { from=to=0; reply+="Content-Range: bytes */"+std::to_string(size)+"\r\n"; }
    else if (some) reply+="Content-Range: bytes "+std::to_string(from)+"-"+std::to_string(to-1)+"/"+std::to_string(size)+"\r\n";
    reply+=std::string("Content-Type: ")+type+"\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nContent-Length: "+std::to_string(to-from)+"\r\n\r\n";
    if (!transmit(fd,reply.data(),reply.size())) return NO;
    size_t at=0;
    for (NSData *each in parts) {
        const size_t begin=MAX(from,at), end=MIN(to,at+each.length);
        if (!head && begin<end && !transmit(fd,(const char *)each.bytes+(begin-at),end-begin)) return NO;
        at+=each.length;
    }
    return YES;
}

- (void)serve:(int)fd {
    std::string buffer;
    char part[4096];
    while (!_closed) @autoreleasepool {
        size_t end;
        while ((end=buffer.find("\r\n\r\n"))==std::string::npos) {
            ssize_t n=recv(fd,part,sizeof part,0);
            if (n<=0 || buffer.size()>32768) return;
            buffer.append(part,(size_t)n);
        }
        const std::string request=buffer.substr(0,end+2), line=request.substr(0,request.find("\r\n"));
        buffer.erase(0,end+4);
        BOOL head=line.compare(0,5,"HEAD ")==0;
        size_t a=line.find(' '), b=line.find(' ',a+1);
        std::string prefix="/"+_token+"/", path=b==std::string::npos ? "" : line.substr(a+1,b-a-1);
        std::string body, type="application/vnd.apple.mpegurl";
        bool known=false;
        if (path.compare(0,prefix.size(),prefix)==0) {
            std::string name=path.substr(prefix.size());
            unsigned track=0,index=0; int used=0;
            bool video=!name.empty() && name[0]=='v', caption=!name.empty() && name[0]=='s';
            const char *rest=NULL;
            if (video) rest=name.c_str()+1;
            else if (sscanf(name.c_str(),"a%u%n",&track,&used)==1 && track<_audio.size()) rest=name.c_str()+used;
            else if (caption && sscanf(name.c_str(),"s%u%n",&track,&used)==1 && track<_captions.size()+_offered.size()) rest=name.c_str()+used;
            if (name=="master.m3u8") { body=_master; known=true; }
            else if (rest && !strcmp(rest,".m3u8")) { body=[self playlist:name.substr(0,name.find('.'))]; known=true; }
            else if (rest && !caption && !strcmp(rest,".mp4")) {
                std::vector<const mkv::Track *> list;
                if (!video) list={&_audio[track]};
                else { list={&_video}; if ([self soundTravels]) list.push_back(&_audio[_chosen]); }
                body=mkv::initSegment(list);
                if (!sendWhole(fd,request,"video/mp4",@[[NSData dataWithBytes:body.data() length:body.size()]],head)) return;
                continue;
            } else if (rest && sscanf(rest,caption ? "_%u.vtt%n" : "_%u.m4s%n",&index,&used)==1 && !rest[used] && index<_pieces.size()) {
                const BOOL abroad=self.receiver!=0;
                // Two of a live stream are one for a receiver, unless it ended in between.
                size_t past=index+1;
                if ([self pairs]) { const auto there=_source->there(); past=MIN((size_t)index+kPair,there.ended ? MAX(there.to,past) : SIZE_MAX); }
                BOOL (^send)(BOOL (^)(void),BOOL (^)(NSData *))=^BOOL(BOOL (^wanted)(void),BOOL (^give)(NSData *)) {
                    if (caption && !give([self captionHead])) return NO;
                    for (size_t i=index;i<past;i++)
                        if (!(video ? [self send:0 of:i while:wanted to:give] : caption ? [self sendCaptions:track of:i while:wanted to:give] :
                              [self sendSound:track of:i while:wanted to:give])) return NO;
                    return YES;
                };
                // Some have a way of their own for television sets that don't know text/vtt, and Apple says that all take this.
                const char *kind=caption ? abroad ? "text/plain" : "text/vtt" : "video/mp4";
                BOOL holds=abroad;
                for (size_t i=index;i<past && holds;i++) holds=[self holds:video ? -1 : caption ? (NSInteger)(_audio.size()+track) : (NSInteger)track of:i];
                if (holds) {
                    NSMutableArray<NSData *> *parts=[NSMutableArray array];
                    const BOOL lasts=caption || video || [self copies:track];
                    // It can be gone by now, and then it comes in the other way. What is converted again lasts no longer than this call.
                    if (send(^BOOL{ return NO; },^BOOL(NSData *each) { [parts addObject:lasts ? each : [NSData dataWithBytes:each.bytes length:each.length]]; return YES; })) {
                        if (!sendWhole(fd,request,kind,parts,head)) return;
                        continue;
                    }
                }
                // Answer at once, then keep the player waiting with empty boxes, or empty lines between those of subtitles. It gives
                // up after ten silent seconds, which a slow source can exceed.
                std::string reply="HTTP/1.1 200 OK\r\nContent-Type: "+std::string(kind)+"\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\n\r\n";
                if (!transmit(fd,reply.data(),reply.size())) return;
                if (head) continue;
                const auto answer=std::make_shared<Answer>(fd);
                BOOL (^breathe)(void)=^BOOL{ return caption ? answer->breathe("\n",1) : answer->breathe("\0\0\0\x08" "free",8); };
                BOOL (^wanted)(void)=^BOOL{
                    if (self->_closed) return NO;
                    char c;
                    ssize_t n=recv(fd,&c,1,MSG_PEEK|MSG_DONTWAIT);
                    if (!n || (n<0 && errno!=EAGAIN && errno!=EWOULDBLOCK && errno!=EINTR)) return NO;
                    return breathe();
                };
                // Others wait until sound has been converted, so that goes on also while this visitor takes nothing.
                const bool waits=caption || video || [self copies:track];
                BOOL (^give)(NSData *)=^BOOL(NSData *each) { return answer->give(each.bytes,each.length,waits); };
                // A file of subtitles is fetched and pictures are read as text without anybody asking whether that is still wanted.
                dispatch_source_t pulse=nil;
                if (caption) {
                    pulse=dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER,0,0,dispatch_get_global_queue(QOS_CLASS_UTILITY,0));
                    dispatch_source_set_timer(pulse,dispatch_time(DISPATCH_TIME_NOW,NSEC_PER_SEC),NSEC_PER_SEC,NSEC_PER_SEC/4);
                    dispatch_source_set_event_handler(pulse,^{ breathe(); });
                    dispatch_resume(pulse);
                }
                const BOOL sent=send(wanted,give);
                if (pulse) dispatch_source_cancel(pulse);
                // A cut connection tells AVPlayer the piece failed.
                if (!answer->finish(sent)) return;
                continue;
            }
        }
        std::string reply=known ? "HTTP/1.1 200 OK\r\nContent-Type: "+type+"\r\nCache-Control: no-store\r\n" : "HTTP/1.1 404 Not Found\r\n";
        reply+="Content-Length: "+std::to_string(body.size())+"\r\n\r\n";
        if (!head) reply+=body;
        if (!transmit(fd,reply.data(),reply.size())) return;
    }
}
@end
