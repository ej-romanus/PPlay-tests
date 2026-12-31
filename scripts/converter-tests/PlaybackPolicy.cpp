#include "PlaybackPolicy.h"
#include <cassert>
#include <cstdio>
#include <map>
#include <deque>
#include <tuple>
#include <vector>
int main() {
    assert(playback::ultraHD(3840,1600) && playback::ultraHD(2880,2160) && !playback::ultraHD(1920,1080) && !playback::ultraHD(2560,1440));
    assert(std::abs(playback::screenRate(24000/1001.,120,false)-48000/1001.)<1e-9 && playback::screenRate(25,120,false)==50);
    assert(playback::screenRate(60,120,false)==60 && playback::screenRate(24,120,true)==120 && playback::screenRate(0,60,false)==60 && playback::screenRate(50,48,false)==48);
    {
        // A screen that takes any rate up to its fastest, and an iPad's, which only has parts of 120.
        const auto free=playback::screenRange(24000/1001.,120,false), film=playback::screenRange(24000/1001.,120,true), thirty=playback::screenRange(30,120,true),
            sixty=playback::screenRange(60000/1001.,120,true), pal=playback::screenRange(25,120,true), twice=playback::screenRange(48,120,true), plain=playback::screenRange(24,60,true);
        assert(free.least<48 && free.most==60 && std::abs(free.best-48000/1001.)<1e-9);
        assert(film.least==24 && film.best==24 && film.most==120 && thirty.best==30 && sixty.best==60 && playback::screenRange(100,120,true).best==120 && playback::screenRange(120,120,true).best==120 && pal.best==120 && twice.best==60 && plain.best==48);
        // When the clock has to come more often, it does so in a way that still shows each picture equally long.
        const auto hurried=playback::screenRange(24000/1001.,120,true,true), slower=playback::screenRange(24000/1001.,60,true,true);
        assert(hurried.least==60 && hurried.best==120 && hurried.most==120 && slower.best<48.1 && playback::screenRange(30000/1001.,120,true,true).best==60);
        // Where the clock comes only once for each picture, that has to be known.
        for (double fps : {24.,25.,30.,48.,50.,60.}) for (bool parts : {false,true}) if (playback::screenRange(fps,60,parts).best<fps*1.2) assert(playback::oncePerPicture(fps,parts));
        assert(!playback::oncePerPicture(24,false) && !playback::oncePerPicture(30,false));
        assert(playback::screenRange(25,120,true,true).best==120 && playback::screenRange(48,120,true,true).best==120 && playback::screenRange(60000/1001.,120,true,true).best==60);
        // A film that is paused right after a clock of 24 or 10 looked ahead is back by nearly a whole step. Someone who goes back by a picture while it
        // stands still, or by more than that step while it plays, does jump.
        assert(!playback::jumped(100,100+1/24.,1/24.,0,1/24.) && !playback::jumped(100,100.0833,1/24.,2,1/12.) && !playback::jumped(100,100.1,.04,1,.1));
        assert(playback::jumped(100,100+1/24.,1/24.,0,0) && playback::jumped(99.9,100,1/24.,1,1/24.) && playback::jumped(105,100,1/24.,1,1/24.) && !playback::jumped(100.08,100,1/24.,2,1/12.));
        // Too much at normal speed: again after 30 s, then after a minute. At twice the speed: as soon as that ends, however long it lasts.
        playback::Breather one;
        assert(!one.ends(1000,1));
        one.stop(100,1); assert(one.on && !one.ends(129,1) && !one.ends(110,0) && one.ends(131,1) && !one.on);
        one.stop(200,1); assert(!one.ends(231,1) && one.ends(261,1));
        one.stop(300,2); assert(!one.ends(9000,2) && !one.ends(9000,0) && one.ends(9001,1.5) && !one.on);
        one.stop(9100,1.5); assert(!one.ends(9101,2) && one.ends(9102,1));
        // Half speed is no reason to try again at once.
        one.stop(9200,1); assert(!one.ends(9201,.5) && !one.ends(9229,.75) && one.ends(9201+960,.5));
        one.stop(20000,2); assert(one.ends(20001,.5));
    }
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
    {
        auto same=[](playback::Light l,double nits,bool declared) { return l.nits==nits && l.declared==declared; };
        assert(same(playback::light(1000,690),1000,true) && same(playback::light(600,400),600,true));
        assert(same(playback::light(4000,0),4000,true) && same(playback::light(4000,600),1000,true));
        assert(same(playback::light(4000,2500),2500,true) && same(playback::light(1000,3000),1000,true));
        assert(same(playback::light(0,0),1000,false) && same(playback::light(10000,0),1000,false));   // nothing declared
        assert(same(playback::light(10000,1800),1800,true) && same(playback::light(0,400),1000,true));
    }
    using playback::SourceHDR;
    assert(playback::sourceHDR("pq",5,true,true)==SourceHDR::DV);
    assert(playback::sourceHDR("pq",0,true,true)==SourceHDR::Plus);
    assert(playback::sourceHDR("pq",0,false,true)==SourceHDR::HDR10);
    assert(playback::sourceHDR("pq",0,false,false)==SourceHDR::PQ);
    assert(playback::sourceHDR("hlg",0,false,false)==SourceHDR::HLG);
    assert(playback::sourceHDR("bt.1886",0,false,false)==SourceHDR::None);
    playback::Adaptive a;
    int q=3;
    for(int i=0;i<3;i++) q=a.choose(q,3,1.2,2,false);
    assert(q==2);
    for(int i=0;i<38;i++) q=a.choose(q,3,.28,0,false);
    assert(q==3);
    for(int i=0;i<2;i++) q=a.choose(q,3,.3,0,true);
    assert(q==2);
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
    // How much of a film is kept in memory follows what the device can spare.
    assert(playback::buffer(0).ahead==96 && playback::buffer(0).back==32);        // not known
    assert(playback::buffer(700).ahead==96);
    assert(playback::buffer(2400).ahead==300 && playback::buffer(2400).back==100);
    assert(playback::buffer(9000).ahead==384 && playback::buffer(9000).back==128);
    // The clock behind the drawing slows down once the film has stood still for a second, and not while something is still on its way.
    playback::Rest rest;
    assert(!rest.changes(10,true) && !rest.changes(10.9,true) && !rest.on && rest.changes(11.1,true) && rest.on && !rest.changes(12,true));
    assert(rest.changes(12.1,false) && !rest.on && !rest.changes(12.2,true) && !rest.changes(13.1,true) && rest.changes(13.3,true));
    // Pictures of a film are asked for one after the other and ahead of time. The app is busy now and then, and the graphics chip needs longer
    // than a picture lasts. Still none is left out, and once the first are there none is late.
    for (const double fps : {23.976,25.,59.94}) for (const double rate : {1.,2.}) {
        if (fps*rate>60) continue;                 // twice as many as the screen shows
        const double length=1/fps;
        playback::Ahead ahead;
        std::vector<double> done;                  // when each was ready, by its number
        double chip=0, clock=0;
        long first=-1, last=-1;
        for (int tick=0;clock<20;tick++) {
            clock+=tick%50==49 ? .09/rate : 1/60.;        // a moment in which nothing else gets its turn
            const double film=100+clock*rate;
            for (int i=0;i<2;i++) {
                const double wanted=ahead.next(film,fps,rate,[&](double at) { return std::floor(at*fps+1e-6)>(double)last; });
                if (!std::isfinite(wanted)) break;
                const long picture=(long)std::floor(wanted*fps+1e-6);
                if (first<0) first=picture;
                assert(last<0 || picture==last+1);
                last=picture; ahead.taken=picture*length;
                assert(ahead.taken<=film+length*playback::Ahead::most(fps)*rate+1e-6);
                chip=std::max(chip,clock)+.7*length/rate;
                if (clock>1) assert((ahead.taken-film)/rate>chip-clock);
            }
        }
        assert(last-first>19*fps*rate);
    }
    // On an iPad the clock of a film comes 24 times a second. While the app is busy for a quarter of a second, those that are ready last.
    for (int phase=0;phase<50;phase++) {
        const double fps=24000/1001., length=1/fps;
        playback::Ahead ahead;
        std::deque<std::pair<long,double>> done;
        double chip=0, busy=3+phase*.0071;
        long last=-1, least=99;
        for (double clock=phase*.0008;clock<20;clock+=1/24.) {
            double call=clock;
            if (clock>busy) { call=clock+=.25; busy+=5; }
            const double film=100+call+1/24.;
            for (int i=0;i<2;i++) {
                const double wanted=ahead.next(film,fps,1,[&](double at) { return (long)std::floor(at*fps+1e-6)>last; });
                if (!std::isfinite(wanted)) break;
                const long next=(long)std::floor(wanted*fps+1e-6);
                assert(last<0 || next==last+1);
                last=next; ahead.taken=next*length;
                chip=std::max(chip,call)+.008;
                if (clock>1) assert(next*length>=100+chip);     // it was there before its time
            }
            if (clock>1) least=std::min(least,(long)std::floor((ahead.taken-film)*fps));
        }
        assert(least>=0);
    }
    // The clock comes once for each picture, a millisecond or two off, and the film's times are whole milliseconds. By the time alone up to a third of the
    // pictures are passed over when it comes right between two of them. In their order none is, and when the screen is slower than the film only as many
    // as don't fit.
    for (const auto &[fps,clock] : {std::pair{24000/1001.,24.},{24.,24.},{30000/1001.,30.},{24.,23.99}}) {
        long most[2]={};
        for (int phase=0;phase<20;phase++) for (int way=0;way<2;way++) {
            const long count=(long)(120*fps);
            auto place=[&](long i) { return std::round(i/fps*1000)/1000; };
            double taken=NAN;
            long last=-1, lost=0;
            for (long call=0;call<(long)(119*clock);call++) {
                auto at=[&](double time) {
                    long i=std::min(count-1,(long)std::floor(time*fps)+1);
                    while (place(i)>time) i--;
                    return i;
                };
                const double now=1+phase/20./fps+call/clock+.0015*std::sin(call*2.4)+.0005*std::sin(call*.7),
                    wanted=way ? now : playback::inTurn(now,taken,fps,[&](double time) { return at(time)!=last; });
                if (!std::isfinite(wanted)) continue;
                const long next=at(wanted);
                if (next==last) continue;                   // nothing new
                assert(next>last && (way || place(next)<=now+.009));
                if (last>=0) lost+=next-last-1;
                last=next; taken=place(next);
            }
            most[way]=std::max(most[way],lost);
        }
        std::printf("%.3f pictures a second, asked for %.2f times: up to %ld passed over in their order, %ld by the time alone\n",fps,clock,most[0],most[1]);
        assert(most[0]<=(long)std::ceil(119*std::max(0.,fps-clock)) && most[1]>most[0]+5);
    }
    {
        const auto any=[](double) { return true; };
        const auto after=[](double time) { return time>=10+1/24.; };        // the next picture of a film that is at 10
        assert(std::isnan(playback::inTurn(10,10,24,after)) && std::fabs(playback::inTurn(10.04,10,24,after)-10-1.5/24)<1e-9);
        assert(playback::inTurn(9,10,24,any)==9 && playback::inTurn(12,10,24,any)==12 && playback::inTurn(5,NAN,24,any)==5);
        assert(std::isnan(playback::inTurn(12,10,24,[](double) { return false; })));
        // Films with more pictures than they say, or fewer, and screens that come 60 or 120 times a second.
        for (const auto &[said,real,clock] : {std::tuple{30.,60.,60.},{30.,60.,120.},{25.,50.,60.},{24.,30.,60.},{30.,24.,60.},{60.,24.,60.},{24.,24.,120.}}) {
            double taken=NAN; long last=-1, lost=0;
            for (long call=0;call<(long)(30*clock);call++) {
                const double now=1+call/clock+.001*std::sin(call*2.4), wanted=playback::inTurn(now,taken,said,[&](double time) { return (long)std::floor(time*real)!=last; });
                if (!std::isfinite(wanted)) continue;
                const long next=(long)std::floor(wanted*real);
                assert(next>last && next/real<=now+(real<said ? .017 : .0085));
                if (last>=0) lost+=next-last-1;
                last=next; taken=next/real;
            }
            std::printf("%.0f pictures a second where the film says %.0f, asked for %.0f times: %ld passed over, at the end %ld of %.0f\n",real,said,clock,lost,last,31*real);
            assert(lost<=1 && last>=(long)(31*real)-3);
        }
    }
    // The neural engine gives a picture back after some time, and one clock for each picture finds it the next time. When that isn't enough the clock comes
    // more often, and doesn't go back and forth all the time.
    for (const auto &[fps,usual,apart,rare] : {std::tuple{24.,17.,2.,17.},{24.,17.,2.,100.},{24.,38.,4.,38.},{30.,30.,4.,30.},{30.,17.,2.,100.},{24.,27.,3.,27.}}) {
        long worstLost=0, worstChanges=0;
        for (int phase=0;phase<20;phase++) {
            playback::Behind behind;
            const double length=1/fps;
            double taken=NAN, delay=usual, time=100+phase/20.*length, engineFree=0;
            long last=-1, shown=-1, lost=0, changes=0, number=0;
            struct One { long picture; double handed, done; };
            std::deque<One> engine, ready;
            while (time<130) {
                const double now=time+delay/1000+length*.75;            // where the film is when what is handed over now gets to the screen
                while (!engine.empty() && engine.front().done<=time) { delay+=(1000*(engine.front().done-engine.front().handed)-delay)*.2; ready.push_back(engine.front()); engine.pop_front(); }
                const double wanted=engine.size()<2 && ready.size()<2 ? playback::inTurn(now,taken,fps,[&](double at) { return (long)std::floor(at*fps+1e-6)!=last; }) : NAN;
                if (std::isfinite(wanted)) {
                    last=(long)std::floor(wanted*fps+1e-6); taken=last*length; number++;
                    const double took=(number%200==150 ? rare : usual+apart*std::sin(number*1.7+phase))/1000;
                    engineFree=std::max(engineFree,time)+took;
                    engine.push_back({last,time,engineFree});
                }
                if (!ready.empty() && ready.front().picture*length<=now+.009) {
                    if (shown>=0) lost+=ready.front().picture-shown-1;
                    shown=ready.front().picture; ready.pop_front();
                }
                const bool waits=(!ready.empty() && ready.front().picture*length<=now) || (!engine.empty() && time-engine.front().handed>length*.9) || delay>length*700;
                if (behind.changes(time,waits)) changes++;
                time+=behind.on ? 1/60. : length;
            }
            worstLost=std::max(worstLost,lost); worstChanges=std::max(worstChanges,changes);
        }
        std::printf("%.0f pictures a second, the engine takes %.0f ms and now and then %.0f: up to %ld of %.0f passed over, the clock changes %ld times in 30 s\n",fps,usual,rare,worstLost,30*fps,worstChanges);
        assert(worstChanges<=(rare>usual ? 10 : 6) && worstLost<=(rare>usual ? 14 : 3));
    }
    {
        playback::Behind one;
        assert(!one.changes(100,false) && one.changes(101,true) && !one.changes(101.9,false) && one.changes(102.1,false) && !one.on);
        // Soon again: twice as long. After a good while: as short as at first.
        assert(one.changes(103,true) && !one.changes(104.9,false) && one.changes(105.1,false) && one.changes(200,true) && one.changes(201.1,false));
    }
    // After a jump it goes on from there, and while the film stands still only the picture that shows is wanted.
    const auto always=[](double) { return true; };
    playback::Ahead there;
    assert(there.next(50,24,1,always)==50);
    there.taken=50;
    assert(there.next(60,24,1,always)==60 && there.next(20,24,1,always)==20 && there.next(50,24,0,always)==50);
    assert(std::fabs(there.next(50,24,1,always)-50-1.5/24)<1e-9 && std::isnan(there.next(50,24,1,[](double) { return false; })));
}
