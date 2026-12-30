#pragma once
#include <cstdint>
#include <initializer_list>
#include <string>
#include <vector>

// Takes a network apart for the neural engine. Each piece of the picture goes through all layers alone, so that what lies between two
// layers stays in the engine's own memory. A model's file is a protobuf message (Model.proto and NeuralNetwork.proto of coremltools),
// and this is all of that format that it takes.
namespace pieces {
using Bytes=std::string;

inline void number(Bytes &to,uint64_t n) { for (;n>127;n>>=7) to+=(char)(n|128); to+=(char)n; }
inline void add(Bytes &to,int field,const Bytes &what) { number(to,(uint64_t)field<<3|2); number(to,what.size()); to+=what; }
inline Bytes numbers(std::initializer_list<int> all) { Bytes made; for (int n:all) number(made,n); return made; }

// Each part of a message: all of it, and what is in it where that has a length.
struct Field { int id; Bytes all, inside; };
inline bool read(const Bytes &from,std::vector<Field> &to) {
    size_t at=0;
    auto next=[&](uint64_t &n) {
        n=0;
        for (int by=0;at<from.size() && by<64;by+=7) { const uint8_t b=from[at++]; n|=(uint64_t)(b&127)<<by; if (b<128) return true; }
        return false;
    };
    while (at<from.size()) {
        const size_t begin=at;
        uint64_t key=0, n=0;
        if (!next(key)) return false;
        size_t inside=at;
        if ((key&7)==0) { if (!next(n)) return false; }
        else if ((key&7)==2) { if (!next(n) || n>from.size()-at) return false; inside=at; at+=n; }
        else if ((key&7)==1 || (key&7)==5) at+=(key&7)==1 ? 8 : 4;
        else return false;
        if (at>from.size()) return false;
        to.push_back({(int)(key>>3),from.substr(begin,at-begin),from.substr(inside,at-inside)});
    }
    return true;
}

enum { Name=1, Input=2, Output=3, ConcatND=980, SliceStatic=995, Layers=1, Network=500 };
inline Bytes layer(const Bytes &name,const std::vector<Bytes> &from,int kind,const Bytes &about) {
    Bytes made;
    add(made,Name,name);
    for (const Bytes &each:from) add(made,Input,each);
    add(made,Output,name); add(made,kind,about);
    return made;
}
struct Span { int begin, end; };
inline Bytes part(const Bytes &name,const Bytes &from,Span rows,Span dots) {
    Bytes about;
    add(about,1,numbers({0,0,rows.begin,dots.begin})); add(about,2,numbers({0,0,0,0}));
    add(about,3,numbers({1,3,rows.end,dots.end})); add(about,4,numbers({0,0,0,0}));
    add(about,5,numbers({1,1,1,1})); add(about,6,numbers({0,0,0,0}));
    return layer(name,{from},SliceStatic,about);
}
inline Bytes join(const Bytes &name,const std::vector<Bytes> &from,int axis) { return layer(name,from,ConcatND,numbers({1<<3,axis})); }

// What a piece sees of its neighbours: a dot for each layer.
constexpr int Beside=8;
// Two pieces side by side, and as few below each other as is quick. On an M1 Pro each row takes up to a tenth longer once a piece has
// more than 976 by 352 dots (measured 27 December 2026), and more pieces than that needs take up to 5% longer too.
inline int below(int width,int height) { return (width/2+Beside)*(height/2+Beside)<=345000 ? 2 : 3; }

// The same network for a picture of this size, in so many rows of two pieces. Nothing if it can't be read.
inline Bytes cut(const Bytes &model,int width,int height,int rows) {
    std::vector<Field> all, network, layer;
    if (!read(model,all)) return {};
    Bytes made, inside;
    for (const Field &each:all) if (each.id!=Network) made+=each.all; else if (!read(each.inside,network)) return {};
    if (network.empty()) return {};
    for (const Field &each:network) if (each.id!=Layers) inside+=each.all;
    std::vector<Bytes> lines;
    auto place=[](int size,int k,int of) { return k==of ? size : (size*k/of+4)/8*8; };
    // What a piece sees of the picture, and what of that is its own.
    auto seen=[](Span own,int size) { return Span{own.begin ? own.begin-Beside : 0,own.end==size ? size : own.end+Beside}; };
    auto within=[](Span own,Span film) { return Span{own.begin-film.begin,own.end-film.begin}; };
    for (int y=0;y<rows;y++) {
        std::vector<Bytes> line;
        for (int x=0;x<2;x++) {
            const Bytes tail=" "+std::to_string(y)+std::to_string(x);
            const Span down={place(height,y,rows),place(height,y+1,rows)}, across={place(width,x,2),place(width,x+1,2)};
            const Span above=seen(down,height), left=seen(across,width);
            add(inside,Layers,part("film"+tail,"film",above,left));
            for (const Field &each:network) if (each.id==Layers) {
                layer.clear();
                if (!read(each.inside,layer)) return {};
                Bytes own;
                for (const Field &f:layer) if (f.id==Name || f.id==Input || f.id==Output) add(own,f.id,f.inside+tail); else own+=f.all;
                add(inside,Layers,own);
            }
            line.push_back("own"+tail);
            add(inside,Layers,part(line.back(),"larger"+tail,within(down,above),within(across,left)));
        }
        lines.push_back("line "+std::to_string(y));
        add(inside,Layers,join(lines.back(),line,3));
    }
    add(inside,Layers,join("larger",lines,2));
    add(made,Network,inside);
    return made;
}
}
