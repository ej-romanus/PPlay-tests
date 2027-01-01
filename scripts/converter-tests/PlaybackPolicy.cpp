#include "PlaybackPolicy.h"
#include <cassert>
#include <cstdio>
#include <map>
#include <string>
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
    // The neural engine needs 32.9 of 33.3 ms. That is fine while pictures wait and none is late, and no time to spare for a heavier set either.
    const auto after=[](double chip,double engine,int waiting,int late,int looks) {
        playback::Adaptive one; int set=2;
        for (int i=0;i<looks;i++) set=one.choose(set,3,playback::Adaptive::used(chip/33.3,engine*.95/33.3,waiting,late),0,false);
        return set;
    };
    assert(after(3.8,32.9,4,0,10)==2 && after(3.8,32.9,2,0,60)==2 && after(3.8,40,4,0,60)==2);
    assert(after(3.8,32.9,0,0,10)==1 && after(3.8,32.9,1,0,10)==1 && after(3.8,32.9,4,1,10)==1);
    // The graphics chip counts as before, and so does an engine with time to spare.
    assert(after(32,20,4,0,10)==1 && after(3.8,10,4,0,31)==3);
    // Pictures in between by themselves, as timed at 720p on an M1 Pro (1 January): each takes about 20 ms, a little longer than it is from one call of the
    // clock to the next, and now and then a quarter more. None of the film's own may be left out for that, and each picture shows at its moment.
    {
        struct Seen { int lost=0, late=0, shown=0, alone=0, ended=0; };     // `ended`: of twenty
        // How much of those 20 ms one takes, the time from one call to the next and from one refresh of the screen to the next, and how the film's pictures
        // are taken: `turn`, or by the time alone. They begin after a second, and the film is paused for one after ten.
        const auto fills=[](double fps,double rate,double part,double call,double refresh,bool inTurn=true) {
            const double times[]={.0198,.0191,.0182,.0205,.0184,.0182,.0201,.0222,.0176,.0256,.0199,.0215}, length=1/fps/rate;
            Seen seen;
            for (int phase=0;phase<20;++phase) {
                std::deque<double> ready;       // their places, in pictures of the film
                double done=INFINITY, usual=.02*part, before=-INFINITY, began=0;
                playback::Smoother rule;
                bool ends=false;
                int taken=-1, made=0;
                for (int k=0;k*call<20 && !ends;++k) {
                    const double now=k*call+phase*length/20, screen=now+call;
                    const bool fills=now>1 && !(now>10 && now<11);
                    rule.plays(fills);
                    if (fills && std::floor(now)!=std::floor(now-call)) ends=rule.goes();
                    if (done<=now) { ready.push_back(taken-.5); ready.push_back(taken); done=INFINITY; }
                    if (!fills) began=now;
                    const double due=screen+.006+(fills ? playback::Smoother::lead(usual,length,call) : 0);
                    if (std::isinf(done) && (int)ready.size()<(fills ? playback::Smoother::Room : 2)) {
                        const auto place=[&](double at) { return (int)std::floor(at/length+1e-6); };
                        const int next=place(fills && inTurn && taken>=0 ? playback::Smoother::turn(due,taken*length,length,screen,[&](double at) { return place(at)>taken; }) : due);
                        if (next>taken) {
                            const bool left=taken>=0 && next>taken+1;
                            if (left) seen.lost+=next-taken-1;
                            const bool alone=playback::Smoother::alone(due,next*length,call);
                            seen.alone+=alone && now>began+1;
                            if (fills) rule.missed+=(left ? next-taken-1 : 0)+(alone ? .5 : 0);
                            if (left || !fills || alone) ready.push_back(next);
                            else { const double took=times[made++%12]*part; usual+=(took-usual)*.1; done=now+took; ends|=rule.goes(usual,length,call); }
                            taken=next;
                        }
                    }
                    if (ready.empty()) continue;
                    // It is handed over with its moment, or shows as soon as it can. Never two at the same refresh.
                    const double moment=ready.front()*length, at=std::max(std::ceil(std::max(screen+.006,moment)/refresh-.001)*refresh,before+refresh);
                    ready.pop_front(); before=at;
                    if (now>began+1) { ++seen.shown; seen.late+=at-moment>refresh*1.5; }
                }
                seen.ended+=ends;
            }
            return seen;
        };
        // On a Mac the clock comes 60 times for them. With more to do in a second the engine is quicker: 16 ms at 30 a second.
        for (const auto &[fps,rate,part,refresh] : {std::tuple{24.,1.,1.,1/120.},{25.,1.,1.,1/120.},{30.,1.,.8,1/120.},{12.,1.,1.,1/120.},{24.,.5,1.,1/120.},{24.,.25,1.,1/120.},{24.,1.,1.,1/60.}}) {
            const Seen seen=fills(fps,rate,part,1/60.,refresh);
            std::printf("%.0f a second at %.2fx, with pictures in between: %d of the film's own left out, %d of %d late, %d without one before it\n",fps,rate,seen.lost,seen.late,seen.shown,seen.alone);
            assert(!seen.lost && seen.late*100<seen.shown && seen.alone*100<seen.shown && !seen.ended);
        }
        // By the time alone some are passed over each time they begin.
        std::printf("By the time alone %d left out at 40 beginnings\n",fills(24,1,1,1/60.,1/120.,false).lost);
        assert(fills(24,1,1,1/60.,1/120.,false).lost>=40);
        // An iPad's clock comes 120 or 60 times for them, and 40, 30 or 24 times where the system holds it back. They only stay where nothing is left out for
        // them, whatever one takes there.
        for (double fps : {12.,15.,24000/1001.,25.,30000/1001.,48.,50.,60.}) {
            std::printf("In between %.2f a second on an iPad, where %.0f calls are asked for. With ",fps,playback::screenRange(fps*2,120,true,true).best);
            for (double clock : {120.,60.,40.,30.,24.}) {
                int longest=0;
                for (int ms=4;ms<60;++ms) {
                    const Seen seen=fills(fps,1,ms/20.1,1/clock,1/120.);
                    if (!playback::Smoother::fits(ms/1000.,1/fps,1/clock)) { if (ms>longest+1) assert(seen.ended==20); continue; }
                    assert(!seen.lost && seen.late*20<seen.shown && seen.alone*50<seen.shown && !seen.ended);
                    longest=ms;
                }
                std::printf("%s%.0f calls: %s",clock==120 ? "" : ", ",clock,longest ? ("up to "+std::to_string(longest)+" ms").c_str() : "none");
            }
            std::printf("\n");
        }
        // At 30 a second one that takes 20 ms fits as well as at 24, and so does the longest of them. At one and a half times the speed there are more pictures
        // than the clock comes, and on an iPad there aren't. At double speed they are too slow for both.
        const auto fits=[](double made,double a_second,double clock) { return playback::Smoother::fits(made/1000,1/a_second,1/clock); };
        assert(fits(20,24,60) && fits(24,24,60) && fits(20,25,60) && fits(20,30,60) && fits(24,30,60) && fits(24,30000/1001.,60) && fits(24,30,59.94) && fits(40,12,60));
        assert(!fits(30,24,60) && !fits(30,30,60) && !fits(13,36,60) && fits(18,36,120) && !fits(20,48,60) && !fits(20,48,120) && !fits(20,60,120));
        // The first one and a clock that is still slow after a pause are no reason.
        playback::Smoother begins, slow;
        for (int i=0;i<60;++i) assert(!begins.goes(i%20 ? .02 : .09,1/24.,i%20==7 ? .1 : 1/60.));
        for (int i=0;i<7;++i) assert(!slow.goes(.03,1/24.,1/60.));
        assert(slow.goes(.03,1/24.,1/60.));
        // What can't be kept up with goes after three seconds, and one left out each second is too much as well. A jump, or something that is busy now and
        // then, is no reason, nor is anything from before a pause or at another speed.
        const auto after=[](auto missed) {
            playback::Smoother one;
            for (int i=1;i<=60;++i) { one.plays(1); one.missed+=missed(i); if (one.goes()) return i; }
            return 0;
        };
        assert(after([](int) { return 4; })==3 && after([](int i) { return i%2*4; })<=7 && after([](int) { return 1; })==14);
        assert(!after([](int i) { return i%7==5 ? 20 : 0; }) && !after([](int i) { return i==9 || i==10; }));
        playback::Smoother paused;
        for (int i=0;i<60;++i) { paused.plays(i%3 ? 1 : 0); paused.missed+=3; assert(!paused.goes()); }
        // In its turn: the next one where two are due, the one after it where the film itself has none between, and where the film is when it is far away.
        const auto any=[](double) { return true; };
        const auto gap=[](double at) { return at>=10+2/24.; };
        assert(playback::Smoother::turn(10.05,10,1/24.,10,any)==10.05 && std::fabs(playback::Smoother::turn(10.1,10,1/24.,10.02,any)-10-1.5/24)<1e-9);
        assert(playback::Smoother::turn(10.12,10,1/24.,10.04,gap)>=10+2/24. && playback::Smoother::turn(10.2,10,1/24.,10.09,any)==10.2 && playback::Smoother::turn(5,NAN,1/24.,5,any)==5);
    }
    // Pictures in between beside the network for anime. How long the network takes by itself and with them, how long one in between takes, and the time from one
    // picture of the film to the next. After how many seconds they go, -1 for never begun and 0 for never, and which of the sets is used then.
    struct Ends { int after, set; };
    const auto both=[](double alone,double busy,double between,double length,int left=0) {
        playback::Between rule; playback::Adaptive sets; Ends ends{playback::Between::hopeless(alone,length) ? -1 : 0,2};
        for (int i=1;i<=60;i++) {
            const bool fills=!ends.after;
            const double all=playback::Between::used(busy,between,length);
            if (fills && rule.goes(all,playback::Between::most(length),left,false)) ends.after=i;
            // As long as they are too much, nothing is taken from the network for it.
            if (fills && all>playback::Between::most(length)) continue;
            const double usage=fills ? (busy+between/2)*2/length : alone/length;
            ends.set=sets.choose(ends.set,2,playback::Adaptive::used(.2,usage*.95,fills ? 2 : 4,0),0,false);
        }
        return ends;
    };
    // An M1 Pro: 720p isn't even tried, and where it has to be tried they go at once or after a second look. The whole set stays.
    const double usual=1000/24.;
    for (const auto &[ends,at] : {std::pair{both(26.8,22.5,11.5,usual),-1},{both(24.4,18,17,usual),-1},{both(17.9,15.5,9,usual),2},{both(17.9,15.5,9,usual,4),1},{both(23,22,11,usual),1},{both(17,15,8.3,1000/30.),1}})
        assert(ends.after==at && ends.set==2);
    // Twice as fast, or with more time for each picture: both stay, and so does the set. The network by itself is slower then, which says nothing.
    for (const Ends &ends : {both(14,11.5,6,usual),both(8.5,7.5,4.2,1000/30.),both(34,23,17.5,1000/12.),both(17.5,14.5,8.5,1000/18.)}) assert(ends.after==0 && ends.set==2);
    // At half speed there is time for both at 720p, and then the whole set stays as well. The network takes 24 ms there and one in between 19.
    const double near=1e-9;
    assert(std::abs(playback::timeFor(24,1,false,false)-usual)<near && std::abs(playback::timeFor(24,2,true,true)-usual/4)<near && std::abs(playback::timeFor(24,0,true,true)-usual/2)<near);
    assert(std::abs(playback::timeFor(24,.5,true,false)-usual/2)<near && std::abs(playback::timeFor(24,.5,true,true)-usual)<near && std::abs(playback::timeFor(0,1,false,false)-usual)<near);
    const auto slower=[&](double rate) {
        playback::Between rule; playback::Adaptive sets; int set=2; bool fills=true;
        for (int i=0;i<60;i++) {
            const double all=playback::Between::used(24,19,usual/rate), most=playback::Between::most(usual/rate);
            if (fills && rule.goes(all,most,0,false)) fills=false;
            if (fills && all>most) continue;
            set=sets.choose(set,2,playback::Adaptive::used(.2,(fills ? 24+19/2. : 24)*.95/playback::timeFor(24,rate,fills,fills),2,1),0,false);
        }
        return std::pair{fills,set};
    };
    assert((slower(.5)==std::pair{true,2}) && (slower(.25)==std::pair{true,2}) && (slower(1)==std::pair{false,2}));
    // A little too much as the film begins, with nothing left out, may still come right. It ends where it doesn't.
    playback::Between begins,stays;
    for (int i=0;i<3;i++) assert(!begins.goes(.85,.8,0,false) && !stays.goes(.85,.8,1,false));
    assert(!begins.goes(.72,.8,0,false) && !begins.goes(.85,.8,0,false) && stays.goes(.85,.8,0,false));
    // What went well isn't given up for three bad seconds, and heat takes it after two.
    playback::Between well;
    for (int i=0;i<5;i++) assert(!well.goes(.6,.8,0,false));
    for (int i=0;i<3;i++) assert(!well.goes(3,.8,20,false));
    assert(!well.goes(.6,.8,0,false) && !well.goes(.6,.8,0,true) && well.goes(.6,.8,0,true));
    // Going well at half speed says nothing about normal speed, where they go at the first look. What already went well at normal speed still counts after it.
    playback::Between slow, known;
    for (int i=0;i<6;i++) assert(!known.goes(.6,.8,0,false));
    for (int i=0;i<60;i++) assert(!slow.goes(.75,.85,0,false,true) && !known.goes(.4,.85,0,false,true));
    assert(slow.goes(1.49,.8,0,false) && !known.goes(1.49,.8,0,false));
    // What has to stay free is about as long for every film, so a slow one may use more of its time.
    assert(playback::Between::most(1000/30.)<.77 && std::abs(playback::Between::most(usual)-.808)<.001 && playback::Between::most(1000/12.)==.85 && playback::Between::most(1000/120.)==.5);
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
    // Something else has the neural engine. What was made ahead is used up, and then the film goes on without the network, and with it again afterwards.
    // `stock` is how many pictures are in hand with those that the engine has, and it takes two at once. A turn is from sharp to soft or back, and there
    // should be few of them.
    struct Seen { int lost=0, without=0, turns=0; };
    const auto plays=[](double fps,int stock,bool passes,auto took) {
        playback::Held held;
        struct One { long picture; double handed, done; bool passed; };
        std::deque<One> engine, ready;
        std::deque<double> last;
        const double begun=100;
        double delay=0, engineFree=0;
        long next=0, shown=-1;
        bool plain=false;
        Seen all;
        for (double time=begun;time<begun+40;time+=1/120.) {
            while (!engine.empty() && engine.front().done<=time) {
                last.push_back(playback::counted((engine.front().done-engine.front().handed)*1000,delay*1000)/1000);
                if (last.size()>11) last.pop_front();
                std::vector<double> sorted(last.begin(),last.end());
                std::sort(sorted.begin(),sorted.end());
                delay=0;
                for (size_t i=sorted.size()/3;i<sorted.size()-sorted.size()/3;i++) delay+=sorted[i]/(double)(sorted.size()-sorted.size()/3*2);
                if (!engine.front().passed) ready.push_back(engine.front());
                engine.pop_front();
            }
            if (passes && held.goesOn(time,engine.empty() ? 0 : time-engine.front().handed,delay,(int)ready.size()))
                for (One &one : engine) if (!one.passed) { one.passed=true; ready.push_back(one); }
            const bool past=passes && held.on;
            // The next one that isn't over yet, as `nextAfter` has it, looked for earlier by as long as the engine takes.
            const double film=(time-begun-.3)*fps;
            next=std::max(next,(long)std::floor(film+delay*fps));
            if ((past || engine.size()<2) && (long)ready.size()+(past ? 0 : (long)engine.size())<stock && next<film+stock) {
                if (past) ready.push_back({next,time,time,true});
                else {
                    engineFree=std::max(engineFree,time)+took(time-begun);
                    engine.push_back({next,time,engineFree,false});
                }
                next++;
            }
            while (ready.size()>1 && ready[1].picture<=film) ready.pop_front();
            if (!ready.empty() && ready.front().picture<=film && ready.front().picture>shown) {
                if (shown>=0) all.lost+=(int)(ready.front().picture-shown-1);
                shown=ready.front().picture;
                all.without+=ready.front().passed; all.turns+=ready.front().passed!=plain; plain=ready.front().passed;
                ready.pop_front();
            }
        }
        return all;
    };
    for (double fps : {24.,30.}) for (int stock : {2,5,7}) {
        // As it was with Genmoji: twice, ten seconds apart, for .74 s.
        const auto genmoji=[](int &times) { return [&times](double at) { if (at<(times ? 19 : 9) || times>1) return .03; ++times; return .77; }; };
        int one=0, two=0;
        const Seen before=plays(fps,stock,false,genmoji(one)), now=plays(fps,stock,true,genmoji(two));
        // An engine that goes on, and now and then takes three times as long, has nothing taken away.
        const Seen calm=plays(fps,stock,true,[](double at) { return std::fmod(at,3)<.04 ? .09 : .03; });
        // One that is slow for ten seconds, with a third of the pictures that are needed, doesn't make the film soft and sharp in turn.
        const Seen slow=plays(fps,stock,true,[](double at) { return at>10 && at<20 ? .12 : .03; });
        // Five times in three seconds, while macOS looked through photos (1 January): the film is soft for a few seconds then, not for half a minute.
        int often=0;
        const Seen photos=plays(fps,stock,true,[&often](double at) { if (often<5 && at>10+often*.6) { ++often; return .23; } return .03; });
        assert(photos.without<6*fps && photos.turns<=12);
        // And one that doesn't come back for a long time.
        int three=0;
        const Seen gone=plays(fps,stock,true,[&three](double at) { return at>10 && !three++ ? 12 : .03; });
        // At the very start, with hardly a picture before it to go by.
        for (double from : {.3,.35,.4,.5}) {
            int begins=0;
            const Seen start=plays(fps,stock,true,[&begins,from](double at) { return at>from && !begins++ ? .77 : .03; });
            assert(start.lost<=3 && start.turns<=3);
        }
        std::printf("%.0f a second, %d in hand, the engine held twice: %d left out before, %d now, %d without the network. Slow: %d left out, %d turns. Away for 12 s: %d left out\n",fps,stock,
            before.lost,now.lost,now.without,slow.lost,slow.turns,gone.lost);
        assert(before.lost>=15 && now.lost<=2 && now.without>30 && now.without<60 && now.turns==4);
        assert(!calm.without && slow.turns<=10 && gone.lost<=2 && gone.turns==2);
    }
    assert(playback::counted(740,0)==100 && playback::counted(740,25)==75 && playback::counted(40,25)==40);
    {
        playback::Held one;
        // Not while there are pictures in hand, nor where the engine is always slow.
        assert(!one.goesOn(100,.2,.03,2) && !one.goesOn(100,.2,.09,0) && !one.goesOn(100,.09,.01,0) && one.goesOn(100,.2,.03,1));
        // Until all of them are back. Soon again: then for half a second more.
        assert(one.goesOn(101,.7,.03,5) && !one.goesOn(101.1,0,.03,5) && one.goesOn(102,.2,.03,0) && one.goesOn(102.1,0,.03,5) && one.goesOn(102.5,0,.03,5) && !one.goesOn(102.7,0,.03,5));
        assert(one.goesOn(200,.2,.03,0) && !one.goesOn(200.1,0,.03,5));
    }
    // After a jump it goes on from there, and while the film stands still only the picture that shows is wanted.
    const auto always=[](double) { return true; };
    playback::Ahead there;
    assert(there.next(50,24,1,always)==50);
    there.taken=50;
    assert(there.next(60,24,1,always)==60 && there.next(20,24,1,always)==20 && there.next(50,24,0,always)==50);
    assert(std::fabs(there.next(50,24,1,always)-50-1.5/24)<1e-9 && std::isnan(there.next(50,24,1,[](double) { return false; })));
}
