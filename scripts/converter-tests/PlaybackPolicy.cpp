#include "PlaybackPolicy.h"
#include <cassert>
#include <cstdio>
#include <map>
#include <vector>
int main() {
    assert(playback::ultraHD(3840,1600) && playback::ultraHD(2880,2160) && !playback::ultraHD(1920,1080) && !playback::ultraHD(2560,1440));
    assert(std::abs(playback::screenRate(24000/1001.,120,false)-48000/1001.)<1e-9 && playback::screenRate(25,120,false)==50);
    assert(playback::screenRate(60,120,false)==60 && playback::screenRate(24,120,true)==120 && playback::screenRate(0,60,false)==60 && playback::screenRate(50,48,false)==48);
    assert(playback::hdrTransfer("pq") && playback::hdrTransfer("hlg") && playback::hdrTransfer("st2084"));
    assert(!playback::hdrTransfer("bt.1886") && !playback::hdrTransfer("srgb") && !playback::hdrTransfer(""));
    assert(playback::pace(23.976,59.94)==59.94 && playback::pace(24,0)==24 && playback::pace(30,1000)==30);
    // A picture shows at its moment, whether it was handed over a little before or a hair after. One that has nothing to do with the film's place, as
    // after a jump, shows at once.
    assert(std::abs(playback::momentOf(10,10.03,500,1)-499.97)<1e-9 && std::abs(playback::momentOf(10,10.03,500,2)-499.985)<1e-9);
    assert(std::abs(playback::momentOf(10,9.9995,500,1)-500.0005)<1e-9);
    assert(playback::momentOf(10,10.03,500,0)==0 && playback::momentOf(10,12,500,1)==0 && playback::momentOf(10,9.9,500,1)==0);
    // Matroska keeps times in whole milliseconds. As SMPVEnhancedHDR hands its pictures over ahead of time, each of them has to get to the screen
    // and stay there about as long as the next: a picture that isn't seen makes the film stutter.
    for (double refresh : {48.,60.,80.,120.}) for (double lead : {.002,.004,.011,.018}) {
        const double length=1001/24000., ahead=length*.75;
        std::vector<double> times;
        for (int k=0;k<1500;++k) times.push_back(std::round(k*length*1000)/1000);
        std::map<long,size_t> shows;            // by the refresh of the screen: the last one handed over for it is what is seen
        size_t next=5;
        for (long n=long(times[5]*refresh)-6;next<times.size()-5;++n) {
            const double call=n/refresh, now=call+1/refresh+lead+ahead;
            if (times[next]>now+.001) continue;
            shows[long(std::ceil((std::max(playback::momentOf(times[next],now,now,1),call+lead)-1e-6)*refresh))]=next;
            ++next;
        }
        size_t lost=next-5-shows.size();
        double longest=0;
        for (auto one=shows.begin(),after=std::next(one);after!=shows.end();++one,++after) longest=std::max(longest,(after->first-one->first)/refresh);
        std::printf("%.0f a second, %2.0f ms: %zu pictures lost, the longest stays %.0f ms\n",refresh,lead*1000,lost,longest*1000);
        assert(!lost && longest<length+1.1/refresh);
    }
    // The same film on a screen that shows two or five refreshes for each picture: wherever the beat falls, nearly all of them stay equally long.
    for (int each : {2,5}) {
        const double length=1001/24000., refresh=length/each;
        double worst=0, plain=0, all=0;
        for (int phase=0;phase<200;++phase) for (bool even : {false,true}) {
            playback::Beat beat;
            long last=0;
            int odd=0;
            for (int k=0;k<1500;++k) {
                const double time=std::round(k*length*1000)/1000, place=even ? beat.of(time,length) : time;
                const long shown=long(std::ceil((place+phase*refresh/200)/refresh));
                odd+=k>100 && shown-last!=each;
                last=shown;
            }
            if (even) { worst=std::max(worst,odd/1400.); all+=odd/1400./200; } else plain=std::max(plain,odd/1400.);
        }
        std::printf("%d refreshes each: up to %.0f%% uneven with the film's own times, up to %.0f%% and %.2f%% on average with an even beat\n",each,plain*100,worst*100,all*100);
        assert(plain>.4 && all<.005);
    }
    playback::Beat beat;
    assert(beat.of(10,.04)==10 && std::abs(beat.of(10.0405,.04)-10.040025)<1e-9);
    // Another place in the film, one before, the same once more, and a film without a beat.
    assert(beat.of(90,.04)==90 && beat.of(50,.04)==50 && beat.of(50,.04)==50 && beat.of(50.017,.04)==50.017 && beat.of(50.05,0)==50.05);
    playback::AppleProgress clock;
    assert(!clock.stalled(0,10,false));
    assert(!clock.stalled(20,10,true));
    assert(!clock.stalled(22,11,false));
    assert(clock.stalled(37,11,false));
    assert(!clock.stalled(38,12,false));
    assert(!clock.stalled(90,12,false,true) && clock.stalled(98,12,false,true));
    assert(!clock.stalled(99,13,false));
    // Slow seeks and long keyframe gaps must still hand over, once, near mpv's position.
    for (double delay : {.1,.9,3.,8.}) for (double rate : {1.,2.}) for (double gop : {1.,4.,10.}) {
        using Step=playback::AppleHandoff::Step;
        playback::AppleHandoff h;
        double lands=0; int seeks=0; bool switched=false;
        for (double t=0;t<30 && !switched;t+=.2) {
            if (h.seeking && t>=lands) h.landed(t,std::ceil(h.target/gop)*gop);
            Step step=h.next(t,100.3+t*rate,5000,rate,false);
            if (step==Step::Seek) { ++seeks; lands=t+delay; }
            if (step==Step::Switch) { switched=true; assert(std::abs(h.target-100.3-t*rate)<=.6*rate); }
        }
        assert(switched && seeks<=3);
    }
    {
        using Step=playback::AppleHandoff::Step;
        playback::AppleHandoff h;
        assert(h.next(0,50,100,1,true)==Step::Seek && h.frozen);
        h.landed(4,47);
        assert(h.next(4,50,100,1,true)==Step::Switch);               // paused: nearest earlier keyframe
        assert(h.next(5,80,100,1,true)==Step::Seek && h.target==80); // moved while paused
        h.landed(5,78);
        assert(h.next(5,20,100,1,false)==Step::Seek && !h.frozen);   // jumped back and resumed
        h.landed(6,24);
        assert(h.next(6,21,100,1,false)==Step::Wait);
        assert(h.next(7,5,100,1,false)==Step::Seek);                 // jumped back while waiting
    }
    assert(playback::appleSeekTolerance(100,110,true)==0);
    assert(playback::appleSeekTolerance(100,110,false)==5 && playback::appleSeekTolerance(100,95,false)==2.5);
    {
        playback::ReportedClock shown;
        assert(shown.changed(100,50,3000,1));
        for (double t=.25;t<600;t+=.25) assert(!shown.changed(100+t,50+t,3000,1));      // normal play says nothing
        assert(shown.changed(700,650,3000,0) && !shown.changed(900,650,3000,0));       // paused, then still paused
        assert(shown.changed(901,660,3000,0));                                         // moved while paused
        assert(shown.changed(902,660,3000,2) && !shown.changed(912,680,3000,2));       // double speed
        assert(shown.changed(913,300,3000,2) && shown.changed(913,300,3010,2));
    }
    {
        playback::Interruption call;
        call.began(true); call.began(false);            // told twice, already paused the second time
        assert(call.ended(10,true,false) && !call.ended(11,true,false));
        call.began(false); assert(!call.ended(20,true,false));                         // was paused before
        call.began(true); assert(!call.ended(30,false,false) && !call.returned(31));   // another app kept the sound
        call.began(true); call.cancel(); assert(!call.ended(40,true,false));           // the viewer paused
        call.began(true); assert(!call.ended(50,true,true) && call.returned(55) && !call.returned(56));
        call.began(true); assert(!call.ended(60,true,true) && !call.returned(200));    // came back much later
        call.began(true); assert(!call.ended(300,true,true)); call.cancel(); assert(!call.returned(301));
    }
    {
        auto same=[](playback::Light l,double nits,bool declared) { return l.nits==nits && l.declared==declared; };
        assert(same(playback::light(1000,690),1000,true) && same(playback::light(600,400),600,true));
        assert(same(playback::light(4000,0),4000,true) && same(playback::light(4000,600),1000,true));
        assert(same(playback::light(4000,2500),2500,true) && same(playback::light(1000,3000),1000,true));
        assert(same(playback::light(0,0),1000,false) && same(playback::light(10000,0),1000,false));   // nothing declared
        assert(same(playback::light(10000,1800),1800,true) && same(playback::light(0,400),1000,true));
    }
    {
        // The next episode is offered with the credits, but never over a scene.
        using playback::closing; const double hour=3600;
        auto is=[](playback::Closing c,double offer,bool scene,bool credits) { return std::abs(c.offer-offer)<1e-6 && c.scene==scene && c.credits==credits; };
        assert(is(closing(hour,{},30),3570,false,false) && is(closing(60,{},30),45,false,false));
        assert(is(closing(hour,{{3400,3598}},30),3400,false,true));
        assert(is(closing(hour,{{3400,3520}},30),3592,true,false));                               // a scene after them
        assert(is(closing(hour,{{3300,3400},{3500,3600}},30),3500,false,true));                    // and more credits after that
        assert(is(closing(1440,{{1320,1410},{1410,1440,false}},30),1320,false,true));              // an ending, then a preview
        assert(is(closing(1440,{{1300,1390},{1425,1440,false}},30),1432,true,false));              // a scene between the two
        assert(is(closing(hour,{{100,200},{3595,3590},{2000,3600}},30),3570,false,false));         // nothing believable
        assert(is(closing(hour,{{3580,3600,false}},30),3570,false,false));                         // a preview alone
        assert(!playback::asksFirst(5,0) && !playback::asksFirst(1,3) && playback::asksFirst(2,3) && playback::asksFirst(0,1));
    }
    {
        // Which player a film gets. The screens are an iPad Pro's 13 inch and an iPhone's.
        using namespace playback; using C=Film::Codec; using L=Film::Light; using U=AppleUse;
        auto film=[](C c,int w,int h,int bits=8,L l=L::SDR,int dolby=0) { Film f; f.codec=c; f.width=w; f.height=h; f.bits=bits; f.light=l; f.dolby=dolby; return f; };
        Viewer pad; pad.width=2752; pad.height=2064; pad.hdr=pad.dolby=pad.av1=true;
        Viewer phone=pad; phone.width=2556; phone.height=1179;
        const Film dv5=film(C::HEVC,3840,2160,10,L::PQ,5), dv8=film(C::HEVC,3840,2160,10,L::PQ,8), hdr=film(C::HEVC,3840,2160,10,L::PQ), hlg=film(C::HEVC,3840,2160,10,L::HLG),
            uhd=film(C::HEVC,3840,2160,10), hd=film(C::H264,1920,1080), av1=film(C::AV1,3840,2160,10,L::PQ);
        for (auto &f : {dv5,dv8,hdr,hlg,uhd,av1}) assert(wantsApple(f,pad) && wantsApple(f,phone));
        // Full HD is enlarged on the iPad, where mpv does it better, and hardly at all on the phone.
        assert(!wantsApple(hd,pad) && wantsApple(hd,phone));
        Viewer v=pad; v.saving=true; assert(wantsApple(hd,v));
        v=pad; v.use=U::Always; assert(wantsApple(hd,v));
        // Sound that has to come later can only be moved in a film that is repacked.
        v.delayed=true; { auto mkv=hdr; mkv.matroska=true; auto mp4=hdr; mp4.matroska=false; assert(wantsApple(mkv,v) && !wantsApple(mp4,v)); } v.delayed=false;
        v.effects=true; assert(wantsApple(hd,v)); v.chosen=true; assert(!wantsApple(hd,v) && !wantsApple(hdr,v) && wantsApple(dv8,v));
        v=phone; v.effects=true; assert(!wantsApple(hd,v) && !wantsApple(uhd,v) && wantsApple(hdr,v) && wantsApple(dv5,v)); v.saving=true; assert(!wantsApple(hd,v));
        // Sound overhead sends one there too, unless something else speaks against it.
        { auto tall=hd; tall.raised=true; v=pad; assert(wantsApple(tall,v)); v.shaped=true; assert(!wantsApple(tall,v)); v=pad; v.delayed=true; tall.matroska=true; assert(!wantsApple(tall,v));
          for (int k=0;k<4;k++) { v=pad; if (k==0) v.use=U::Never; if (k==1) v.use=U::Dolby; if (k==2) v.effects=true; if (k==3) v.chosen=true; assert(!wantsApple(tall,v)); }
          v=pad; tall.bits=10; assert(!wantsApple(tall,v)); auto dark=hdr; dark.raised=true; v.hdr=v.dolby=false; assert(!wantsApple(dark,v)); }
        // Shaders that can be drawn over Apple's player send ordinary films there. Those for one title keep its HDR in mpv.
        v=pad; v.shaders=true; assert(wantsApple(hd,v) && wantsApple(uhd,v) && wantsApple(hdr,v));
        v.own=true; assert(wantsApple(hd,v) && !wantsApple(hdr,v) && wantsApple(dv8,v));
        v.effects=true; assert(!wantsApple(hd,v)); v.effects=false; v.chosen=true; assert(!wantsApple(hd,v));
        v=pad; v.shaders=true; v.use=U::Dolby; assert(!wantsApple(hd,v)); v.use=U::Never; assert(!wantsApple(hd,v));
        v=pad; v.use=U::Dolby; assert(wantsApple(dv8,v) && wantsApple(dv5,v) && !wantsApple(hdr,v) && !wantsApple(uhd,v));
        v=pad; v.use=U::Never; for (auto &f : {dv5,dv8,hdr,uhd}) assert(!wantsApple(f,v));
        // A screen without Dolby Vision gets the HDR10 layer of profile 8, but profile 5 has none.
        v=pad; v.dolby=false; assert(!wantsApple(dv5,v) && wantsApple(dv8,v) && wantsApple(hdr,v));
        v.hdr=false; assert(!wantsApple(dv8,v) && !wantsApple(hdr,v) && !wantsApple(hlg,v) && wantsApple(uhd,v));
        v=pad; v.passHDR=false; assert(!wantsApple(dv8,v) && !wantsApple(hdr,v) && wantsApple(uhd,v));
        v=pad; v.av1=false; assert(!wantsApple(av1,v));
        // What Apple can't decode stays in mpv, whatever the settings.
        for (auto use : {U::Automatic,U::Always}) {
            v=pad; v.use=use; v.saving=true;
            assert(!wantsApple(film(C::H264,1920,1080,10),v) && !wantsApple(film(C::HEVC,3840,2160,12),v) && !wantsApple(film(C::Other,1920,1080),v) && !wantsApple({},v));
            Film odd=uhd; odd.subsampled=false; assert(!wantsApple(odd,v)); odd=hd; odd.interlaced=true; assert(!wantsApple(odd,v));
        }
    }
    using playback::SourceHDR;
    assert(playback::sourceHDR("pq",5,true,true)==SourceHDR::DV);
    assert(playback::sourceHDR("pq",0,true,true)==SourceHDR::Plus);
    assert(playback::sourceHDR("pq",0,false,true)==SourceHDR::HDR10);
    assert(playback::sourceHDR("pq",0,false,false)==SourceHDR::PQ);
    assert(playback::sourceHDR("hlg",0,false,false)==SourceHDR::HLG);
    assert(playback::sourceHDR("bt.1886",0,false,false)==SourceHDR::None);
    using playback::atEpisodeEnd;
    using playback::EndAction;
    assert(atEpisodeEnd(true, false) == EndAction::ShowCard);
    assert(atEpisodeEnd(true, true) == EndAction::ShowCard);
    assert(atEpisodeEnd(false, true) == EndAction::WaitForStream);
    assert(atEpisodeEnd(false, false) == EndAction::Advance);
    assert(playback::scrubPosition(100,10,100,1000,5)==200);
    assert(playback::scrubPosition(100,10,100,1000,-50)==125);
    assert(playback::scrubPosition(100,10,100,1000,-110)==105);
    assert(playback::scrubPosition(105,0,100,1000,0)==105);
    assert(playback::scrubPosition(105,-100,100,1000,0)==0);
    assert(playback::scrubPosition(990,100,100,1000,-105)==1000);
    playback::Recovery recovery;
    assert(!recovery.sample(100,false,true));
    for(int i=0;i<7;++i) assert(!recovery.sample(100,false,true));
    assert(recovery.sample(100,false,true));
    recovery.beginRetry(100);
    for (int i=0;i<20;++i) assert(!recovery.sample(100,true,true));
    recovery.beginRetry(100);
    assert(!recovery.sample(300,false,false) && recovery.attempts==2);
    for(int i=1;i<=29;++i) recovery.sample(300+i,false,false);
    assert(recovery.attempts==2);
    recovery.sample(330,false,false);
    assert(recovery.attempts==0);
    for(int i=0;i<20;++i) assert(!recovery.sample(330,false,false));
    for (int step : {5,10,15,30}) assert(playback::seekStep(step)==step);
    for (int step : {-1,0,99}) assert(playback::seekStep(step)==10);
    // 60 seconds of a two-hour film at 10 updates/s, on a 1,200 pixel track.
    int updates=0;
    for (int i=1;i<=600;++i) updates+=playback::pixelChanged((i-1)/120.,i/120.,2.);
    assert(updates==10);
    assert(playback::pixelChanged(600,0,2));
    playback::Adaptive a;
    int q=3;
    for(int i=0;i<3;i++) q=a.choose(q,3,1.2,2,false);
    assert(q==2);
    for(int i=0;i<38;i++) q=a.choose(q,3,.28,0,false);
    assert(q==3);
    for(int i=0;i<2;i++) q=a.choose(q,3,.3,0,true);
    assert(q==2);
    assert(playback::scale(.75,1.34,1.5,1.2)*1.34>1.2);
    assert(playback::scale(.75,1.,1.,1.2)==.75);
    playback::Alignment alignment;
    for(double t:{1.,3.,5.1,9.5,12.,15.7,18.3,23.7}) alignment.observe(t,t+1.75);
    assert(std::abs(alignment.delay()-1.75)<.01);
    playback::Alignment ambiguous;
    for(int i=0;i<10;i++) ambiguous.observe(2*i,2*i+1);
    assert(std::isnan(ambiguous.delay()));
    // Normal play, double speed, a slow second, one jump in the file's times and a pause are all fine.
    playback::Runaway steady;
    double film=0;
    for (int i=1;i<=100;++i) { film+=i==40 ? 30 : i>60 && i<70 ? 0 : i>80 ? .2 : .1; assert(!steady.racing(i*.1,film,i>80 ? 2 : 1)); }
    for (double rate : {30.,2.,1.3}) {
        playback::Runaway wild;
        double at=0, caught=0;
        for (int i=1;i<=200 && !caught;++i) if (at+=i<=10 ? .1 : .1*rate, wild.racing(i*.1,at,1)) caught=i*.1;
        assert(caught && caught<=(rate>5 ? 2 : 8) && std::abs(wild.place()-caught)<.6);
        wild.reset();
        assert(!wild.racing(30,500,1) && !wild.racing(30.3,500.3,1));
    }
    // Picture shapes: letterboxed, filled, stretched and turned on a 844 by 390 screen.
    auto same=[](playback::Picture p,double w,double h,bool stretched) { return std::abs(p.width-w)<.1 && std::abs(p.height-h)<.1 && p.stretched==stretched; };
    assert(same(playback::picture(844,390,1920,1080,0,false,0),693.3,390,false));
    assert(same(playback::picture(844,390,1920,1080,0,true,0),844,474.8,false));
    assert(same(playback::picture(844,390,1920,1080,4./3,false,0),520,390,true));
    assert(same(playback::picture(844,390,1920,1080,0,false,90),390,219.4,false));
    assert(same(playback::picture(844,390,1920,1080,0,true,270),1500.4,844,false));
    assert(same(playback::picture(844,390,0,0,0,false,0),844,390,false));
    // How much of a film is kept in memory follows what the device can spare.
    assert(playback::buffer(0).ahead==96 && playback::buffer(0).back==32);        // not known
    assert(playback::buffer(700).ahead==96);
    assert(playback::buffer(2400).ahead==300 && playback::buffer(2400).back==100);
    assert(playback::buffer(9000).ahead==384 && playback::buffer(9000).back==128);
    // The clock behind the drawing slows down once the film has stood still for a second, and not while something is still on its way.
    playback::Rest rest;
    assert(!rest.changes(10,true) && !rest.changes(10.9,true) && !rest.on && rest.changes(11.1,true) && rest.on && !rest.changes(12,true));
    assert(rest.changes(12.1,false) && !rest.on && !rest.changes(12.2,true) && !rest.changes(13.1,true) && rest.changes(13.3,true));
}
