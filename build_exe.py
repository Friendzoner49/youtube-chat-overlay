# -*- coding: utf-8 -*-
"""
build_exe.py — đóng gói app thành ChatOverlay\\ChatOverlay.exe (bấm đúp là chạy, không cần cài Python).
Build the app into ChatOverlay\\ChatOverlay.exe (double-click to run, no Python needed).

    python build_exe.py                  # ffmpeg dùng cái có trên máy / uses the ffmpeg on the machine
    python build_exe.py --bundle-ffmpeg  # kèm FFmpeg đầy đủ tải về (~200 MB) / ship a downloaded full FFmpeg (~200 MB)
    python build_exe.py --ffmpeg-dir DIR # kèm FFmpeg tối giản (bản phát hành, xem ffmpeg-build/build_ffmpeg.sh) / minimal FFmpeg (release)

- Cập nhật yt-dlp trước khi build (YouTube hay đổi, yt-dlp cần mới). Cần có sẵn Pillow và PyInstaller.
  Updates yt-dlp first (YouTube changes often, yt-dlp must be recent). Needs Pillow and PyInstaller installed.
- Dạng thư mục (onedir), không phải 1 file: khởi động nhanh, không giải nén vào %TEMP% (ổ C) mỗi lần chạy.
  Folder build (onedir), not one-file: starts fast and never unpacks into %TEMP% (drive C) on each launch.
- File tạm của PyInstaller nằm trong thư mục làm việc (settings.json → work_dir), không ghi vào ổ C.
  PyInstaller's temp files go to the work folder (settings.json → work_dir), not drive C.
"""
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import time
import urllib.request
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
NAME = "ChatOverlay"
# Thư viện lớn có thể có sẵn trong môi trường Python nhưng app không dùng -> loại ra cho nhẹ.
# Big libraries that may be installed but are not used by the app -> keep them out of the build.
EXCLUDES = ["numpy", "scipy", "pandas", "matplotlib", "torch", "onnxruntime", "ctranslate2", "transformers",
            "huggingface_hub", "av", "imageio", "cv2", "PyQt5", "PyQt6", "PySide2", "PySide6", "IPython",
            "jupyter", "notebook", "pytest",
            "cryptography", "secretstorage", "setuptools", "pkg_resources",   # yt-dlp/app không import (đã thử) / unused, tested
            "PIL._avif"]   # AVIF (7,8 MB) app không dùng: avatar/emoji là JPEG/PNG/WebP / AVIF unused (7.8 MB)


def work_dir():
    try:
        with open(os.path.join(HERE, "settings.json"), "r", encoding="utf-8") as f:
            w = json.load(f).get("work_dir", "")
        if w:
            return w
    except Exception:
        pass
    return os.path.join(HERE, "work")


def set_folder_icon(folder, icon=NAME + ".exe,0"):
    """Windows: thư mục ChatOverlay hiện logo của app trong Explorer (desktop.ini). / Folder shows the app logo."""
    if os.name != "nt":
        return
    ini = os.path.join(folder, "desktop.ini")
    if os.path.exists(ini):
        subprocess.run(["attrib", "-h", "-s", ini], check=False)
    with open(ini, "w", encoding="utf-16", newline="\r\n") as f:   # Explorer đọc được desktop.ini Unicode
        f.write(f"[.ShellClassInfo]\nIconResource={icon}\n")
    subprocess.run(["attrib", "+h", "+s", ini], check=False)
    subprocess.run(["attrib", "+r", folder], check=False)   # Explorer chỉ đọc desktop.ini khi thư mục có cờ R/S
    refresh_icons(folder)


def refresh_icons(path=None):
    """Báo Explorer vẽ lại biểu tượng, không cần khởi động lại máy. / Tell Explorer to redraw icons."""
    if os.name != "nt":
        return
    import ctypes
    shell32 = ctypes.windll.shell32
    if path:
        shell32.SHChangeNotify(0x00002000, 0x0005, ctypes.c_wchar_p(path), None)   # SHCNE_UPDATEITEM, SHCNF_PATHW
    shell32.SHChangeNotify(0x08000000, 0x0000, None, None)                         # SHCNE_ASSOCCHANGED


# FFmpeg dựng sẵn cho Windows (bản "shared": ffmpeg.exe, ffprobe.exe + DLL; có NVENC và libx264, theo GPL).
# Prebuilt Windows FFmpeg ("shared": ffmpeg.exe, ffprobe.exe + DLLs; has NVENC and libx264, GPL).
# Nhánh 8.1 ổn định đứng trước, bản master làm dự phòng. / Stable 8.1 branch first, master as fallback.
FFMPEG_URLS = [
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-n8.1-latest-win64-gpl-shared-8.1.zip",
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl-shared.zip",
]


def download(url, dst, tries=4):
    """Tải có thử lại (mạng/VPN hay rớt). / Download with retries (network/VPN drops)."""
    for i in range(1, tries + 1):
        try:
            print(f"> download {url} (try {i}/{tries})", flush=True)
            with urllib.request.urlopen(url, timeout=60) as r, open(dst, "wb") as f:
                shutil.copyfileobj(r, f, 1 << 20)
            return
        except Exception as e:
            print("  failed:", e, flush=True)
            if i == tries:
                raise
            time.sleep(5 * i)


def bundle_ffmpeg(dist, work):
    """Đặt ffmpeg + ffprobe vào ChatOverlay\\ffmpeg\\bin để người dùng không phải cài gì thêm.
    Put ffmpeg + ffprobe into ChatOverlay\\ffmpeg\\bin so users install nothing extra (find_tool looks there)."""
    if os.name != "nt":
        print("bundle_ffmpeg: Windows only, skipped.")
        return
    zpath = os.path.join(work, "ffmpeg.zip")
    err = None
    for url in FFMPEG_URLS:
        try:
            download(url, zpath)
            err = None
            break
        except Exception as e:
            err = e
    if err:
        raise SystemExit(f"Cannot download FFmpeg: {err}")
    dest = os.path.join(dist, "ffmpeg")
    shutil.rmtree(dest, ignore_errors=True)
    os.makedirs(os.path.join(dest, "bin"))
    with zipfile.ZipFile(zpath) as z:
        for n in z.namelist():
            parts = n.split("/")
            base = parts[-1]
            if not base:
                continue
            if len(parts) >= 3 and parts[-2] == "bin" and base.lower().endswith((".exe", ".dll")) \
                    and not base.lower().startswith("ffplay"):
                with z.open(n) as src, open(os.path.join(dest, "bin", base), "wb") as out:
                    shutil.copyfileobj(src, out)
            elif len(parts) == 2 and base.upper().startswith("LICENSE"):
                with z.open(n) as src, open(os.path.join(dest, base), "wb") as out:
                    shutil.copyfileobj(src, out)
    with open(os.path.join(dest, "README.txt"), "w", encoding="utf-8") as f:
        f.write("FFmpeg (GPL build by BtbN) is bundled unmodified so ChatOverlay works out of the box.\n"
                "Build / binaries: https://github.com/BtbN/FFmpeg-Builds\n"
                "FFmpeg source:    https://ffmpeg.org/download.html\n"
                "Licence text:     LICENSE.txt in this folder.\n")
    os.remove(zpath)
    for exe in ("ffmpeg.exe", "ffprobe.exe"):
        if not os.path.isfile(os.path.join(dest, "bin", exe)):
            raise SystemExit(f"{exe} missing from the FFmpeg archive")
    print("FFmpeg bundled:", dest, flush=True)


def copy_ffmpeg(dist, src):
    """Bản phát hành: chép FFmpeg tối giản đã build sẵn (ffmpeg-build/build_ffmpeg.sh) vào ChatOverlay\\ffmpeg.
    Release build: copy the prebuilt minimal FFmpeg (ffmpeg-build/build_ffmpeg.sh) into ChatOverlay\\ffmpeg."""
    dest = os.path.join(dist, "ffmpeg")
    shutil.rmtree(dest, ignore_errors=True)
    os.makedirs(os.path.join(dest, "bin"))
    for f in os.listdir(os.path.join(src, "bin")):
        if f.lower().endswith((".exe", ".dll")) or (os.name != "nt" and f in ("ffmpeg", "ffprobe")):
            shutil.copy2(os.path.join(src, "bin", f), os.path.join(dest, "bin", f))
    for f in ("LICENSE.txt", "README.txt"):
        if os.path.isfile(os.path.join(src, f)):
            shutil.copy2(os.path.join(src, f), os.path.join(dest, f))
    if os.path.isdir(os.path.join(src, "licenses")):
        shutil.copytree(os.path.join(src, "licenses"), os.path.join(dest, "licenses"))
    for exe in ("ffmpeg", "ffprobe"):
        if not os.path.isfile(os.path.join(dest, "bin", exe + (".exe" if os.name == "nt" else ""))):
            raise SystemExit(f"{exe} missing from {src}")
    print("FFmpeg copied:", dest, flush=True)


def run(cmd, **kw):
    print(">", " ".join(cmd), flush=True)
    subprocess.run(cmd, check=True, **kw)


def main():
    work = os.path.join(work_dir(), "pyinstaller")
    os.makedirs(work, exist_ok=True)
    env = dict(os.environ, PYINSTALLER_CONFIG_DIR=os.path.join(work, "config"),
               TMP=os.path.join(work, "tmp"), TEMP=os.path.join(work, "tmp"))
    os.makedirs(env["TMP"], exist_ok=True)

    run([sys.executable, "-m", "pip", "install", "--upgrade", "--no-cache-dir", "yt-dlp[default]"], env=env)   # [default] kèm yt-dlp-ejs
    need = [p for m, p in (("PIL", "pillow"), ("PyInstaller", "pyinstaller")) if importlib.util.find_spec(m) is None]
    if need:
        run([sys.executable, "-m", "pip", "install", "--no-cache-dir", *need], env=env)

    dist = os.path.join(HERE, NAME)
    kept = None
    if os.path.isdir(dist):
        try:                         # giữ cài đặt của bản .exe cũ / keep the old build's settings
            with open(os.path.join(dist, "settings.json"), "rb") as f:
                kept = f.read()
        except OSError:
            pass
        if os.name == "nt":
            subprocess.run(["attrib", "-r", dist], check=False)
        shutil.rmtree(dist)          # bản build cũ / previous build
    cmd = [sys.executable, "-m", "PyInstaller", "--noconfirm", "--clean", "--windowed", "--onedir",
           "--name", NAME, "--distpath", HERE, "--workpath", os.path.join(work, "build"),
           "--specpath", work,
           "--icon", os.path.join(HERE, "assets", "icon.ico"),                    # logo file .exe / exe icon
           "--add-data", os.path.join(HERE, "assets") + os.pathsep + "assets"]    # logo cửa sổ / window icon
    for m in EXCLUDES:
        cmd += ["--exclude-module", m]
    run(cmd + [os.path.join(HERE, "chat_overlay.py")], env=env)

    # Cài đặt: giữ của bản .exe cũ, nếu chưa có thì chép từ bản .py
    # Settings: keep the old build's, otherwise copy the .py version's
    src, dst = os.path.join(HERE, "settings.json"), os.path.join(dist, "settings.json")
    if kept is not None:
        with open(dst, "wb") as f:
            f.write(kept)
    elif os.path.isfile(src):
        shutil.copy2(src, dst)
    # Dữ liệu múi giờ của Tcl (~2 MB) app không dùng. / Tcl time-zone data (~2 MB) is unused by the app.
    shutil.rmtree(os.path.join(dist, "_internal", "_tcl_data", "tzdata"), ignore_errors=True)
    if "--ffmpeg-dir" in sys.argv:       # bản phát hành: FFmpeg tối giản / release build: minimal FFmpeg
        copy_ffmpeg(dist, os.path.abspath(sys.argv[sys.argv.index("--ffmpeg-dir") + 1]))
    elif "--bundle-ffmpeg" in sys.argv:  # kèm FFmpeg đầy đủ (~200 MB) / ship the full FFmpeg (~200 MB)
        bundle_ffmpeg(dist, env["TMP"])
    set_folder_icon(dist)
    print("\nDONE / XONG:", os.path.join(dist, NAME + ".exe"))


if __name__ == "__main__":
    main()
