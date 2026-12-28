#pragma once
#include <algorithm>
#include <cmath>
#include <map>
#include <vector>

// Who does how much of a picture. The neural engine restores its lower part, and the graphics chip the rest of it and all that follows.
// Both should be done at the same time.
struct PPShares {
    // Milliseconds for each share that the neural engine has had. That is always about the same, from one film to the next, but it can
    // jump from one share to another. What the graphics chip takes goes with all that other programs do on it.
    std::map<double,double> engine;

    double known(double share) const {
        for (const auto &[each,took]:engine) if (std::fabs(each-share)<.005) return took;
        return 0;
    }
    // The share with which a picture would be ready soonest, or the one in use while no other is clearly better or there is time enough.
    // drawn and beside: what the graphics chip and the neural engine took lately. part: how much of the shaders' work can be shared.
    double better(double share,double drawn,double beside,double part,double calm,const std::vector<double> &shares) {
        for (auto each=engine.begin();each!=engine.end();) each=std::fabs(each->first-share)<.005 ? engine.erase(each) : std::next(each);
        engine[share]=beside;
        const double now=std::max(drawn,beside), all=drawn/(1-part*share);
        double best=share, then=now;
        for (double each:shares) {
            const double took=known(each), other=std::max(took>0 ? took : beside*each/share*1.03,all*(1-part*each));
            if (other<then) { best=each; then=other; }
        }
        return now>calm && then<now*.92 ? best : share;
    }

    double leans=0, since=0;            // the share that would be better, and since when
    double changed=-1e9, until=-1e9;    // when it was changed last, and until when it stays
    int times=0;
    // Whether to go over to that one now. Others may only be busy for a moment, as while a menu is open over the film. So it has to be
    // better for two seconds in a row where pictures come late or soon will, and for ten where nobody would see a difference. The more
    // often it was changed, the longer it stays.
    bool goes(double share,double wanted,double time,bool urgent) {
        if (wanted==share) { leans=0; return false; }
        if (!(leans>0 && (wanted>share)==(leans>share))) since=time;
        leans=wanted;
        if (time-since<(urgent ? .9 : 9.5) || (time<until && !(urgent && time-changed>8))) return false;
        leans=0; changed=time; until=time+std::min(60,2<<std::min(times++,5));
        return true;
    }
    void clear() { *this=PPShares(); }
};
