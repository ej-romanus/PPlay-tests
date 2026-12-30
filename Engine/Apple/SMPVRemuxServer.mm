// The playlists, and the server that only this device reaches.
#import "SMPVRemuxParts.h"

@implementation SMPVRemux (Server)

static std::string quoted(std::string s) {
    s.erase(std::remove_if(s.begin(),s.end(),[](unsigned char c){ return c=='"' || c<32; }),s.end());
    return "\""+s+"\"";
}

- (void)writeMaster {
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

// Grows while the stream goes on. AVPlayer asks for it again every few seconds.
- (std::string)livePlaylist:(const std::string &)prefix {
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
    for (size_t i=0;i<_pieces.size();i++) {
        snprintf(line,sizeof line,"#EXTINF:%.5f,\n%s_%zu.%s\n",_pieces[i].length,prefix.c_str(),i,prefix[0]=='s' ? "vtt" : "m4s");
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
    if (bind(fd,(sockaddr *)&a,n) || ::listen(fd,8) || getsockname(fd,(sockaddr *)&a,&n)) { close(fd); return -1; }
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
        std::string line=buffer.substr(0,buffer.find("\r\n"));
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
                body=mkv::initSegment(list); type="video/mp4"; known=true;
            } else if (rest && sscanf(rest,caption ? "_%u.vtt%n" : "_%u.m4s%n",&index,&used)==1 && !rest[used] && index<_pieces.size()) {
                // Answer at once, then keep the player waiting with empty boxes. It gives
                // up after ten silent seconds, which a slow source can exceed.
                std::string reply="HTTP/1.1 200 OK\r\nContent-Type: "+std::string(caption ? "text/vtt" : "video/mp4")+"\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\n\r\n";
                if (!transmit(fd,reply.data(),reply.size())) return;
                if (head) continue;
                __block CFTimeInterval beat=CFAbsoluteTimeGetCurrent();
                BOOL (^wanted)(void)=^BOOL{
                    if (self->_closed) return NO;
                    char c;
                    ssize_t n=recv(fd,&c,1,MSG_PEEK|MSG_DONTWAIT);
                    if (!n || (n<0 && errno!=EAGAIN && errno!=EWOULDBLOCK && errno!=EINTR)) return NO;
                    if (CFAbsoluteTimeGetCurrent()-beat>3) {
                        beat=CFAbsoluteTimeGetCurrent();
                        if (!caption && !chunk(fd,"\0\0\0\x08" "free",8)) return NO;
                    }
                    return YES;
                };
                BOOL (^give)(NSData *)=^BOOL(NSData *part) { beat=CFAbsoluteTimeGetCurrent(); return !part.length || chunk(fd,part.bytes,part.length); };
                const BOOL sent=video ? [self send:0 of:index while:wanted to:give] : caption ? [self sendCaptions:track of:index while:wanted to:give] :
                    [self sendSound:track of:index while:wanted to:give];
                // A cut connection tells AVPlayer the piece failed.
                if (!sent || !transmit(fd,"0\r\n\r\n",5)) return;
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
