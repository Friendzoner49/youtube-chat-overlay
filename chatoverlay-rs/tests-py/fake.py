"""YouTube va Studio gia, chi de thu tren may nay. / A fake YouTube + Studio for local tests only.
Hai tai khoan Google: 0 (kenh A va kenh phu P=777), 1 (kenh B). Tai khoan 2 da dang xuat."""
import hashlib,json,re,sys,threading,time,urllib.parse as U
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
S=dict(mode="",log=[],fail={},slow=0.0)
SAP="sapi/secret"; ORI="https://studio.youtube.com"
OWN={(0,""):("UCaaa",["PRIVATEaaa1","NOCAPTIONS1"]),(0,"777"):("UCppp",["BRANDvideo1"]),(1,""):("UCbbb",["UNLISTEDbb1"])}
T={"PRIVATEaaa1":"Tâm sự 26/12: riêng tư?","BRANDvideo1":"Kênh phụ","UNLISTEDbb1":"Không công khai","NOCAPTIONS1":"Vừa tải lên"}
BIG=bytes((i*7+i//251)%256 for i in range(1<<16))*(20*16+5)   # ~21 MB
def seg(n,t="Câu"): return [{"startTimeMs":str(i*4000+480),"durationMs":"5200","text":f"{t} thứ {i}\nnửa sau  "} for i in range(n)]
class H(BaseHTTPRequestHandler):
    protocol_version="HTTP/1.1"
    def log_message(s,*a):pass
    def out(s,c,b,ct="application/json",h={}):
        b=b if isinstance(b,bytes) else (b if isinstance(b,str) else json.dumps(b,ensure_ascii=False)).encode()
        s.send_response(c); s.send_header("Content-Type",ct); s.send_header("Content-Length",str(len(b)))
        for k,v in h.items(): s.send_header(k,v)
        s.end_headers(); s.wfile.write(b)
    def authed(s):
        ck=s.headers.get("Cookie") or ""
        return "SAPISID="+SAP in ck and "LOGIN_INFO=li" in ck and S["mode"]!="expired"
    def do_POST(s): s.go(s.rfile.read(int(s.headers.get("Content-Length") or 0)))
    def do_GET(s): s.go(b"")
    def go(s,body):
        u=U.urlparse(s.path); q={k:v[0] for k,v in U.parse_qs(u.query).items()}; p=u.path
        if p=="/ctl": S.update(json.loads(body)) if body else None; return s.out(200,S)
        if not p.startswith("/file"): S["log"].append(f"{s.command} {p} u={s.headers.get('X-Goog-AuthUser')} p={s.headers.get('X-Goog-PageId')} ck={'yes' if s.headers.get('Cookie') else 'no'}")
        if p.startswith("/file/"):
            if S["mode"]=="gone" and "n=2" not in u.query: return s.out(403,b"")
            m=re.match(r"bytes=(\d+)-(\d+)",s.headers.get("Range") or ""); n=len(BIG)
            if not m: return s.out(200,BIG,"video/mp4")
            a,b=int(m[1]),min(int(m[2]),n-1); d=BIG[a:b+1]
            s.send_response(206); s.send_header("Content-Range",f"bytes {a}-{b}/{n}"); s.send_header("Content-Length",str(len(d))); s.end_headers()
            cut=S["fail"].get("cut") and a and time.time()*1000%3<1
            for i in range(0,len(d),65536):
                if cut and i>300000: s.close_connection=True; s.connection.close(); return
                s.wfile.write(d[i:i+65536]); time.sleep(S["slow"])
            return
        if p=="/www.youtube.com/getAccountSwitcherEndpoint":
            if not s.authed(): return s.out(302,b"",h={"Location":"https://accounts.google.com/ServiceLogin"})
            if S["mode"]=="noswitch": return s.out(404,b"")
            it=lambda n,u,t=[]:{"accountItem":{"accountName":{"simpleText":n},"hasChannel":True,"serviceEndpoint":{"selectActiveIdentityEndpoint":{"supportedTokens":[{"accountSigninToken":{"signinUrl":u}}]+t}}}}
            v={"data":{"x":[it("Kênh A","/signin?authuser=0"),it("Kênh phụ","/signin?authuser=0&pageid=777",[{"pageIdToken":{"pageId":"777"}}]),it("Kênh B","/signin?authuser=1"),it("Kênh C","/signin?authuser=2")]}}
            return s.out(200,")]}'\n"+json.dumps(v,ensure_ascii=False))
        if p=="/studio.youtube.com/":
            n=int(q.get("authuser","0"))
            if not s.authed() or n>=2: return s.out(302,b"",h={"Location":"https://accounts.google.com/ServiceLogin?x"})
            c=dict(INNERTUBE_CONTEXT={"client":{"clientName":62,"clientVersion":"1.20261220"},"user":{},"request":{}},INNERTUBE_API_KEY="K",EATS=f"eats{n}",SESSION_INDEX=str(n),LOGGED_IN=True,CHANNEL_ID=OWN[(n,"")][0],DATASYNC_ID=f"d{n}")
            return s.out(200,"<html><script>ytcfg.set("+json.dumps(c)+");</script>","text/html")
        if p.startswith("/studio.youtube.com/youtubei/v1/"):
            cmd=p.split("/v1/")[1]; b=json.loads(body); au=s.headers.get("Authorization") or ""
            m=re.match(r"SAPISIDHASH (\d+)_(\w+)",au)
            if not s.authed() or not m or hashlib.sha1(f"{m[1]} {SAP} {ORI}".encode()).hexdigest()!=m[2] or s.headers.get("Origin")!=ORI: return s.out(401,{"error":{"message":"Request had invalid authentication credentials"}})
            n=int(s.headers.get("X-Goog-AuthUser")); pg=s.headers.get("X-Goog-PageId") or ""
            if b["context"]["request"].get("eats")!=f"eats{n}" or b["context"]["user"].get("onBehalfOfUser","")!=pg: return s.out(400,{"error":{"message":"bad context"}})
            if S["mode"]=="block": return s.out(400,{"error":{"message":"Precondition check failed."}})
            ch,vids=OWN[(n,pg)]
            if cmd=="creator/get_creator_videos":
                return s.out(200,{"videos":[{"videoId":i,"title":T[i],"channelId":ch} for i in b["videoIds"] if i in vids]})
            if b["videoId"] not in vids: return s.out(403,{"error":{"message":"The caller does not have permission"}})
            if cmd=="globalization/get_video_translations":
                if b["videoId"]=="NOCAPTIONS1": return s.out(200,{"translations":[]})
                return s.out(200,{"translations":[{"languageCode":"en","captionsTranslations":[{"ttsTrackId":{"lang":"en","kind":"","name":""}}]},{"languageCode":"vi","captionsTranslations":[{"ttsTrackId":{"lang":"vi","kind":"asr","name":""},"status":"TRANSLATION_STATUS_DRAFT"}]}]})
            if cmd=="globalization/get_captions_translation":
                if b["videoId"]=="NOCAPTIONS1": return s.out(404,{"error":{"message":"not found"}})
                t=b["ttsTrackId"]; return s.out(200,{"translation":{"languageCode":t["lang"],"captionsTranslations":[{"ttsTrackId":t,"captionSegments":{"segments":seg(300,"Tự động" if t["kind"] else "Bản")}}]}})
        if p=="/tt": return s.out(200,{"events":[{"tStartMs":i*3000,"dDurationMs":5000,"segs":[{"utf8":"trang xem"},{"utf8":f" {i}"}]} for i in range(40)]})
        s.out(404,b"{}")
if __name__=="__main__":
    ThreadingHTTPServer.handle_error=lambda *a:None
    ThreadingHTTPServer(("127.0.0.1",int(sys.argv[1])),H).serve_forever()
