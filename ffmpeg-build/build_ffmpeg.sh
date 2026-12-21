#!/usr/bin/env bash
# build_ffmpeg.sh — FFmpeg tối giản cho ChatOverlay: chỉ bật những gì app và yt-dlp dùng.
# Minimal FFmpeg for ChatOverlay: only what the app and yt-dlp use (full builds are ~200 MB, mostly unused codecs).
#
#   bash ffmpeg-build/build_ffmpeg.sh SRC_DIR OUT_DIR
#
# Windows: chạy trong MSYS2 UCRT64 (xem .github/workflows/build.yml). Linux: để thử trên máy dev.
# Windows: run inside MSYS2 UCRT64 (see .github/workflows/build.yml). Linux: for testing on a dev machine.
# Thêm một tính năng = thêm tên vào danh sách bên dưới. / To add a feature, add its name to a list below.
set -euo pipefail
SRC=$(cd "$1" && pwd)
OUT=$(mkdir -p "$2" && cd "$2" && pwd)
join() { local IFS=,; echo "$*"; }

# Bộ mã hoá / encoders
#  prores_ks ffv1 qtrle libvpx_vp9: các định dạng nền trong suốt / transparent outputs
#  libx264 + *_nvenc/_qsv/_amf: green, burn, đổi VP9 -> H.264 / green, burn, VP9 -> H.264
#  aac: âm thanh *_final.mp4; png: ảnh xem trước; wrapped_avframe: "-f null" khi thử bộ mã hoá
ENCODERS=(prores_ks ffv1 qtrle libvpx_vp9 libx264 aac png rawvideo wrapped_avframe pcm_s16le)
# Bộ giải mã: wrapped_avframe cho nguồn lavfi (nền xanh), video gốc (YouTube/OBS), video trung gian, âm thanh
# Decoders: wrapped_avframe for lavfi sources (green background), source videos, intermediates, audio
DECODERS=(wrapped_avframe h264 hevc vp8 vp9 av1 libdav1d mpeg4 mpeg2video prores ffv1 qtrle png mjpeg rawvideo
          aac aac_latm opus vorbis mp3 mp3float ac3 eac3 flac alac pcm_s16le pcm_s24le pcm_s32le pcm_f32le)
PARSERS=(h264 hevc vp8 vp9 av1 aac aac_latm opus vorbis mpegaudio ac3 flac png mjpeg mpeg4video mpegvideo)
BSFS=(aac_adtstoasc h264_mp4toannexb hevc_mp4toannexb vp9_superframe vp9_superframe_split extract_extradata
      av1_frame_merge av1_frame_split dump_extradata null setts)
DEMUXERS=(mov matroska image2 png_pipe image2pipe hls mpegts aac mp3 flac wav ogg flv avi concat rawvideo
          h264 hevc ac3 eac3 webvtt srt)
MUXERS=(mov mp4 ipod matroska webm null image2 image2pipe rawvideo mpegts adts wav ogg opus flac
        mp3 webvtt srt matroska_audio)
FILTERS=(buffer buffersink abuffer abuffersink format aformat null anull scale aresample copy acopy
         pad overlay color split asplit trim atrim setpts asetpts fps crop hwdownload anullsink nullsink)
PROTOCOLS=(file pipe http https httpproxy tcp udp tls crypto data hls concat subfile)
INDEVS=(lavfi)
EXTRA=()

case "$(uname -s)" in
  MINGW*|MSYS*)
    ENCODERS+=(h264_nvenc hevc_nvenc av1_nvenc h264_qsv hevc_qsv av1_qsv h264_amf hevc_amf av1_amf)
    HW=(h264_d3d11va h264_d3d11va2 h264_dxva2 h264_nvdec hevc_d3d11va hevc_d3d11va2 hevc_dxva2 hevc_nvdec
        vp9_d3d11va vp9_d3d11va2 vp9_dxva2 vp9_nvdec av1_d3d11va av1_d3d11va2 av1_dxva2 av1_nvdec)
    EXTRA+=("--enable-hwaccel=$(join "${HW[@]}")"
            --enable-w32threads --enable-schannel --enable-d3d11va --enable-dxva2
            --enable-ffnvcodec --enable-nvenc --enable-nvdec --enable-amf --enable-libvpl)
    ;;
  Darwin)
    ENCODERS+=(h264_videotoolbox hevc_videotoolbox)
    EXTRA+=(--enable-pthreads --enable-securetransport --enable-videotoolbox
            "--enable-hwaccel=h264_videotoolbox,hevc_videotoolbox,vp9_videotoolbox,av1_videotoolbox")
    ;;
  *)
    EXTRA+=(--enable-pthreads --enable-version3 --enable-openssl)   # Linux: chỉ để thử / testing only
    ;;
esac

cd "$SRC"
./configure --prefix="$OUT" \
  --disable-everything --disable-autodetect --disable-doc --disable-debug --disable-ffplay \
  --enable-shared --disable-static \
  --enable-gpl --enable-libx264 --enable-libvpx --enable-libdav1d --enable-zlib \
  --enable-avdevice --enable-avfilter --enable-swscale --enable-swresample --enable-network \
  "--enable-encoder=$(join "${ENCODERS[@]}")" \
  "--enable-decoder=$(join "${DECODERS[@]}")" \
  "--enable-parser=$(join "${PARSERS[@]}")" \
  "--enable-bsf=$(join "${BSFS[@]}")" \
  "--enable-demuxer=$(join "${DEMUXERS[@]}")" \
  "--enable-muxer=$(join "${MUXERS[@]}")" \
  "--enable-filter=$(join "${FILTERS[@]}")" \
  "--enable-protocol=$(join "${PROTOCOLS[@]}")" \
  "--enable-indev=$(join "${INDEVS[@]}")" \
  "${EXTRA[@]}" ${FFMPEG_EXTRA_FLAGS:-}
make -j"$(nproc)"
make install

# Gói phát hành chỉ cần bin/ (exe + DLL); kèm DLL của thư viện ngoài (x264, libvpx, dav1d, libvpl, runtime GCC)
# và giấy phép của chúng. / The release only needs bin/ (exe + DLLs), plus third-party DLLs and their licences.
case "$(uname -s)" in
  MINGW*|MSYS*)
    prefix_bin=$(cygpath -u "${MINGW_PREFIX:-/ucrt64}")/bin
    for _ in 1 2 3; do   # DLL kéo theo DLL / DLLs pull in more DLLs
      ldd "$OUT"/bin/*.exe "$OUT"/bin/*.dll | awk -v p="$prefix_bin/" 'index($3, p) == 1 {print $3}' | sort -u |
        while read -r dll; do cp -n "$dll" "$OUT/bin/"; done
    done
    mkdir -p "$OUT/licenses"
    for d in "${MINGW_PREFIX:-/ucrt64}"/share/licenses/*; do
      case "$(basename "$d")" in x264|libvpx|dav1d|libvpl|zlib|gcc-libs|winpthreads|libwinpthread) cp -r "$d" "$OUT/licenses/";; esac
    done
    ;;
esac
cp "$SRC"/COPYING.GPLv2 "$OUT/LICENSE.txt"
{
  echo "FFmpeg $(cat "$SRC/RELEASE") (git $(git -C "$SRC" rev-parse --short HEAD 2>/dev/null || echo unknown)), GPL v2+"
  echo "Built for ChatOverlay with only the parts it uses: ffmpeg-build/build_ffmpeg.sh in"
  echo "https://github.com/Friendzoner49/youtube-chat-overlay (configure flags below)."
  echo "FFmpeg source:  https://github.com/FFmpeg/FFmpeg/tree/release/8.1  (https://ffmpeg.org/download.html)"
  echo "Libraries: x264 (GPL), libvpx (BSD), dav1d (BSD), libvpl (MIT), zlib; licences in licenses/."
  echo "Library sources: https://code.videolan.org/videolan/x264  https://chromium.googlesource.com/webm/libvpx"
  echo "                 https://code.videolan.org/videolan/dav1d  https://github.com/intel/libvpl"
  echo
  "$OUT/bin/ffmpeg" -hide_banner -buildconf 2>/dev/null || true
} > "$OUT/README.txt"
du -sh "$OUT/bin"
