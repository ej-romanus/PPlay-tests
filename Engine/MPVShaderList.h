#pragma once
#import <Foundation/Foundation.h>
#if __has_include(<MPVKit/mpv/client.h>)
#include <MPVKit/mpv/client.h>
#else
#include <Libmpv/mpv/client.h>      // the Mac's build is in parts
#endif
#include <vector>

// Use libmpv's native path list so commas, spaces, colons and duplicate passes survive.
static inline NSArray<NSString *> *SMPVReadShaderList(mpv_handle *mpv) {
    mpv_node node{};
    if (mpv_get_property(mpv, "glsl-shaders", MPV_FORMAT_NODE, &node) < 0) return @[];
    NSMutableArray<NSString *> *paths = [NSMutableArray array];
    if (node.format == MPV_FORMAT_NODE_ARRAY && node.u.list) {
        for (int i = 0; i < node.u.list->num; ++i) {
            const mpv_node &value = node.u.list->values[i];
            if (value.format != MPV_FORMAT_STRING || !value.u.string) continue;
            NSString *path = [NSString stringWithUTF8String:value.u.string];
            if (path.length) [paths addObject:path];
        }
    } else if (node.format == MPV_FORMAT_STRING && node.u.string) {
        NSString *raw = [NSString stringWithUTF8String:node.u.string];
        for (NSString *path in [raw componentsSeparatedByString:@":"]) {
            if (path.length) [paths addObject:path];
        }
    }
    mpv_free_node_contents(&node);
    return [paths copy];
}

static inline int SMPVWriteShaderList(mpv_handle *mpv, NSArray<NSString *> *paths) {
    std::vector<mpv_node> values(paths.count);
    for (NSUInteger i = 0; i < paths.count; ++i) {
        values[i].format = MPV_FORMAT_STRING;
        values[i].u.string = const_cast<char *>(paths[i].UTF8String);
    }
    mpv_node_list list{};
    list.num = (int)paths.count;
    list.values = values.data();
    mpv_node root{};
    root.format = MPV_FORMAT_NODE_ARRAY;
    root.u.list = &list;
    return mpv_set_property(mpv, "glsl-shaders", MPV_FORMAT_NODE, &root);
}
