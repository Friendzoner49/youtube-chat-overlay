"""Cau noi tien ich, App khac giao viec, hang doi con sau khi mo lai (co cua so, can DISPLAY)."""
import json,os,struct,subprocess,sys,tempfile,time,urllib.request,socket,shutil,threading
HERE=os.path.dirname(os.path.abspath(__file__)); EXE=os.path.abspath(sys.argv[1])
s=socket.socket(); s.bind(("127.0.0.1",0)); P=s.getsockname()[1]; s.close()
F=subprocess.Popen([sys.executable,HERE+"/fake.py",str(P)]); time.sleep(.6); import atexit,signal; atexit.register(F.kill); signal.signal(signal.SIGTERM,lambda *a:sys.exit(9)); B=f"http://127.0.0.1:{P}"; T=tempfile.mkdtemp(); ok=bad=0
def ctl(**k): return json.load(urllib.request.urlopen(urllib.request.Request(B+"/ctl",json.dumps(k).encode() if k else None,method="POST" if k else "GET")))
def check(n,c,x=""):
    global ok,bad
    if c: ok+=1
    else: bad+=1; print("HONG:",n,str(x)[:1200])
CK="\n".join("\t".join((".youtube.com","TRUE","/","TRUE","0",a,b)) for a,b in dict(SAPISID="sapi/secret",LOGIN_INFO="li").items())+"\n"
def home():
    h=tempfile.mkdtemp(dir=T)
    for d in ("/Downloads","/bin","/v","/ChatOverlay"): os.makedirs(h+d)
    shutil.copy(EXE,h+"/bin/ChatOverlay"); open(h+"/bin/ffmpeg","w").write("#!/bin/sh\nfor x; do l=$x; done\ncase \"$*\" in *lavfi*) exit 1;; esac\necho ghep > \"$l\"\n"); os.chmod(h+"/bin/ffmpeg",0o755); return h
def env(h): return {**os.environ,"HOME":h,"LANG":"vi_VN","CHAT_OVERLAY_TEST_YT":B,"CHAT_OVERLAY_YTDLP":HERE+"/fake_ytdlp.py","FAKE_DIR":h,"HTTPS_PROXY":"","https_proxy":""}
class Ext:
    """dong vai tien ich trong mot ho so Chrome"""
    def __init__(s,h,ck,ver=None):
        s.p=subprocess.Popen([h+"/bin/ChatOverlay","chrome-extension://x/"],env=env(h),stdin=subprocess.PIPE,stdout=subprocess.PIPE); s.ck,s.ver,s.got=ck,ver,[]
        threading.Thread(target=s.loop,daemon=True).start()
    def loop(s):
        while True:
            n=s.p.stdout.read(4)
            if len(n)<4: return
            m=json.loads(s.p.stdout.read(struct.unpack("<I",n)[0])); s.got.append(m)
            if m["cmd"]=="ping": r=dict(ok=True,pong=True,**({"version":s.ver} if s.ver else {}))
            elif m["cmd"]=="export": r=dict(ok=True,cookies=s.ck,count=2)
            elif m["cmd"]=="studio" and s.ver:
                b=m["tries"][0]["body"]; v=b.get("videoId") or b["videoIds"][0]
                j={"videos":[{"videoId":v,"title":"Qua trang Studio"}]} if "videos" in m["tries"][0]["path"] else {"t":[{"ttsTrackId":{"lang":"vi","kind":"asr"},"captionSegments":{"segments":[{"startTimeMs":"0","durationMs":"900","text":"từ trang"}]}}]}
                r=dict(ok=True,status=200,json=j)
            else: continue
            b=json.dumps(r).encode(); s.p.stdin.write(struct.pack("<I",len(b))+b); s.p.stdin.flush()
def cli(h,*a): r=subprocess.run([h+"/bin/ChatOverlay",*a,"--out",h+"/o"],env=env(h),capture_output=True,text=True,timeout=60); return r.returncode,r.stdout+r.stderr
Y="https://www.youtube.com/watch?v="
# tien ich cu 1.1 van dung duoc; hai ho so Chrome cung luc
h=home(); a=Ext(h,"# trong\n"); e=Ext(h,CK); time.sleep(.6)
c,o=cli(h,"--subs",Y+"UNLISTEDbb1"); check("cookie tu tien ich cu, ho so thu hai",c==0 and "Không công khai" in o and "từ Studio" in o,o)
ctl(mode="block"); c,o=cli(h,"--subs",Y+"PRIVATEaaa1"); check("tien ich cu khong treo khi Studio chan",c==0 and "trang xem" in o,o)
for x in (a,e): x.p.stdin.close(); x.p.wait(5)
check("don tep cong",not os.listdir(h+"/ChatOverlay/relays"),os.listdir(h+"/ChatOverlay/relays"))
h=home(); e=Ext(h,CK,"1.3"); time.sleep(.6); c,o=cli(h,"--subs",Y+"PRIVATEaaa1")
check("Studio chan thi di qua trang",c==0 and "Hỏi lại qua tiện ích" in o and "từ Studio của Kênh A" in o and any(m["cmd"]=="studio" and "context" not in m["tries"][0]["body"] for m in e.got),o); e.p.stdin.close()
# cua so app: App khac giao, dong giua chung, mo lai
ctl(mode="",slow=0.02,fail={}); h=home(); D=h+"/ChatOverlay/"
json.dump(dict(enabled=True,items=[dict(id="PUBLICvid01",dir=h+"/v",title="App khac giao",retry=0),dict(id="xau",dir="/",title="x")]),open(D+"auto-queue.json","w"))
json.dump(dict(v=1,jobs=[dict(id=5,vid="UNLISTEDbb1",title="",kind="subs",dir=h+"/v",maxH=0,lang="vi",state="run"),dict(id=6,vid="khongdung/../x",kind="subs",dir=h+"/v",state="wait")]),open(D+"hang-doi.json","w"))
st=lambda:json.load(open(D+"auto-status.json"))["items"]["PUBLICvid01"]
def wait(f,n=25):
    t=time.time()
    while time.time()-t<n:
        try:
            if f(): return True
        except Exception: pass
        time.sleep(.2)
    return False
p=subprocess.Popen([h+"/bin/ChatOverlay"],env=env(h),stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
check("App khac: dang tai",wait(lambda:st()["state"]=="running" and st()["pct"]>5),"")
time.sleep(1); check("viec cu dung cho, khong tu chay",not any("srt" in x for x in os.listdir(h+"/v")))
wid=subprocess.run(["xdotool","search","--onlyvisible","--name","^ChatOverlay$"],capture_output=True,text=True).stdout.split()
j=json.load(open(D+"link.json")); c=socket.create_connection(("127.0.0.1",j["port"])); c.sendall((json.dumps(dict(token=j["token"],url="https://youtu.be/abcdefghijk"))+"\n").encode()); check("nhan link",c.recv(9)==b"ok\n")
c=socket.create_connection(("127.0.0.1",j["port"])); c.sendall(b'{"token":"sai","url":"https://youtu.be/abcdefghijk"}\n'); check("sai ma",c.recv(9)==b"no\n")
if len(sys.argv)>2 and wid: time.sleep(.6); subprocess.run(["import","-window",wid[0],sys.argv[2]])
json.dump(dict(enabled=False,items=[]),open(D+"auto-queue.json","w")); check("App khac tat: dung va giu phan da tai",wait(lambda:st()["state"]=="queued") and any(x.endswith(".map") for x in os.listdir(h+"/v")),os.listdir(h+"/v"))
ctl(slow=0.0); json.dump(dict(enabled=True,items=[dict(id="PUBLICvid01",dir=h+"/v",title="App khac giao",retry=0)]),open(D+"auto-queue.json","w"))
check("App khac bat lai: tai tiep toi xong",wait(lambda:st()["state"]=="done" and len(st()["files"])==2),"")
p.terminate(); p.wait(5); q=json.load(open(D+"hang-doi.json"))["jobs"]; check("hang doi con nguyen, muc xau bi bo",[x["vid"] for x in q]==["UNLISTEDbb1"] and q[0]["state"]=="wait",q)
print(f"dat {ok}, hong {bad}"); F.kill(); shutil.rmtree(T,ignore_errors=True); sys.exit(bad>0)
