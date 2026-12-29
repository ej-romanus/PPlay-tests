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
// Six dots of the screen, and never more than twelve of the film.
constexpr double Reach=6, Most=12;

// For each dot of the smaller picture in one direction: where the dots begin that go into it, between which of them it has to stay (so that
// edges get no halos), and what each of them counts. The first three are whole numbers.
struct Line { int taps; std::vector<float> numbers; };

// The film has so many dots, and the picture so many, which are `step` dots of the film apart. The first is at `begin`, which may be between two.
inline Line smaller(int length,int count,double step,double begin,double most=Reach) {
    const double reach=std::min(most*step,Most);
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
            const double share=kaiser((i-centre)/step,reach/step);
            parts[std::min(std::max(inside(i)-start,0),line.taps-1)]+=share; total+=share;
        }
        float *own=&line.numbers[(size_t)at*row];
        const int32_t places[]={start,inside((int)std::floor(centre)-1),inside((int)std::ceil(centre)+1)};
        std::memcpy(own,places,sizeof(places));
        for (int i=0;i<line.taps;i++) own[3+i]=(float)(parts[i]/total);
    }
    return line;
}

}
