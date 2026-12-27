"""Tai chat qua hang doi trong cua so that: them, tam dung, tiep tuc, huy, hoan tac, mo lai. python3 t_undo.py <ChatOverlay> [thu muc anh]"""
import json,os,subprocess,sys,tempfile,time,shutil,socket,atexit
HERE=os.path.dirname(os.path.abspath(__file__)); EXE=os.path.abspath(sys.argv[1]); SHOT=sys.argv[2] if len(sys.argv)>2 else ""
s=socket.socket(); s.bind(("127.0.0.1",0)); P=s.getsockname()[1]; s.close()
F=subprocess.Popen([sys.executable,HERE+"/fake.py",str(P)]); atexit.register(F.kill); T=tempfile.mkdtemp(); atexit.register(shutil.rmtree,T,True); ok=bad=0
def check(n,c,x=""):
    global ok,bad
    if c: ok+=1
    else: bad+=1; print("HONG:",n,str(x)[:900])
h=T+"/h"; D=h+"/ChatOverlay/"; O=h+"/Downloads/"
for d in ("/Downloads","/bin","/ChatOverlay","/v"): os.makedirs(h+d)
shutil.copy(EXE,h+"/bin/ChatOverlay")
json.dump({"tab":"chat","lang":"vi","jobs_max":1,"theme":os.environ.get("NEN","dark")},open(h+"/bin/settings.json","w"))
E={**os.environ,"HOME":h,"LANG":"C.UTF-8","CHAT_OVERLAY_TEST_YT":f"http://127.0.0.1:{P}","CHAT_OVERLAY_YTDLP":HERE+"/fake_ytdlp.py","FAKE_DIR":h,"HTTPS_PROXY":"","https_proxy":"","FAKE_CHAT":"30","CHAT_OVERLAY_TEST_POS":T+"/pos.json"}
p=w=None
def x(*a): return subprocess.run(["xdotool",*map(str,a)],capture_output=True,text=True).stdout.split()
def opn():
    global p,w
    p=subprocess.Popen([h+"/bin/ChatOverlay"],env=E,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); atexit.register(p.kill); w=None
    for _ in range(60):
        w=(x("search","--onlyvisible","--pid",p.pid,"--name","ChatOverlay") or [None])[-1]
        if w: break
        time.sleep(.1)
    x("windowmove",w,0,0); x("windowfocus",w); time.sleep(.7)
def cls(): p.terminate(); p.wait(9)
def click(k):
    for i in range(20):
        try: a,b=json.load(open(T+"/pos.json"))[k]; break
        except (ValueError,KeyError,OSError):
            if i==19: raise
            time.sleep(.1)
    x("mousemove","--window",w,a,b,"click",1); time.sleep(.35)
def shot(n):
    if SHOT: subprocess.run(["import","-window",w,f"{SHOT}/{n}.png"])
def jobs(): time.sleep(1.3); return {j["vid"]:j for j in json.load(open(D+"hang-doi.json"))["jobs"]}
def add(*v): click("link"); x("type","--delay",3," ".join("https://youtu.be/"+i for i in v)); time.sleep(.25); x("key","Return"); time.sleep(.5)
files=lambda:sorted(f for f in os.listdir(O) if "chat" in f)
lines=lambda f:len(open(O+f).read().split("\n"))-1
def wait(f,n=12):
    t=time.time()
    while time.time()-t<n:
        try:
            if f(): return True
        except Exception: pass
        time.sleep(.2)
    return False
A="Công khai： một⧸hai [PUBLICvid01].live_chat.json"
# 1. tam dung, dong app, mo lai, tiep tuc: chat du 30 dong, khong lap
opn(); add("PUBLICvid01"); check("dang tai",wait(lambda:any(f.endswith(".part") for f in files())),files()); time.sleep(.8)
click("p-PUBLICvid01"); j=jobs(); shot("tam-dung"); check("tam dung",j["PUBLICvid01"]["state"]=="paused" and not files(),(j,files()))
cls(); opn(); check("mo lai van tam dung",jobs()["PUBLICvid01"]["state"]=="paused" and not files()); click("p-PUBLICvid01")
check("tiep tuc toi xong",wait(lambda:A in files())); time.sleep(.6); check("khong lap dong",lines(A)==30,lines(A)); shot("xong")
# 2. them nham hai chat, hoan tac khi dang tai, roi lay lai
add("NOSUBSvid01","PRIVATEaaa1"); time.sleep(.7); shot("dang-tai"); click("undo"); time.sleep(.5); j=jobs(); shot("da-hoan-tac")
check("hoan tac khi dang tai",list(j)==["PUBLICvid01"] and files()==[A],(j,files()))
# 3. hoan tac viec da xong: hoi truoc; giu file, lay lai, roi bo vao Thung rac
click("undo"); time.sleep(.4); shot("hoi"); check("chua xoa khi chua hoi",files()==[A] and not jobs(),files())
click("keep"); check("giu file",files()==[A]); click("back"); time.sleep(.4); j=jobs(); check("lay lai viec da xong",j["PUBLICvid01"]["state"]=="done",j)
click("undo"); click("trash"); time.sleep(.4); shot("rac"); TR=h+"/.local/share/Trash/files/"
check("vao Thung rac",not files() and os.path.isdir(TR) and os.listdir(TR)==[A],files())
# 4. file co san tu truoc khong bao gio bi dung toi
open(O+A,"w").write("cu\n"); add("PUBLICvid01"); check("dung lai file co san",wait(lambda:json.load(open(D+"hang-doi.json"))["jobs"][-1]["state"]=="done")); click("undo"); time.sleep(.4); shot("co-san")
check("file co san con nguyen",open(O+A).read()=="cu\n" and not jobs()); os.remove(O+A)
# 5. tam dung tat ca, mo lai van dung, chay tiep
add("PUBLICvid01","NOSUBSvid01"); time.sleep(.6); click("all"); j=jobs(); shot("dung-het"); check("tam dung tat ca",[x["state"] for x in j.values()]==["wait","wait"] and not files(),(j,files()))
cls(); opn(); time.sleep(1); check("mo lai van dung",not files() and len(jobs())==2,files()); shot("mo-lai"); click("all"); check("chay tiep",wait(lambda:len(files())==2 and not any(f.endswith(".part") for f in files()),15),files()); time.sleep(.5)
cls(); os.remove(D+"hang-doi.json"); [os.remove(O+f) for f in files()]
# 6. app khac giao: huy thi khong tu nhan lai, bam thu lai ben kia thi nhan; tam dung con qua lan mo sau
st=lambda:json.load(open(D+"auto-status.json"))["items"]["PUBLICvid01"]
Q=lambda r:json.dump(dict(enabled=True,items=[dict(id="PUBLICvid01",dir=h+"/v",title="App khac giao",retry=r)]),open(D+"auto-queue.json","w"))
open(h+"/bin/ffmpeg","w").write("#!/bin/sh\nfor x; do l=$x; done\ncase \"$*\" in *lavfi*) exit 1;; esac\necho ghep > \"$l\"\n"); os.chmod(h+"/bin/ffmpeg",0o755)
import urllib.request; urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:{P}/ctl",b'{"slow":0.03}',method="POST"))
Q(0); opn(); check("nhan viec app khac",wait(lambda:st()["state"]=="running" and st()["pct"]>3,15)); shot("app-khac")
click("p-PUBLICvid01"); j=jobs(); check("tam dung viec app khac",j.get("PUBLICvid01",{}).get("state")=="paused" and st()["state"]=="queued",(j,st())); cls(); opn(); time.sleep(6)
check("mo lai van tam dung viec app khac",jobs()["PUBLICvid01"]["state"]=="paused" and st()["state"]=="queued",st())
click("x-PUBLICvid01"); time.sleep(6.5); check("huy, khong tu nhan lai",not jobs() and st()["state"]=="failed" and "huỷ" in st()["err"] and not os.listdir(h+"/v"),(st(),os.listdir(h+"/v"))); shot("app-khac-huy")
Q(int(time.time())+2); check("thu lai ben app kia",wait(lambda:st()["state"]=="running",15),st())
# 7. hang doi dai van nam duoi cung, khong day nut Xuat video di; thu gon va mo lai
cls(); os.path.exists(D+"hang-doi.json") and os.remove(D+"hang-doi.json"); json.dump(dict(enabled=False,items=[]),open(D+"auto-queue.json","w")); opn(); time.sleep(.5); pos=lambda:json.load(open(T+"/pos.json"))
add(*[f"NOSUBS{i:05d}" for i in range(5)]); time.sleep(1); a=pos(); add(*[f"NOSUBS{i:05d}" for i in range(5,16)]); time.sleep(1); b=pos(); shot("dai"); check("Xuat video dung yen",a["export"]==b["export"] and b["export"][1]<b["undo"][1],(a,b))
u=b["undo"][1]; click("fold"); time.sleep(.5); shot("thu-gon"); c=pos(); check("thu gon tra cho cho cai dat",c["undo"][1]>u+100,(b,c)); click("fold"); time.sleep(.4); check("mo lai",pos()["undo"][1]==u)
if len(sys.argv)>2: print("anh o",SHOT)
print(f"dat {ok}, hong {bad}"); cls(); sys.exit(bad>0)
