#!/usr/bin/env bash
# Looks after the mpv library. Packages/MPV holds which build PPlay uses, its headers and its licences.
#   scripts/mpv.sh check           is there a newer one, and are the certificates getting old?
#   scripts/mpv.sh update <tag>    move to that release of streamyfin/MPVKit, if it passes the checks below
#   scripts/mpv.sh certificates    get the current list of certificate authorities
#   scripts/mpv.sh keep            put a copy of every part in this repository's own releases
#   scripts/mpv.sh restore [dir]   use those copies, or a folder with the zips, for the day a url is gone
# iPhone and iPad get one framework from there. The Mac gets the separate parts that it is made of, by mpvkit/MPVKit.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
PACKAGE=Packages/MPV
MANIFEST=$PACKAGE/Package.swift
KIT=https://github.com/streamyfin/MPVKit
PIN=$(sed -nE 's|.*download/([^/]+)/MPVKit\.xcframework\.zip.*|\1|p' $MANIFEST)
MAC=$(sed -nE 's|^    \.binaryTarget\(name: "([^"]+)".*|\1|p' $MANIFEST)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

stop() { echo "$1" >&2; exit 2; }
sum() { shasum -a 256 "$1" | cut -d' ' -f1; }
get() { curl -fsSL --retry 3 -o "$2" "$1" || stop "Couldn't get $1"; }
# What a Package.swift, ours or MPVKit's, says about a library.
address() { grep -oE "https://[^\"]*/$2\.xcframework\.zip" "$1" | head -1; }
checksum() { grep -A1 -F "/$2.xcframework.zip\"" "$1" | sed -nE 's|.*checksum: "([0-9a-f]{64})".*|\1|p' | head -1; }
# Downloads libraries by name, and stops if one isn't what the Package.swift promises.
fetch() {
    local manifest=$1 folder=$2 name
    shift 2
    mkdir -p "$folder"
    for name in "$@"; do
        [ -n "$(address "$manifest" "$name")" ] || stop "$name isn't in $manifest"
        get "$(address "$manifest" "$name")" "$folder/$name.xcframework.zip"
        [ "$(sum "$folder/$name.xcframework.zip")" = "$(checksum "$manifest" "$name")" ] || stop "$name isn't the build that was expected"
    done
}
newest() { git ls-remote --tags --refs "$1" | sed 's|.*refs/tags/||' | grep -E "$2" | sort -V | tail -1; }

# What PPlay can't do without, apart from what only one kind of device has.
needed() {
    { grep -rhoE '\bmpv_[a-z_]+ *\(' Engine | tr -d ' (' | sort -u | sed 's/^/_/'
      printf '_%s\n' "$@" video_out_gpu_next ra_ctx_vulkan_moltenvk audio_out_avfoundation \
        dovi_parse_unspec62_nalu dovi_convert_rpu_with_mode dovi_write_unspec62_nalu dovi_rpu_free dovi_data_free dovi_rpu_get_error \
        shaderc_compiler_initialize shaderc_compile_into_spv ass_library_init ass_renderer_init ass_render_frame avformat_open_input av_read_frame ff_hls_demuxer ff_https_protocol ff_vf_bwdif avfilter_graph_parse_ptr \
        ff_dash_demuxer ff_rtsp_demuxer ff_rtmp_protocol ff_mpegts_demuxer ff_avi_demuxer ff_asf_demuxer ff_hevc_videotoolbox_encoder ff_vp9_decoder ff_vc1_decoder ff_mpeg4_decoder ff_prores_decoder
    } | sort -u > "$WORK/needed"
}

# The symbols that some libraries have for an architecture.
symbols() {
    local arch=$1
    shift
    "${NM:-nm}" -arch "$arch" -g "$@" 2>/dev/null | awk 'NF == 3 && $2 ~ /^[TDSBC]$/ {print $3}' | sort -u
}

lgpl() {
    local ok=0
    strings -a "$@" > "$WORK/strings"
    grep -qF 'libavcodec license: LGPL version 3 or later' "$WORK/strings" || { echo "FFmpeg isn't LGPL"; ok=1; }
    grep -qF -- '-Dgpl=false' "$WORK/strings" || { echo "mpv isn't LGPL"; ok=1; }
    if grep -qE -- '--enable-(gpl|nonfree)|-Dgpl=true' "$WORK/strings"; then echo "Something in it is GPL or nonfree"; ok=1; fi
    return $ok
}

# Every symbol, in the build for devices and both simulators, and nothing under the GPL.
verify() {
    local framework=$1 ok=0 slice library missing unwanted
    needed video_out_avfoundation audio_out_audiounit
    for slice in ios-arm64:arm64 ios-arm64_x86_64-simulator:arm64 ios-arm64_x86_64-simulator:x86_64; do
        library=$framework/${slice%%:*}/MPVKit.framework/MPVKit
        [ -f "$library" ] || stop "No build for $slice"
        symbols "${slice##*:}" "$library" > "$WORK/has"
        missing=$(comm -23 "$WORK/needed" "$WORK/has")
        [ -z "$missing" ] || { echo "$slice lacks" $missing; ok=1; }
        unwanted=$(grep -E '^_(smbc_|x264_|x265_|postproc_|lua_newstate|luaL_newstate|SSL_new|dvdnav_)' "$WORK/has" || true)
        [ -z "$unwanted" ] || { echo "$slice has" $unwanted; ok=1; }
    done
    lgpl "$framework/ios-arm64/MPVKit.framework/MPVKit" || ok=1
    return $ok
}

# The same for the parts of the Mac's, from a folder with their zips.
verify_mac() {
    local folder=$1 ok=0 name library missing unwanted
    local -a libraries=()
    for name in $MAC; do
        unzip -qo "$folder/$name.xcframework.zip" '*/macos-*' -d "$WORK/mac"
        library=$(find "$WORK/mac/$name.xcframework" -type f \( -name "$name" -o -name '*.a' \) | head -1)
        [ -n "$library" ] || stop "$name has nothing for the Mac"
        libraries+=("$library")
    done
    needed audio_out_coreaudio
    symbols arm64 "${libraries[@]}" > "$WORK/has"
    missing=$(comm -23 "$WORK/needed" "$WORK/has")
    [ -z "$missing" ] || { echo "The Mac lacks" $missing; ok=1; }
    unwanted=$(grep -E '^_(smbc_|x264_|x265_|postproc_|SSL_new|dvdnav_)' "$WORK/has" || true)
    [ -z "$unwanted" ] || { echo "The Mac has" $unwanted; ok=1; }
    lgpl "${libraries[@]}" || ok=1
    return $ok
}

certificates() {
    get https://curl.se/ca/cacert.pem "$WORK/cacert.pem"
    get https://curl.se/ca/cacert.pem.sha256 "$WORK/cacert.sha256"
    [ "$(sum "$WORK/cacert.pem")" = "$(cut -d' ' -f1 "$WORK/cacert.sha256")" ] || stop "The certificates arrived damaged"
    cp "$WORK/cacert.pem" Resources/mpv/cacert.pem
    echo "$(grep -c BEGIN Resources/mpv/cacert.pem) certificate authorities"
}

# The headers come from the same release as the library's parts, so they always match.
headers() {
    local source=$1 name folder
    for name in Libavcodec Libavfilter Libavformat Libavutil Libswresample Libass Libdovi; do
        [ -f "$WORK/parts/$name.xcframework.zip" ] || fetch "$source" "$WORK/parts" $name
        unzip -qo "$WORK/parts/$name.xcframework.zip" "*/ios-arm64/*/Headers/*" -d "$WORK/headers"
        case $name in Libass) folder=ass ;; *) folder=$(echo "$name" | tr '[:upper:]' '[:lower:]') ;; esac
        mkdir -p "$WORK/new"
        cp -R "$WORK/headers/$name.xcframework/ios-arm64/$name.framework/Headers" "$WORK/new/$folder"
        [ ! -d "$WORK/new/$folder/$folder" ] || { mv "$WORK/new/$folder" "$WORK/nested"; mv "$WORK/nested/$folder" "$WORK/new/"; rm -r "$WORK/nested"; }
    done
    # FFmpeg's own, which only its source can use.
    (cd "$WORK/new" && rm -f lib*/config.h lib*/*internal.h libavcodec/mathops.h libavformat/os_support.h libavutil/{getenv_utf8,intmath,thread}.h)
    # What translates the viewer's own shaders for Apple's player calls shaderc, which MPVKit brings without its headers.
    cp -R $PACKAGE/Headers/shaderc "$WORK/new/"
    rm -rf $PACKAGE/Headers
    mv "$WORK/new" $PACKAGE/Headers
}

case ${1:-} in
check)
    mpv=$(sed -nE 's/^\| libmpv \| v([0-9.]+) .*/\1/p' $PACKAGE/THIRD_PARTY.md)
    kit=$(newest $KIT '^[0-9.]+-av[0-9]+$')
    top=$(newest https://github.com/mpv-player/mpv '^v[0-9]+\.[0-9]+\.[0-9]+$')
    echo "PPlay has build $PIN with mpv $mpv. The newest are $kit and ${top#v}."
    [ "$PIN" = "$kit" ] || echo "To move: scripts/mpv.sh update $kit"
    fetched=$(git log -1 --format=%ct -- Resources/mpv/cacert.pem)
    age=$(( ($(date +%s) - ${fetched:-0}) / 86400 ))
    [ $age -lt 180 ] || echo "The certificates are $age days old: scripts/mpv.sh certificates"
    [ "$PIN" = "$kit" ] && [ $age -lt 180 ]
    ;;
update)
    tag=${2:?which release, for example 1.1.1-av1}
    [ -z "$(git status --porcelain -- $PACKAGE Resources)" ] || stop "Commit or undo what changed in $PACKAGE and Resources first"
    get "$KIT/releases/download/$tag/MPVKit.xcframework.zip" "$WORK/kit.zip"
    get "https://raw.githubusercontent.com/streamyfin/MPVKit/$tag/Package.swift" "$WORK/Package.swift"
    unzip -q "$WORK/kit.zip" -d "$WORK/kit"
    fetch "$WORK/Package.swift" "$WORK/parts" $MAC
    verify "$WORK/kit/MPVKit.xcframework" && verify_mac "$WORK/parts" || stop "$tag can't be used"
    certificates
    headers "$WORK/Package.swift"
    cp "$WORK/kit/LICENSE" "$WORK/kit/THIRD_PARTY.md" $PACKAGE/
    mv $PACKAGE/licenses/Shaders.txt "$WORK/"         # ours, not MPVKit's
    rm -rf $PACKAGE/licenses
    cp -R "$WORK/kit/licenses" $PACKAGE/
    cp "$WORK/Shaders.txt" $PACKAGE/licenses/
    cp "$WORK/kit/LICENSE" $PACKAGE/licenses/LGPL-3.0.txt       # the one for all of it, for Acknowledgements in the app
    {   echo "s|download/[^/]+/MPVKit\.xcframework|download/$tag/MPVKit.xcframework|"
        echo "s|$(checksum $MANIFEST MPVKit)|$(sum "$WORK/kit.zip")|"
        for name in $MAC; do
            echo "s|$(address $MANIFEST $name)|$(address "$WORK/Package.swift" $name)|"
            echo "s|$(checksum $MANIFEST $name)|$(checksum "$WORK/Package.swift" $name)|"
        done
    } > "$WORK/changes"
    sed -E -f "$WORK/changes" $MANIFEST > "$WORK/manifest"
    cp "$WORK/manifest" $MANIFEST
    echo "Now on $tag. Read what changed at https://github.com/mpv-player/mpv/blob/master/DOCS/interface-changes.rst,"
    echo "because no check here notices an option that means something else, then test, commit and run scripts/mpv.sh keep."
    ;;
certificates) certificates ;;
keep)
    fetch $MANIFEST "$WORK/parts" MPVKit $MAC
    gh release create "mpv-$PIN" "$WORK"/parts/*.zip --latest=false --title "mpv library $PIN" \
        --notes "PPlay's own copy of $KIT/releases/tag/$PIN and of the parts it is made from, for scripts/mpv.sh restore. LGPL 3 or later; the licences are in MPVKit's zip."
    ;;
restore)
    copies=${2:-$WORK/copies}
    [ -n "${2:-}" ] || gh release download "mpv-$PIN" --pattern '*.xcframework.zip' --dir "$copies"
    for name in MPVKit $MAC; do
        [ "$(sum "$copies/$name.xcframework.zip")" = "$(checksum $MANIFEST $name)" ] || stop "The copy of $name isn't the build that PPlay uses"
    done
    rm -rf $PACKAGE/Artifacts
    for name in MPVKit $MAC; do unzip -q "$copies/$name.xcframework.zip" -d $PACKAGE/Artifacts; done
    # Swift packages can't sign in to a private repository, so from here on they are folders.
    sed -E '/url: ".*\.xcframework\.zip"/ { N; s|url: "[^"]*/([^/"]+)\.xcframework\.zip",[^)]*checksum: "[0-9a-f]+"|path: "Artifacts/\1.xcframework"|; }' \
        $MANIFEST > "$WORK/manifest"
    cp "$WORK/manifest" $MANIFEST
    echo "Using the copies in $PACKAGE/Artifacts. Everyone who builds PPlay now has to run this once."
    ;;
*) sed -n '2,8s/^# \{0,1\}//p' "$0"; exit 1 ;;
esac
