"""Tab Khung chat trong cua so that: cham vi tri, truc thoi gian, cot cai dat, cua so nho. python3 t_khung.py <ChatOverlay> [thu muc anh]"""
import os,random,shutil
g={"__file__":os.path.abspath(__file__),"__name__":"x"}; exec(open(os.path.dirname(os.path.abspath(__file__))+"/t_undo.py").read().split("# 1. tam dung")[0],g); globals().update({k:v for k,v in g.items() if k[:2]!="__"})
C=h+"/v/Buoi toi [abcdefghijk].live_chat.json"
def msg(t,i): return json.dumps({"replayChatItemAction":{"actions":[{"addChatItemAction":{"item":{"liveChatTextMessageRenderer":{"message":{"runs":[{"text":f"tin so {i}"}]},"authorName":{"simpleText":"An"},"id":f"m{i}","timestampUsec":"1"}}}}],"videoOffsetTimeMsec":str(int(t*1000))}})
random.seed(1); L=sorted([i*3 for i in range(200)]+[300+random.random()*30 for _ in range(150)]); open(C,"w").write("\n".join(msg(t,i) for i,t in enumerate(L))+"\n")
pos=lambda k:json.load(open(T+"/pos.json"))[k]
conf=lambda:json.load(open(h+"/bin/settings.json"))
def drag(a,b,y):
    x("mousemove","--window",g["w"],a,y,"mousedown",1); time.sleep(.15)
    for i in range(1,9): x("mousemove","--window",g["w"],round(a+(b-a)*i/8),y); time.sleep(.03)
    x("mouseup",1); time.sleep(.4)
def files_in():
    click("chat"); x("key","ctrl+a"); x("type","--delay",1,C); time.sleep(.3); x("key","Escape"); time.sleep(1)
opn(); g["w"]=g["w"]; x("windowsize",g["w"],1180,790); time.sleep(.4); files_in()
check("co truc thoi gian",wait(lambda:pos("hs")))
for k in ("top-left","left","top-right","right","bottom-right","bottom-left"):
    click("pos-"+k); check("cham "+k,wait(lambda:conf().get("position")==k,3),conf().get("position"))
click("style-bubble"); check("kieu bong bong",wait(lambda:conf().get("style")=="bubble",3)); click("style-text")
click("avatars"); check("tat avatar",wait(lambda:conf().get("avatars") is False,3)); click("avatars")
a,e=pos("hs"),pos("he"); w=e[0]-a[0]; y=a[1]
drag(a[0]+1,a[0]+w*.25,y); drag(e[0]-1,a[0]+w*.5,y); a2,e2=pos("hs"),pos("he")
check("keo thanh dau",abs(a2[0]-a[0]-w*.25)<5,(a,a2,w)); check("keo thanh cuoi",abs(e2[0]-a[0]-w*.5)<5,(e,e2)); shot("keo")
drag(a2[0],e2[0]+w*.2,y); check("hai thanh khong vuot nhau",0<=pos("he")[0]-pos("hs")[0]<4,(pos("hs"),pos("he")))
drag(pos("hs")[0]-2,a[0]+w*.4,y); check("tach hai thanh ra lai",pos("he")[0]-pos("hs")[0]>w*.08,(pos("hs"),pos("he")))
drag(pos("he")[0],e[0]+30,y); check("keo het phai la den het",abs(pos("he")[0]-e[0])<2,pos("he"))
x("mousemove","--window",g["w"],a[0]+w*.9,y,"click",1); time.sleep(2.5); shot("kim")
# xuat that doan ngan: do dai file dung bang khoang giua hai thanh
drag(pos("he")[0],pos("hs")[0]+w*.03,y); n=(pos("he")[0]-pos("hs")[0])/w*597; click("export")
mov=lambda:[f for f in os.listdir(h+"/v") if f.endswith(".mov")]
if check("xuat xong",wait(lambda:mov() and pos("export")==pos("export") and not any("tmp" in f or "part" in f for f in os.listdir(h+"/v")),60),os.listdir(h+"/v")) is None and mov():
    time.sleep(3); r=subprocess.run(["ffmpeg","-i",h+"/v/"+mov()[0]],capture_output=True,text=True).stderr; d=r.split("Duration: ")[1][:11].split(":"); d=int(d[1])*60+float(d[2]); check("do dai doan xuat",abs(d-n)<3,(d,n)); shot("xuat")
ex=pos("export")
click("more"); check("mo tuy chinh khong day nut xuat",pos("export")==ex and "box_only" in json.load(open(T+"/pos.json")),(ex,pos("export"))); click("more")
add("PUBLICvid01","PRIVATEaaa1","NOCAPTIONS1","UNLISTEDbb1"); check("hang doi khong day nut xuat ra ngoai",pos("export")[1]<pos("undo")[1])
click("pos-top-right"); check("cau bao khong che cham vi tri",wait(lambda:conf().get("position")=="top-right",3))
for W,H in ((760,560),(900,640),(1000,600),(1400,960)):
    x("windowsize",g["w"],W,H); time.sleep(.8); q=json.load(open(T+"/pos.json")); shot(f"co-{W}x{H}")
    check(f"{W}x{H}: nut xuat thay duoc",q["export"][0]<W and q["export"][1]+18<q["log"][1] or q["export"][1]+18<q["undo"][1],(q["export"],q["undo"],q["log"]))
    check(f"{W}x{H}: truc thoi gian thay duoc",q["he"][0]<q["export"][0] and q["he"][1]<q["log"][1],q["he"])
    for k in ("tab-subs","tab-video","tab-set","tab-chat"): click(k)
    check(f"{W}x{H}: con song",p.poll() is None if (p:=g["p"]) else 0)
cls(); print(f"{ok} dat, {bad} hong") if not (ok:=g["ok"]) is None and (bad:=g["bad"]) is not None else 0; sys.exit(g["bad"]>0)
