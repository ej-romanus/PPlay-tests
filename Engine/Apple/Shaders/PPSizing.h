#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <vector>

// How a film with more dots than the screen is made smaller. A sinc cut off by Kaiser's window lets through 99% of the finest detail that
// the screen can show, where Mitchell kept 78% and the plain way of players 89% (28 December, five films in 4K). With a reach of 4 it was 98%.
namespace sizing {

inline double bessel(double x) {
    double sum=1, part=1;
    for (int k=1;k<20;k++) { part*=(x/2/k)*(x/2/k); sum+=part; }
    return sum;
}
// How much a dot counts that is so many dots of the screen away.
inline double kaiser(double x,double reach) {
    x=std::fabs(x);
    if (x>=reach) return 0;
    const double at=M_PI*1.04*x;
    return (at<1e-4 ? 1 : std::sin(at)/at)*bessel(4*std::sqrt(1-x/reach*(x/reach)));
}
// The same, closer to a sinc that never ends: waves that were fitted to films (29 December, 55 pictures in 4K). With as many dots as Kaiser's window
// takes, what is left of the difference halves for light. Only as far as they were fitted for, which is every film up to twice as large as the
// screen has. For a larger one, and for other lengths, it is Kaiser's.
inline double fitted(double x,double reach) {
    static constexpr double Light[]={.08327692,.16802312,.16470869,.16945526,.16259465,.17328906,.08348217,-.00664444},
        Colour[]={.12479903,.25575259,.24089960,.26471258,.12201845,-.01013610,.00499391,-.00188000};
    const double *waves=std::fabs(reach-6)<1e-6 ? Light : std::fabs(reach-4)<1e-6 ? Colour : nullptr;
    if (!waves) return kaiser(x,reach);
    x=std::fabs(x);
    if (x>=reach) return 0;
    double sum=0;
    for (int k=0;k<8;k++) sum+=waves[k]*std::cos(M_PI*k*x/reach);
    return sum;
}
// Six dots of the screen, and up to forty-eight of the film (covers down to ratio 0.083 at LightReach 4, e.g. 4K in a 320 px window).
constexpr double Reach=6, Most=48;
// The eye adds up light, and the numbers that a film is stored in are not light: halfway between a black and a white one is a grey that is much
// too dark. So brightness is made into light first and back afterwards. Beside a 4K screen of the same size that is what was still visible, above
// all in HDR, where the worst of twelve films went from 9.76 to 9.89 of 10 (30 December, ColorVideoVDP). There Kaiser's window with a reach of 4 is
// as good as with 6, and the fitted waves are not better.
constexpr double LightReach=4;
// How much is taken back of what goes beyond the dots around it.
constexpr float Held=.5, LargerHeld=.8;

// Exact interpolating Lanczos for enlarging: 1 at the dot itself and 0 at every other, so detail stays crisp without shifting or ringing.
inline double lanczos(double x,double reach=3) {
    x=std::fabs(x);
    if (x<1e-4) return 1;
    if (x>=reach) return 0;
    x*=M_PI;
    return reach*std::sin(x)*std::sin(x/reach)/(x*x);
}

// A dot that lies on one of the film's may come out a hair beside it, and must not count as between two for that.
constexpr double Hair=1e-4;

// For each dot of the smaller picture in one direction: where the dots begin that go into it, between which of them it has to stay (so that
// edges get no halos), and what each of them counts. The first three are whole numbers.
struct Line { int taps; std::vector<float> numbers; };

// The film has so many dots, and the picture so many, which are `step` dots of the film apart. The first is at `begin`, which may be between two.
// There may even be more dots than the film has, as with colour, of which it has half as many.
inline Line smaller(int length,int count,double step,double begin,double most=Reach,bool light=false) {
    const double wide=std::max(1.,step), reach=std::min(most*wide,Most);
    Line line={std::min((int)std::floor(2*reach)+1,length),{}};
    const int row=line.taps+3, last=length-1;
    line.numbers.resize((size_t)count*row);
    std::vector<double> parts(line.taps);
    auto inside=[&](int at) { return std::min(std::max(at,0),last); };
    for (int at=0;at<count;at++) {
        const double centre=begin+at*step;
        const int from=(int)std::ceil(centre-reach), start=std::min(std::max(from,0),last+1-line.taps);
        std::fill(parts.begin(),parts.end(),0);
        double total=0;
        // Beyond the film its edge goes on, so that counts more often.
        for (int i=from;i<=centre+reach;i++) {
            const double share=light ? kaiser((i-centre)/wide,reach/wide) : fitted((i-centre)/wide,reach/wide);
            parts[std::min(std::max(inside(i)-start,0),line.taps-1)]+=share; total+=share;
        }
        float *own=&line.numbers[(size_t)at*row];
        const int half=std::max(1,(int)std::ceil(.5*wide));
        const int32_t places[]={start,inside((int)std::floor(centre+Hair)-half),inside((int)std::ceil(centre-Hair)+half)};
        std::memcpy(own,places,sizeof(places));
        for (int i=0;i<line.taps;i++) own[3+i]=(float)(parts[i]/total);
    }
    return line;
}
// The same when a picture gets larger (step <= 1): Lanczos of three dots, staying between the two dots on either side so edges get no halos.
inline Line larger(int length,int count,double step,double begin,double reach=3) {
    Line line={std::min((int)(2*reach),length),{}};
    const int row=line.taps+3, last=length-1;
    line.numbers.resize((size_t)count*row);
    std::vector<double> parts(line.taps);
    auto inside=[&](int at) { return std::min(std::max(at,0),last); };
    for (int at=0;at<count;at++) {
        const double centre=begin+at*step;
        const int from=(int)std::floor(centre)-(int)reach+1, start=std::min(std::max(from,0),last+1-line.taps);
        std::fill(parts.begin(),parts.end(),0);
        double total=0;
        for (int i=from;i<from+(int)(2*reach);i++) {
            const double share=lanczos(i-centre,reach);
            parts[std::min(std::max(inside(i)-start,0),line.taps-1)]+=share; total+=share;
        }
        float *own=&line.numbers[(size_t)at*row];
        const int32_t places[]={start,inside((int)std::floor(centre+Hair)),inside((int)std::ceil(centre-Hair))};
        std::memcpy(own,places,sizeof(places));
        for (int i=0;i<line.taps;i++) own[3+i]=(float)(parts[i]/total);
    }
    return line;
}
// As many dots as the film has, each on its own: nothing changes.
inline Line same(int length) {
    Line line={1,std::vector<float>((size_t)length*4)};
    for (int at=0;at<length;at++) {
        const int32_t places[]={at,std::max(at-1,0),std::min(at+1,length-1)};
        std::memcpy(&line.numbers[(size_t)at*4],places,sizeof(places));
        line.numbers[(size_t)at*4+3]=1;
    }
    return line;
}

}
