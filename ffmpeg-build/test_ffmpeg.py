# -*- coding: utf-8 -*-
"""
test_ffmpeg.py — thử bản FFmpeg tối giản với đúng những lệnh mà ChatOverlay và yt-dlp chạy.
Checks a minimal FFmpeg build against the exact commands ChatOverlay and yt-dlp run.

    python ffmpeg-build/test_ffmpeg.py FFMPEG_BIN_DIR [--ref REF_FFMPEG] [--net]

--ref: một FFmpeg đầy đủ để tạo video thử AV1/HEVC/Opus (bản tối giản không có bộ mã hoá đó).
       A full FFmpeg used to make AV1/HEVC/Opus test inputs (the minimal build cannot encode those).
--net: thử thêm đọc qua https. / also test reading over https.
Thoát mã 1 nếu có ca hỏng. / Exits 1 if any case fails.
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
import traceback

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
import chat_overlay as co  # noqa: E402

EXE = ".exe" if os.name == "nt" else ""
results = []


def case(name):
    def deco(fn):
        def run(*a, **kw):
            t = time.time()
            try:
                fn(*a, **kw)
                results.append((name, True, f"{time.time() - t:.1f}s"))
                print(f"PASS {name} ({time.time() - t:.1f}s)", flush=True)
            except (Exception, SystemExit) as e:
                results.append((name, False, str(e)))
                print(f"FAIL {name}: {e}", flush=True)
                traceback.print_exc()
        return run
    return deco


def sh(cmd):
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if r.returncode != 0:
        raise RuntimeError(" ".join(cmd[:6]) + " ...\n" + r.stderr.decode("utf-8", "replace")[-1500:])
    return r.stdout


def streams(ffprobe, path):
    out = sh([ffprobe, "-v", "error", "-show_entries", "stream=codec_type,codec_name,pix_fmt,width,height",
              "-of", "json", path])
    return json.loads(out.decode())["streams"]


def expect(ffprobe, path, vcodec, pix=None, acodec=None):
    st = streams(ffprobe, path)
    v = [s for s in st if s["codec_type"] == "video"]
    if not v or v[0]["codec_name"] != vcodec:
        raise RuntimeError(f"{os.path.basename(path)}: video {v and v[0]['codec_name']} != {vcodec}")
    if pix and not v[0].get("pix_fmt", "").startswith(pix):
        raise RuntimeError(f"{os.path.basename(path)}: pix_fmt {v[0].get('pix_fmt')} !~ {pix}")
    if acodec:
        a = [s for s in st if s["codec_type"] == "audio"]
        if not a or a[0]["codec_name"] != acodec:
            raise RuntimeError(f"{os.path.basename(path)}: audio {a and a[0]['codec_name']} != {acodec}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("bindir")
    ap.add_argument("--ref", default="")
    ap.add_argument("--net", action="store_true")
    a = ap.parse_args()
    ff = os.path.join(a.bindir, "ffmpeg" + EXE)
    fp = os.path.join(a.bindir, "ffprobe" + EXE)
    ref = a.ref or ff
    tmp = tempfile.mkdtemp(prefix="fftest_")
    chat = os.path.join(ROOT, "examples", "demo.live_chat.json")
    print("ffmpeg:", sh([ff, "-version"]).decode().splitlines()[0], "| temp:", tmp, flush=True)

    # Video thử / test inputs (10 s, 1280x720, có tiếng / with audio)
    src = ["-f", "lavfi", "-i", "testsrc2=s=1280x720:r=30:d=10", "-f", "lavfi", "-i", "sine=f=440:d=10:r=48000"]
    simple = ["-f", "lavfi", "-i", "color=c=blue:s=1280x720:r=30:d=10"]
    inputs = {}

    def make(name, vargs, aargs, use_ref, *, audio=True):
        p = os.path.join(tmp, name)
        tool = ref if a.ref else ff
        if use_ref and not a.ref:
            print("SKIP input", name, "(no --ref)")
            return
        cmd = [tool, "-y", "-v", "error"] + (src if a.ref else simple) + vargs + (aargs if audio and a.ref else []) + [p]
        sh(cmd)
        inputs[name] = p

    make("h264_aac.mp4", ["-c:v", "libx264", "-pix_fmt", "yuv420p"], ["-c:a", "aac"], False)
    make("vp9_opus.webm", ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8"], ["-c:a", "libopus"], True)
    make("av1_opus.webm", ["-c:v", "libsvtav1", "-preset", "12"], ["-c:a", "libopus"], True)
    make("hevc_aac.mp4", ["-c:v", "libx265", "-preset", "ultrafast", "-tag:v", "hvc1"], ["-c:a", "aac"], True)
    make("vp9_only.webm", ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-an"], [], True, audio=False)
    make("av1_only.mp4", ["-c:v", "libsvtav1", "-preset", "12", "-an"], [], True, audio=False)
    if a.ref:
        sh([ref, "-y", "-v", "error", "-f", "lavfi", "-i", "sine=f=440:d=10:r=48000", "-c:a", "aac",
            os.path.join(tmp, "audio.m4a")])
        sh([ref, "-y", "-v", "error", "-f", "lavfi", "-i", "sine=f=440:d=10:r=48000", "-c:a", "libopus",
            os.path.join(tmp, "audio.webm")])
        hls = os.path.join(tmp, "hls")
        os.makedirs(hls)
        sh([ref, "-y", "-v", "error"] + src + ["-c:v", "libx264", "-c:a", "aac", "-f", "hls", "-hls_time", "2",
                                                 "-hls_list_size", "0", os.path.join(hls, "live.m3u8")])

    # 1) Đủ bộ mã hoá cần cho app / every encoder the app may pick is compiled in
    @case("encoders listed")
    def t_encoders():
        out = sh([ff, "-hide_banner", "-encoders"]).decode()
        need = ["prores_ks", "ffv1", "qtrle", "libvpx-vp9", "libx264", "aac", "png", "wrapped_avframe"]
        if os.name == "nt":
            need += ["h264_nvenc", "hevc_nvenc", "av1_nvenc", "h264_qsv", "hevc_qsv", "av1_qsv",
                     "h264_amf", "hevc_amf"]
        miss = [n for n in need if f" {n} " not in out]
        if miss:
            raise RuntimeError("missing encoders: " + ", ".join(miss))
    t_encoders()

    @case("encoder probe (-f null)")
    def t_probe_enc():
        if not co._encoder_works(ff, "libx264"):
            raise RuntimeError("_encoder_works(libx264) is False")
        print("  pick_encoder ->", co.pick_encoder(ff, "auto", log=lambda *x: None))
    t_probe_enc()

    # 2) Toàn bộ đường xuất của app, chạy thật qua dòng lệnh / every export path, run through the real CLI
    def cli(fmt, out, extra=()):
        args = [chat, "--format", fmt, "-o", out, "--start", "0:03", "--end", "0:13", "--no-download",
                "--ffmpeg", ff, "--work-dir", os.path.join(tmp, "work")] + list(extra)
        rc = co.main(args)
        if rc not in (None, 0) or not os.path.isfile(out):
            raise RuntimeError(f"CLI {fmt} failed (rc={rc})")

    for fmt, ext, vc, pix in (("prores", ".mov", "prores", "yuva444p"), ("ffv1", ".mov", "ffv1", "bgra"),
                              ("mov", ".mov", "qtrle", "argb"), ("webm", ".webm", "vp9", None),
                              ("green", ".mp4", "h264", "yuv420p")):
        @case(f"export {fmt}")
        def t_export(fmt=fmt, ext=ext, vc=vc, pix=pix):
            out = os.path.join(tmp, "out_" + fmt + ext)
            cli(fmt, out, ["--encoder", "libx264"] if fmt == "green" else [])
            expect(fp, out, vc, pix)
        t_export()

    @case("export prores, full canvas, no frame sharing")
    def t_full():
        out = os.path.join(tmp, "out_full.mov")
        cli("prores", out, ["--canvas", "full", "--no-share", "--size", "1280x720"])
        expect(fp, out, "prores", "yuva444p")
    t_full()

    for name, p in inputs.items():
        if "only" in name:
            continue

        @case(f"burn onto {name}")
        def t_burn(name=name, p=p):
            out = os.path.join(tmp, "burn_" + name.split(".")[0] + ".mp4")
            cli("burn", out, ["--video", p, "--encoder", "libx264", "--start", "0:01", "--end", "0:08",
                              "--ignore-mismatch"])
            expect(fp, out, "h264", "yuv420p", "aac" if "aac" in name else ("opus" if a.ref else None))
        t_burn()

        @case(f"probe + preview frame {name}")
        def t_probe(p=p):
            info = co.probe_video(fp, p)
            if not info or not info[0]:
                raise RuntimeError(f"probe_video -> {info}")
            im = co._grab_frame(ff, p, 2.0)
            if im is None or im.size != (1280, 720):
                raise RuntimeError("preview frame failed")
        t_probe()

    if "vp9_opus.webm" in inputs:
        @case("download: VP9 -> H.264 *_final.mp4")
        def t_final():
            dst = os.path.join(tmp, "final.mp4")
            co.convert_to_final(ff, inputs["vp9_opus.webm"], dst, 10.0, log=lambda *x: None)
            expect(fp, dst, "h264", "yuv420p", "aac")
        t_final()

    if a.ref:
        import yt_dlp
        from yt_dlp.postprocessor.ffmpeg import FFmpegMergerPP, FFmpegFixupM3u8PP

        def ydl():
            return yt_dlp.YoutubeDL({"ffmpeg_location": a.bindir, "quiet": True, "no_warnings": True})

        for v, au, ext in (("av1_only.mp4", "audio.m4a", "mp4"), ("vp9_only.webm", "audio.webm", "webm"),
                           ("av1_only.mp4", "audio.webm", "mkv")):
            @case(f"yt-dlp merge {v} + {au} -> .{ext}")
            def t_merge(v=v, au=au, ext=ext):
                out = os.path.join(tmp, f"merged_{v.split('.')[0]}_{au.split('.')[1]}.{ext}")
                files = [inputs.get(v) or os.path.join(tmp, v), os.path.join(tmp, au)]
                info = {"filepath": out, "__files_to_merge": files, "ext": ext, "requested_formats": [
                    {"vcodec": "x", "acodec": "none", "protocol": "https", "filepath": files[0]},
                    {"vcodec": "none", "acodec": "x", "protocol": "m3u8_native", "filepath": files[1]}]}
                pp = FFmpegMergerPP(ydl())
                if not pp.available:
                    raise RuntimeError("yt-dlp says ffmpeg is not available")
                pp.run(info)
                expect(fp, out, "av1" if "av1" in v else "vp9", None, "aac" if au.endswith("m4a") else "opus")
            t_merge()

        @case("live (HLS) -> mp4 remux + yt-dlp m3u8 fixup")
        def t_hls():
            out = os.path.join(tmp, "live.mp4")
            sh([ff, "-y", "-v", "error", "-i", os.path.join(tmp, "hls", "live.m3u8"), "-c", "copy",
                "-bsf:a", "aac_adtstoasc", out])
            expect(fp, out, "h264", None, "aac")
            ts = os.path.join(tmp, "live_ts.mp4")
            sh([ref, "-y", "-v", "error", "-i", os.path.join(tmp, "hls", "live.m3u8"), "-c", "copy", "-f", "mpegts", ts])
            FFmpegFixupM3u8PP(ydl()).run({"filepath": ts, "ext": "mp4", "__real_download": True,
                                          "protocol": "m3u8_native", "container": "mp4"})
            expect(fp, ts, "h264", None, "aac")
        t_hls()

    if a.net:
        @case("https input (TLS)")
        def t_https():
            url = "https://raw.githubusercontent.com/Friendzoner49/youtube-chat-overlay/master/assets/icon.png"
            st = streams(fp, url)
            if not st or st[0]["codec_name"] != "png":
                raise RuntimeError(f"https probe -> {st}")
        t_https()

    bad = [r for r in results if not r[1]]
    print(f"\n{len(results) - len(bad)}/{len(results)} passed")
    for n, _, msg in bad:
        print("  FAIL", n, "-", msg.splitlines()[0] if msg else "")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
