"""Thu phu de va hang doi bang dong lenh voi YouTube gia. python3 t_queue.py <ChatOverlay>"""
import json,os,subprocess,sys,tempfile,time,urllib.request,socket,threading,shutil,signal
HERE=os.path.dirname(os.path.abspath(__file__)); EXE=os.path.abspath(sys.argv[1])
s=socket.socket(); s.bind(("127.0.0.1",0)); P=s.getsockname()[1]; s.close()
F=subprocess.Popen([sys.executable,HERE+"/fake.py",str(P)]); time.sleep(.6)
B=f"http://127.0.0.1:{P}"; T=tempfile.mkdtemp(); ok=bad=0; import atexit; atexit.register(F.kill)
def ctl(**k):
    r=urllib.request.Request(B+"/ctl",json.dumps(k).encode() if k else None,method="POST" if k else "GET"); return json.load(urllib.request.urlopen(r))
CK="\n".join("\t".join((".youtube.com","TRUE","/","TRUE","0",a,b)) for a,b in dict(SAPISID="sapi/secret",LOGIN_INFO="li",SID="x").items())+"\n"
def home(ck=True):
    h=tempfile.mkdtemp(dir=T); os.makedirs(h+"/Downloads"); os.makedirs(h+"/bin"); shutil.copy(EXE,h+"/bin/ChatOverlay")
    if ck: open(h+"/Downloads/cookies.txt","w").write(CK)
    return h
def env(h,**k): return {**os.environ,"HOME":h,"LANG":"vi_VN","CHAT_OVERLAY_TEST_YT":B,"CHAT_OVERLAY_YTDLP":HERE+"/fake_ytdlp.py","FAKE_DIR":h,"HTTPS_PROXY":"","https_proxy":"",**k}
def run(h,*a,**k):
    r=subprocess.run([h+"/bin/ChatOverlay",*a,"--out",h+"/o"],env=env(h,**k),capture_output=True,text=True,timeout=90); return r.returncode,r.stdout+r.stderr
def check(n,c,x=""):
    global ok,bad
    if c: ok+=1
    else: bad+=1; print("HONG:",n,str(x)[:1500])
Y="https://www.youtube.com/watch?v="
# 1. phu de: hai tai khoan, kenh phu, video chua co phu de, video cua nguoi khac
h=home(); ctl(log=[],mode="")
c,o=run(h,"--subs",Y+"PRIVATEaaa1",Y+"UNLISTEDbb1",Y+"BRANDvideo1",Y+"NOCAPTIONS1",Y+"PUBLICvid01",Y+"PRIVATEoth1")
f=sorted(os.listdir(h+"/o")); L=ctl()["log"]
check("du 4 srt",f==sorted(["Công khai： một⧸hai [PUBLICvid01].srt","Kênh phụ [BRANDvideo1].srt","Không công khai [UNLISTEDbb1].srt","Tâm sự 26⧸12： riêng tư？ [PRIVATEaaa1].srt"]),(f,o))
t=open(h+"/o/Tâm sự 26⧸12： riêng tư？ [PRIVATEaaa1].srt").read()
check("srt dung",t.startswith("1\n00:00:00,480 --> 00:00:04,480\nTự động thứ 0\nnửa sau\n\n2\n") and t.count("-->")==300,t[:200])
check("chua co phu de","Studio chưa có phụ đề cho video này" in o,o); check("ghi ket qua tung kenh","PRIVATEoth1: đã hỏi 3 kênh. " in o and o.count("không có video này")>=3,o); check("bao dang xuat Kenh C","đăng nhập lại" in o and "Kênh C" in o,o)
check("nguoi khac","quản lý video này" in o,o); check("ma thoat",c==1,c)
check("chi lenh doc",all("/get" in x or "studio.youtube.com/ " in x or "studio.youtube.com/channel/" in x or "/@" in x or "/tt" in x for x in L),L)
check("khong lo cookie","secret" not in o and "SAPISID" not in o,o)
check("tep cookie tam da xoa",not os.path.exists(h+"/ChatOverlay/tam") ,"")
check("cookie rieng tu",set(open(h+"/ck.log").read().split("\n"))=={"True 600",""},open(h+"/ck.log").read())
check("cookie khong tren dong lenh","secret" not in open(h+"/calls.log").read())
# 2. menu tai khoan hong -> do tung so
h=home(); ctl(mode="noswitch",log=[]); c,o=run(h,"--subs",Y+"UNLISTEDbb1"); check("do tung tai khoan",c==0,o)
# 2b. kenh trung ten, chon kenh, Studio tu choi thi noi dung ly do
h=home(); ctl(mode="onepage",log=[]); c,o=run(h,"--subs",Y+"BRANDvideo1","--channel","@kenh-phu"); check("kenh phu khong co trang Studio rieng",c==0 and "300 dòng" in o,o)
L=ctl()["log"]; check("chi hoi kenh da chon",not any("/v1/" in x and "p=777" not in x for x in L) and any("/v1/" in x for x in L),L)
h=home(); ctl(mode="",log=[]); c,o=run(h,"--subs",Y+"PRIVATEaaa1","--channel","@kênh.b"); check("video khong thuoc kenh da chon","không thuộc kênh đã chọn" in o and "từ Studio" not in o,o)
h=home(); c,o=run(h,"--subs",Y+"PRIVATEaaa1","--channel","@khong-co"); check("kenh khong con","không thấy kênh đã chọn" in o,o)
h=home(); ctl(mode="nocap"); c,o=run(h,"--subs",Y+"PRIVATEaaa1"); check("bi tu choi khong bao la chua co phu de","Studio chưa có phụ đề" not in o and "get_captions_translation" in o and "channel_id" in o and "eats" not in o,o)
# 3. het han, khong cookie, studio chan
h=home(); ctl(mode="expired"); c,o=run(h,"--subs",Y+"NOSUBSvid01"); check("het han","đã hết hạn" in o,o)
h=home(False); ctl(mode=""); c,o=run(h,"--subs",Y+"NOSUBSvid01"); check("khong cookie","chưa lấy được cookie" in o,o)
h=home(); ctl(mode="block"); c,o=run(h,"--subs",Y+"PRIVATEaaa1"); check("studio chan, trang xem do","Precondition" in o and c==0,o)
# 4. video: ghep, chat, khong chat, rot mang, mot loi khong chan cai khac
ctl(mode="",slow=0.0,fail={"cut":1}); h=home()
import ctypes
shutil.copy  # ffmpeg that: tep gia khong giai ma duoc nen dung ffmpeg gia
open(h+"/bin/ffmpeg","w").write("#!/bin/sh\nfor x; do l=$x; done\ncase \"$*\" in *lavfi*) exit 1;; esac\necho ghep > \"$l\"\n"); os.chmod(h+"/bin/ffmpeg",0o755)
t0=time.time(); c,o=run(h,"--get",Y+"PUBLICvid01",Y+"NOCHATvideo",Y+"NETDROPvid1","--kind","all"); f=sorted(os.listdir(h+"/o"))
check("video + chat",f==["Công khai： một⧸hai [PUBLICvid01].live_chat.json","Công khai： một⧸hai [PUBLICvid01].mp4","Video NOCHATvideo [NOCHATvideo].mp4"],(f,o))
check("loi rieng",c==1 and "Mất kết nối tới YouTube" in o and "không có live chat replay" in o,o)
# 5. link het han -> xin link moi
h=home(); shutil.copy(sys.executable,"/dev/null") if 0 else None
ctl(mode="gone",fail={}); c,o=run(h,"--get",Y+"PUBLICvid01","--kind","video"); check("link het han",c==0 and "xin link mới" in o,o)
import hashlib; d=[x for x in os.listdir(h+"/o")]; sys.path.insert(0,HERE)
import fake; check("tep dung tung byte",len(d)==1 and hashlib.sha1(open(h+"/o/"+d[0],"rb").read()).digest()==hashlib.sha1(fake.BIG).digest(),d)
# 6. het cho o dia
h=home(); ctl(mode=""); c,o=run(h,"--get",Y+"PUBLICvid01",CHAT_OVERLAY_TEST_FREE="400000000"); check("het cho","không đủ chỗ" in o and c==1,o)
# 7. chi tai chat roi xuat khung chat tu link
h=home(); ctl(mode=""); r=subprocess.run([h+"/bin/ChatOverlay",Y+"PUBLICvid01","--download-dir",h+"/c","--preview","1","--no-download","--size","640x360"],env=env(h),capture_output=True,text=True,timeout=60)
f=os.listdir(h+"/c") if os.path.isdir(h+"/c") else []; check("chi tai chat, khong tai video",any(x.endswith(".live_chat.json") for x in f) and not any(x.endswith((".mp4",".webm",".mkv")) for x in f),(f,r.stdout))
print(f"dat {ok}, hong {bad}"); F.kill(); shutil.rmtree(T,ignore_errors=True); sys.exit(bad>0)
