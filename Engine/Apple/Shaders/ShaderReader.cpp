#include "ShaderReader.h"
#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <map>
#include <regex>
#include <sstream>
#include <shaderc/shaderc.h>
#include "spirv_cross_c.h"

namespace shaders {
namespace {

const char *Broken="The file is damaged or isn’t complete.";

std::string trimmed(const std::string &s) {
    const auto from=s.find_first_not_of(" \t\r\n"), to=s.find_last_not_of(" \t\r\n");
    return from==std::string::npos ? "" : s.substr(from,to-from+1);
}
std::vector<std::string> words(const std::string &s) {
    std::istringstream in(s);
    std::vector<std::string> all;
    for (std::string w;in>>w;) all.push_back(w);
    return all;
}
bool starts(const std::string &s,const char *with) { return s.rfind(with,0)==0; }
void replace(std::string &s,const std::string &from,const std::string &to) {
    for (size_t at=0;(at=s.find(from,at))!=std::string::npos;at+=to.size()) s.replace(at,from.size(),to);
}
// Whether a name is used, and not only as a part of another.
bool uses(const std::string &body,const char *name) { return std::regex_search(body,std::regex("\\b"+std::string(name)+"\\b")); }

uint16_t half(float value) {
    uint32_t bits;
    memcpy(&bits,&value,4);
    const uint16_t sign=(bits>>16)&0x8000;
    const int exponent=int((bits>>23)&255)-112;
    uint32_t rest=bits&0x7fffff;
    if (exponent>=31) return sign|(((bits>>23)&255)==255 && rest ? 0x7e00 : 0x7c00);
    if (exponent<-10) return sign;
    if (exponent<=0) {
        rest|=0x800000;
        const int by=14-exponent;
        const uint32_t kept=rest>>by, lost=rest&((1u<<by)-1), middle=1u<<(by-1);
        return sign|uint16_t(kept+(lost>middle || (lost==middle && (kept&1))));
    }
    const uint32_t kept=(uint32_t(exponent)<<10)|(rest>>13), lost=rest&0x1fff;
    return sign|uint16_t(std::min<uint32_t>(0x7c00,kept+(lost>0x1000 || (lost==0x1000 && (kept&1)))));
}

int digit(char c) { return c>='0' && c<='9' ? c-'0' : c>='a' && c<='f' ? c-'a'+10 : c>='A' && c<='F' ? c-'A'+10 : -1; }

// Whatever a table is stored as, half floats hold it: they are exact for eight bits and nearly so for sixteen.
bool fill(Table &table,const std::string &format,const std::string &hex) {
    static const std::regex shape("^(r|rg|rgb|rgba)(8|16|32)(s|f|hf)?$");
    std::smatch m;
    if (!std::regex_match(format,m,shape)) return false;
    const int parts=(int)m[1].length(), bits=std::stoi(m[2]);
    const std::string kind=m[3];
    // "16f" is kept as 16 bits, but written down in the file as 32.
    const int stored=kind=="f" ? 4 : bits/8;
    if ((kind=="hf" && bits!=16) || (kind=="f" && bits==8) || (kind.empty() && bits==32) || (kind=="s" && bits==32)) return false;
    std::vector<uint8_t> raw;
    raw.reserve(hex.size()/2);
    int first=-1;
    for (char c:hex) {
        if (isspace((unsigned char)c)) continue;
        const int d=digit(c);
        if (d<0) return false;
        if (first<0) first=d; else { raw.push_back(uint8_t(first<<4|d)); first=-1; }
    }
    const size_t dots=size_t(table.size[0])*table.size[1]*table.size[2];
    if (first>=0 || raw.size()!=dots*parts*stored) return false;
    table.halves.resize(dots*8);
    auto out=reinterpret_cast<uint16_t *>(table.halves.data());
    const uint8_t *in=raw.data();
    for (size_t i=0;i<dots;i++) for (int p=0;p<4;p++) {
        uint16_t value=half(p==3 ? 1 : 0);
        if (p<parts) {
            if (stored==4) { float f; memcpy(&f,in,4); value=half(f); }
            else if (kind=="hf") memcpy(&value,in,2);
            else if (stored==2) { uint16_t v; memcpy(&v,in,2); value=half(kind=="s" ? std::max(-1.f,int16_t(v)/32767.f) : v/65535.f); }
            else value=half(kind=="s" ? std::max(-1.f,int8_t(*in)/127.f) : *in/255.f);
            in+=stored;
        }
        *out++=value;
    }
    return true;
}

// What can be set in a shader. PPlay takes what the author chose.
struct Setting { std::string name, line, value; };

// The stages of mpv that a film goes through here. Others, such as RGB, are for pictures that aren't films.
const std::map<std::string,std::string> &stages() {
    static const std::map<std::string,std::string> all={
        {"NATIVE","NATIVE"},{"LUMA","LUMA"},{"CHROMA","CHROMA"},{"MAIN","MAIN"},{"MAINPRESUB","MAIN"},{"LINEAR","LINEAR"},{"SIGMOID","SIGMOID"},
        {"PREKERNEL","PREKERNEL"},{"POSTKERNEL","POSTKERNEL"},{"SCALED","SCALED"},{"PREOUTPUT","SCALED"},{"OUTPUT","OUTPUT"}};
    return all;
}

// What libplacebo gives to shaders that want light instead of the film's own values.
const char *Light=
    "vec4 linearize(vec4 c) { return vec4(pow(max(c.rgb,0.0),vec3(2.4)),c.a); }\n"
    "vec4 delinearize(vec4 c) { return vec4(pow(max(c.rgb,0.0),vec3(1.0/2.4)),c.a); }\n"
    "vec4 sigmoidize(vec4 c) { const float o=0.003637,s=0.989114; return vec4(0.75-log(1.0/(clamp(c.rgb,0.0,1.0)*s+o)-1.0)/6.5,c.a); }\n"
    "vec4 unsigmoidize(vec4 c) { const float o=0.003637,s=0.989114; return vec4((1.0/(1.0+exp(6.5*(0.75-c.rgb)))-o)/s,c.a); }\n";

}

File read(const std::string &original) {
    File file;
    std::string text=original;
    replace(text,"\r\n","\n");
    std::vector<Setting> settings;
    // Lines with //! in a row are the head of a part. All up to the next such line is what is in it.
    std::vector<std::pair<std::vector<std::string>,std::string>> parts;
    bool inHead=false;
    size_t at=0;
    while (at<text.size()) {
        const size_t end=std::min(text.find('\n',at),text.size());
        const std::string line=text.substr(at,end-at);
        at=end+1;
        if (starts(line,"//!")) {
            if (!inHead) parts.push_back({});
            inHead=true;
            parts.back().first.push_back(trimmed(line.substr(3)));
        } else {
            inHead=false;
            if (!parts.empty()) parts.back().second+=line+"\n";
        }
    }
    auto stop=[&](const char *why,bool mpv) { file.passes.clear(); file.problem=why; file.alwaysNeedsMPV=mpv; return file; };
    for (auto &[head,body]:parts) {
        Pass pass;
        Table table;
        Setting setting;
        std::string format, type;
        bool hooked=false, stores=false;
        for (auto &line:head) {
            const auto cut=line.find_first_of(" \t");
            const std::string key=line.substr(0,cut), value=cut==std::string::npos ? "" : trimmed(line.substr(cut));
            const auto parts=words(value);
            if (key=="HOOK") {
                hooked=true;
                const auto known=stages().find(value);
                if (known!=stages().end() && std::find(pass.hooks.begin(),pass.hooks.end(),known->second)==pass.hooks.end()) pass.hooks.push_back(known->second);
            }
            else if (key=="BIND") pass.binds.push_back(value);
            else if (key=="SAVE") pass.save=value;
            else if (key=="DESC") pass.about=value;
            else if (key=="WHEN") pass.when=value;
            else if (key=="WIDTH") pass.width=value;
            else if (key=="HEIGHT") pass.height=value;
            else if (key=="COMPONENTS") pass.components=atoi(value.c_str());
            else if (key=="OFFSET") { if (value!="ALIGN" && parts.size()==2) for (int i=0;i<2;i++) pass.shift[i]=atof(parts[i].c_str()); }
            else if (key=="COMPUTE") {
                if (parts.size()<2) return stop(Broken,false);
                pass.computes=true;
                for (int i=0;i<4;i++) pass.block[i]=atoi(parts[i<(int)parts.size() ? i : i-2].c_str());
                for (int v:pass.block) if (v<1 || v>1024) return stop(Broken,false);
            }
            else if (key=="TEXTURE") table.name=value;
            else if (key=="SIZE") {
                table.sides=(int)parts.size();
                if (parts.empty() || parts.size()>3) return stop(Broken,false);
                for (size_t i=0;i<parts.size();i++) if ((table.size[i]=atoi(parts[i].c_str()))<1 || table.size[i]>16384) return stop(Broken,false);
            }
            else if (key=="FORMAT") format=value;
            else if (key=="FILTER") table.nearest=value=="NEAREST";
            else if (key=="BORDER") table.repeats=value=="REPEAT";
            else if (key=="STORAGE" || key=="BUFFER") stores=true;
            else if (key=="PARAM") setting.name=value;
            else if (key=="TYPE") type=value;
        }
        if (stores) return stop("It keeps notes from one picture to the next, which only mpv can do.",true);
        if (!table.name.empty()) {
            if (format.empty() || !fill(table,format,body)) return stop("It has a table in a form that only mpv can read.",true);
            if (table.sides==1) table.size[1]=1;
            file.tables.push_back(std::move(table));
        } else if (!setting.name.empty()) {
            const auto kinds=words(type);
            const std::string kind=kinds.empty() ? "float" : kinds.back();
            setting.value=trimmed(body.substr(0,body.find('\n',body.find_first_not_of(" \t\n"))));
            if (!kinds.empty() && kinds.front()=="ENUM") {
                // The names of what there is to choose from, of which the first is the usual one.
                int number=0;
                for (auto &name:words(body)) setting.line+="#define "+name+" "+std::to_string(number++)+"\n";
                setting.line+="#define "+setting.name+" 0";
                setting.value="0";
            }
            else if (kind=="DEFINE") setting.line="#define "+setting.name+" "+setting.value;
            else setting.line="const "+kind+" "+setting.name+" = "+(kind=="float" && setting.value.find_first_of(".eE")==std::string::npos ? setting.value+".0" : setting.value)+";";
            settings.push_back(setting);
        } else if (hooked) {
            if (std::regex_search(body,std::regex("\\b(fwidth|dFdx|dFdy)(Fine|Coarse)?\\s*\\(")) && body.find("dxdy(c[")==std::string::npos)
                return stop("It compares neighbouring dots in a way that only mpv can do.",true);
            // In mpv that is the film's brightness and colour in one picture, which are apart here.
            if (std::find(pass.hooks.begin(),pass.hooks.end(),"NATIVE")!=pass.hooks.end() && (pass.save.empty() || pass.save=="NATIVE"))
                return stop("It changes the film before its colours are known, which only mpv can do.",true);
            pass.body=body;
            // Not for films, so mpv leaves it out as well.
            if (!pass.hooks.empty()) file.passes.push_back(std::move(pass));
        }
    }
    if (file.passes.empty()) return stop("Nothing in it is for films.",false);
    std::string all;
    for (auto &s:settings) all+=s.line+"\n";
    for (auto &pass:file.passes) {
        if (pass.binds.size()>16) return stop("It uses too many pictures at once.",true);
        // Of the settings only what the shader uses, so that the rest of it reads the same.
        std::string own;
        for (auto &s:settings) own+=s.line+"\n";
        pass.body=own+pass.body;
        for (auto *sum:{&pass.when,&pass.width,&pass.height}) {
            std::string filled;
            for (auto &w:words(*sum)) {
                for (auto &s:settings) if (s.name==w) w=s.value;
                filled+=(filled.empty() ? "" : " ")+w;
            }
            *sum=filled;
        }
    }
    return file;
}

std::string program(const File &file,const Pass &pass) {
    std::string body=pass.body, extensions;
    static const std::regex extension("(^|\\n)[ \\t]*(#extension[^\\n]*)");
    for (std::smatch m;std::regex_search(body,m,extension);) { extensions+=m[2].str()+"\n"; body=m.prefix().str()+"\n"+m.suffix().str(); }
    replace(body,"gl_FragCoord","vec4(vec2(gl_GlobalInvocationID.xy)+0.5,0.0,1.0)");
    std::ostringstream out;
    out<<"#version 450\n"<<extensions
       <<"layout(local_size_x="<<pass.block[2]<<",local_size_y="<<pass.block[3]<<") in;\n"
       <<"layout(set=1,binding=0) uniform Dimensions { vec2 input_size; vec2 target_size; float random; int frame; };\n"
       <<"layout(rgba16f,binding=16) writeonly uniform image2D out_image;\n"
       <<"#define tex_offset vec2(0.0)\n"
       <<"#define LUTPOS(x, lut_size) mix(0.5 / (lut_size), 1.0 - 0.5 / (lut_size), (x))\n"
       <<"#define smpv_uv ((vec2(gl_GlobalInvocationID.xy)+0.5)/vec2(imageSize(out_image)))\n";
    if (body.find("inearize(")!=std::string::npos || body.find("igmoidize(")!=std::string::npos) out<<Light;
    for (size_t i=0;i<pass.binds.size();i++) {
        const std::string &name=pass.binds[i], place="smpv_tex"+std::to_string(i);
        const auto table=std::find_if(file.tables.begin(),file.tables.end(),[&](const Table &t){ return t.name==name; });
        if (table!=file.tables.end()) {
            out<<"layout(binding="<<i<<") uniform sampler"<<table->sides<<"D "<<place<<";\n#define "<<name<<" "<<place<<"\n"
               <<"#define "<<name<<"_raw "<<place<<"\n#define "<<name<<"_tex(p) textureLod("<<place<<", (p), 0.0)\n"
               <<"#define "<<name<<"_size vec"<<std::max(2,table->sides)<<"(textureSize("<<place<<",0))\n"
               <<"#define "<<name<<"_pt (1.0 / "<<name<<"_size)\n";
            continue;
        }
        out<<"layout(binding="<<i<<") uniform sampler2D "<<place<<";\n";
        std::vector<std::string> names={name};
        const auto add=[&](const std::string &other) { if (std::find(names.begin(),names.end(),other)==names.end()) names.push_back(other); };
        // Several files bind the same picture under both names. It then has two places, and each its own name.
        const auto bound=[&](const std::string &other) { return std::find(pass.binds.begin(),pass.binds.end(),other)!=pass.binds.end(); };
        for (auto &hook:pass.hooks) { if (name=="HOOKED" && !bound(hook)) add(hook); if (name==hook && !bound("HOOKED")) add("HOOKED"); }
        for (auto &a:names) out
            <<"#define "<<a<<"_raw "<<place<<"\n"
            <<"#define "<<a<<"_pos smpv_uv\n"
            <<"#define "<<a<<"_size vec2(textureSize("<<place<<",0))\n"
            <<"#define "<<a<<"_pt (vec2(1.0) / "<<a<<"_size)\n"
            <<"#define "<<a<<"_off vec2(0.0)\n"
            <<"#define "<<a<<"_rot mat2(1.0)\n"
            <<"#define "<<a<<"_mul 1.0\n"
            <<"#define "<<a<<"_map(id) ((vec2(id)+0.5)/vec2(imageSize(out_image)))\n"
            <<"#define "<<a<<"_tex(p) textureLod("<<place<<", (p), 0.0)\n"
            <<"#define "<<a<<"_texOff(p) "<<a<<"_tex(smpv_uv + vec2(p)*"<<a<<"_pt)\n"
            <<"#define "<<a<<"_gather(p,c) textureGather("<<place<<", (p), c)\n";
    }
    if (uses(body,"texture")) out<<"#define texture(t,p) textureLod(t,(p),0.0)\n";
    if (body.find("fwidth(")!=std::string::npos) {
        // What a graphics chip works out from the dots beside it, by hand. Only for adaptive-sharpen, which is written for it.
        std::vector<std::string> places;
        static const std::regex get("get\\(\\s*(-?\\d+),\\s*(-?\\d+)\\)"), edge("dxdy\\(c\\[(\\d+)\\]\\)");
        for (std::sregex_iterator i(body.begin(),body.end(),get),end;i!=end;++i) places.push_back((*i)[1].str()+","+(*i)[2].str());
        out<<"#define FW(x,y) (abs(get(x,y)-get((x)+1-2*int(gl_GlobalInvocationID[0]%2u),y)) + abs(get(x,y)-get(x,(y)+1-2*int(gl_GlobalInvocationID[1]%2u))))\n";
        std::string next;
        auto from=body.cbegin();
        for (std::sregex_iterator i(body.begin(),body.end(),edge),end;i!=end;++i) {
            next.append(from,(*i)[0].first);
            const size_t number=std::stoul((*i)[1]);
            next+=number<places.size() ? "length(FW("+places[number]+"))" : (*i)[0].str();
            from=(*i)[0].second;
        }
        next.append(from,body.cend());
        body=next;
    }
    if (pass.computes) {
        // A group at the edge also covers dots that aren't there. Metal wants to know that they are left alone.
        out<<"vec4 safeFetch(sampler2D s, ivec2 p, int lod) { return all(greaterThanEqual(p,ivec2(0))) && all(lessThan(p,textureSize(s,lod))) ? texelFetch(s,p,lod) : vec4(0); }\n"
           <<"vec4 safeFetch(sampler1D s, int p, int lod) { return texelFetch(s,p,lod); }\n"
           <<"vec4 safeFetch(sampler3D s, ivec3 p, int lod) { return texelFetch(s,p,lod); }\n"
           <<"void safeStore(ivec2 p, vec4 c) { if(all(lessThan(uvec2(p),uvec2(imageSize(out_image))))) imageStore(out_image,p,c); }\n";
        static const std::regex store("imageStore\\(\\s*out_image\\s*,"), fetch("\\btexelFetch\\(");
        body=std::regex_replace(std::regex_replace(body,fetch,"safeFetch("),store,"safeStore(");
        out<<body<<"\nvoid main(){hook();}\n";
    } else out<<body<<"\nvoid main(){ivec2 p=ivec2(gl_GlobalInvocationID.xy); if(all(lessThan(p,imageSize(out_image)))) imageStore(out_image,p,hook());}\n";
    return out.str();
}

void translate(File &file,const std::string &name) {
    if (!file.problem.empty()) return;
    shaderc_compiler_t compiler=shaderc_compiler_initialize();
    shaderc_compile_options_t options=shaderc_compile_options_initialize();
    shaderc_compile_options_set_target_env(options,shaderc_target_env_vulkan,shaderc_env_version_vulkan_1_1);
    const char *Wrong="It has a mistake in it, or needs something that only mpv has.";
    for (size_t i=0;i<file.passes.size() && file.problem.empty();i++) {
        Pass &pass=file.passes[i];
        const std::string source=program(file,pass), kernel=name+"_"+std::to_string(i);
        shaderc_compilation_result_t made=shaderc_compile_into_spv(compiler,source.data(),source.size(),shaderc_compute_shader,kernel.c_str(),"main",options);
        spvc_context context=nullptr;
        if (shaderc_result_get_compilation_status(made)==shaderc_compilation_status_success && spvc_context_create(&context)==SPVC_SUCCESS) {
            spvc_parsed_ir ir=nullptr;
            spvc_compiler to=nullptr;
            spvc_compiler_options how=nullptr;
            const char *metal=nullptr;
            const bool done=
                spvc_context_parse_spirv(context,reinterpret_cast<const SpvId *>(shaderc_result_get_bytes(made)),shaderc_result_get_length(made)/4,&ir)==SPVC_SUCCESS &&
                spvc_context_create_compiler(context,SPVC_BACKEND_MSL,ir,SPVC_CAPTURE_MODE_TAKE_OWNERSHIP,&to)==SPVC_SUCCESS &&
                spvc_compiler_create_compiler_options(to,&how)==SPVC_SUCCESS &&
                spvc_compiler_options_set_uint(how,SPVC_COMPILER_OPTION_MSL_VERSION,SPVC_MAKE_MSL_VERSION(2,3,0))==SPVC_SUCCESS &&
                spvc_compiler_options_set_uint(how,SPVC_COMPILER_OPTION_MSL_PLATFORM,SPVC_MSL_PLATFORM_IOS)==SPVC_SUCCESS &&
                spvc_compiler_options_set_bool(how,SPVC_COMPILER_OPTION_MSL_ENABLE_DECORATION_BINDING,SPVC_TRUE)==SPVC_SUCCESS &&
                spvc_compiler_install_compiler_options(to,how)==SPVC_SUCCESS &&
                spvc_compiler_rename_entry_point(to,"main",kernel.c_str(),SpvExecutionModelGLCompute)==SPVC_SUCCESS &&
                spvc_compiler_compile(to,&metal)==SPVC_SUCCESS;
            if (done && metal) pass.metal=metal;
        }
        if (pass.metal.empty()) {
            file.problem=Wrong;
#ifdef SHADER_READER_SAYS_WHY
            fprintf(stderr,"%s\n%s\n",kernel.c_str(),context ? spvc_context_get_last_error_string(context) : shaderc_result_get_error_message(made));
#endif
        }
        if (context) spvc_context_destroy(context);
        shaderc_result_release(made);
    }
    shaderc_compile_options_release(options);
    shaderc_compiler_release(compiler);
}

}
