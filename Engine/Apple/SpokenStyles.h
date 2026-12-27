#pragma once
// Which styles of ASS and SSA are for what people say, by their names and fonts. Both players ask here. What can't be told
// for sure counts as something else, so openings, songs and signs keep the look their makers gave them.
#include <ctype.h>
#include <math.h>
#include <stdbool.h>
#include <stddef.h>
#include <string.h>
#include <strings.h>

typedef struct spoken_style {
    const char *name,*font;
    double size;
    bool low;                                  // stands at the bottom
} spoken_style;

/// Whether one of the words in a name is in a list, which ends with NULL. "OPRomaji", "ED2" and "Main - top" have two each.
static inline bool spoken_has(const char *name,const char *const *list) {
    char word[32];
    size_t size=0;
    for (const char *at=name;;at++) {
        const unsigned char now=(unsigned char)*at, before=at==name ? 0 : (unsigned char)at[-1];
        const bool letter=isalpha(now) || now>127;
        const bool ends=!letter || (isupper(now) && (islower(before) || (isupper(before) && islower((unsigned char)at[1]))));
        if (ends && size) {
            word[size]=0;
            for (const char *const *one=list;*one;one++) if (!strcmp(word,*one)) return true;
            size=0;
        }
        if (!now) return false;
        if (letter && size+1<sizeof word) word[size++]=(char)tolower(now);
    }
}
/// The same for words that are written together with others.
static inline bool spoken_holds(const char *name,const char *const *list) {
    for (const char *const *one=list;*one;one++)
        for (const char *at=name;*at;at++) if (!strncasecmp(at,*one,strlen(*one))) return true;
    return false;
}

/// Says for each style whether it is for what people say.
static inline void spoken_find(const spoken_style *all,int count,bool *is) {
    static const char *const other[]={"op","ops","ed","eds","ost","ins","jp","jpn","ts","fx","tl","ep","staff","title","titles","next","preview","card","cards","screen",
        "logo","note","notes","caption","captions","effect","effects","episode","theme","music","vocals","translation","translations","location","letter","phone",NULL};
    static const char *const others[]={"opening","ending","song","kara","romaji","kanji","hiragana","katakana","lyric","insert","sign","typeset","credit","eyecatch",NULL};
    static const char *const speech[]={"default","main","dialog","dialogs","dialogue","dialogues","regular","normal","standard","italic","italics","alt","alternate","alternative",
        "flashback","flashbacks","thought","thoughts","thinking","narration","narrator","narrative","internal","overlap","sub","subs","subtitle","subtitles","speech","talk",NULL};
#define SPOKEN_OTHER(i) (spoken_has(all[i].name,other) || spoken_holds(all[i].name,others))
#define SPOKEN_ALIKE(a,b) (!strcasecmp(all[a].font,all[b].font) && fabs(all[a].size-all[b].size)<=.15*all[b].size)
    // Programs that write these files leave a style in them that nothing may use. It says nothing about the others.
#define SPOKEN_LEFTOVER(i) (!strcasecmp(all[i].name,"Default") && !strcasecmp(all[i].font,"Arial") && (all[i].size==20 || all[i].size==48))
    bool named=false;
    for (int i=0;i<count;i++) {
        is[i]=!SPOKEN_OTHER(i) && spoken_has(all[i].name,speech);
        named=named || (is[i] && !SPOKEN_LEFTOVER(i));
    }
    // Some name them after who speaks, or after themselves.
    int first=-1;
    bool one=true;                             // all that is left has one font
    for (int i=0;i<count;i++) {
        if (is[i] || SPOKEN_OTHER(i) || !all[i].low) continue;
        if (first<0) first=i;
        else if (strcasecmp(all[i].font,all[first].font)) one=false;
    }
    for (int i=0;first>=0 && i<count;i++) {
        if (is[i] || SPOKEN_OTHER(i) || !all[i].low) continue;
        if (!named) { is[i]=one && SPOKEN_ALIKE(i,first); continue; }
        for (int k=0;k<count && !is[i];k++) is[i]=spoken_has(all[k].name,speech) && !SPOKEN_OTHER(k) && !SPOKEN_LEFTOVER(k) && SPOKEN_ALIKE(i,k);
    }
#undef SPOKEN_OTHER
#undef SPOKEN_ALIKE
#undef SPOKEN_LEFTOVER
}

/// Whether a line with such a style is a sign or sung all the same: it has a place, a turn, a font or a rhythm of its own.
static inline bool spoken_not(const char *text,const char *effect) {
    if (effect && *effect) return true;
    static const char *const own[]={"pos","move","clip","iclip","org","fr","fax","fay","k","K",NULL};
    bool inside=false, begun=false;            // begun: some of its words came already
    for (const char *at=text;*at;at++) {
        if (!inside) {
            if (*at=='{') inside=true; else begun=true;
        } else if (*at=='}') inside=false;
        else if (*at=='\\') {
            while (at[1]==' ') at++;
            for (const char *const *one=own;*one;one++) if (!strncmp(at+1,*one,strlen(*one))) return true;
            if (at[1]=='p' && isdigit((unsigned char)at[2]) && at[2]!='0') return true;
            if (!begun && !strncmp(at+1,"fn",2)) return true;
        }
    }
    return false;
}
