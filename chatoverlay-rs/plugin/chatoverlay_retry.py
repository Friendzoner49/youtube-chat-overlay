"""Plugin yt-dlp nho cua ChatOverlay / small yt-dlp plugin used by ChatOverlay.

yt-dlp only retries a live-chat part on HTTP errors; a network error (SSL EOF, timeout, reset) kills the
whole download. This fetches the same part again, up to 3 more rounds, instead of starting over.
"""
import re
import sys
import time

ROUNDS = 3
NET = re.compile(r"ssl|eof|timed? ?out|connection|reset|refused|unreachable|getaddrinfo|"
                 r"remote end closed|incomplete ?read|temporarily|network", re.I)


def _install():
    from yt_dlp.downloader.youtube_live_chat import YoutubeLiveChatFD as FD
    if getattr(FD, "_chat_overlay", False):
        return
    orig = FD._download_fragment

    def patched(self, ctx, frag_url, info_dict, headers=None, request_data=None):
        n = 0
        while True:
            try:
                return orig(self, ctx, frag_url, info_dict, headers, request_data)
            except Exception as e:
                n += 1
                if n > ROUNDS or not NET.search(str(e) or repr(e)):
                    raise
                frag = "%s-Frag%d" % (ctx["tmpfilename"], ctx["fragment_index"])
                for f in (self.temp_name(frag), frag):   # a POST part can't be resumed: drop the partial file
                    self.try_remove(f)
                sys.stderr.write("CHATRETRY %s %d %d\n" % (ctx.get("fragment_index", "?"), n, ROUNDS))
                sys.stderr.flush()
                time.sleep(min(2 ** n, 30))

    FD._download_fragment = patched
    FD._chat_overlay = True


try:
    _install()
except Exception as e:
    sys.stderr.write("CHATRETRY-OFF %r\n" % (e,))
