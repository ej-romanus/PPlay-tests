#pragma once
#include <cstdint>
#include <string>
#include <vector>

// Reads a shader that was written for mpv and translates it to Metal, so that Apple's player can use the viewer's own
// files too. The format is libplacebo's: https://libplacebo.org/custom-shaders/. Has no part of Apple's in it, and is
// tested on Linux as well.
namespace shaders {

// Numbers that a shader looks up, such as a table of colours. Four half floats to a dot.
struct Table {
    std::string name;
    int size[3]={1,1,1}, sides=2;
    bool nearest=false, repeats=false;
    std::vector<uint8_t> halves;
};
struct Pass {
    // Where in the picture's way it steps in, as SMPVMetalGraph names the stages.
    std::vector<std::string> hooks;
    std::vector<std::string> binds;
    std::string save, about, when, width, height;
    int components=0;               // 0 for what the stage has
    int block[4]={8,8,8,8};         // the dots that a group makes, and its threads
    double shift[2]={0,0};          // how far it moves the picture, in dots of what it makes
    std::string body, metal;
    bool computes=false;
};
struct File {
    std::vector<Pass> passes;
    std::vector<Table> tables;
    std::string problem;            // why Apple's player can't use it, in words for the viewer
    bool alwaysNeedsMPV=false;      // it is a good shader, but only mpv can run it
};

// The kernels are called name_0, name_1 and so on, in the order of the passes.
File read(const std::string &text);
// The GLSL of one pass as a whole program, for the compiler.
std::string program(const File &file,const Pass &pass);
// Fills in the Metal source of every pass, or says why it can't. Takes up to a few seconds.
void translate(File &file,const std::string &name);

}
