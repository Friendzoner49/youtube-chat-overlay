#!/usr/bin/env python3
"""yt-dlp gia: dung cho hang doi. / Fake yt-dlp for the queue tests."""
import json,os,sys,time
a=sys.argv[1:]; B=os.environ["CHAT_OVERLAY_TEST_YT"]; D=os.environ["FAKE_DIR"]
if a==["--version"]: print("2026.12.12"); sys.exit()
open(D+"/calls.log","a").write(json.dumps(a)+"\n")
if "--cookies" in a:
    p=a[a.index("--cookies")+1]; open(D+"/ck.log","a").write(f"{'LOGIN_INFO' in open(p).read()} {oct(os.stat(p).st_mode)[-3:]}\n")
v=a[-1].split("v=")[-1]
if "--sub-langs" in a:
    o=a[a.index("-o")+1].replace("%(ext)s","live_chat.json").replace("%%","%")
    if v=="NOCHATvideo": sys.exit(0)
    # nhu yt-dlp that: ghi noi vao tep .part da co, khong tai tiep duoc cho do
    n=int(os.environ.get("FAKE_CHAT","3"))
    with open(o+".part","a") as f:
        for i in range(n): f.write('{"x":%d}\n'%i); f.flush(); print("CHATP",i*900000,flush=True); time.sleep(.1)
    os.replace(o+".part",o); sys.exit(0)
if "-J" in a:
    if v=="PRIVATEoth1": print("ERROR: [youtube] PRIVATEoth1: Private video. Sign in if you've been granted access to this video",file=sys.stderr); sys.exit(1)
    if v=="NETDROPvid1": print("ERROR: [youtube] x: Unable to download API page: EOF occurred in violation of protocol (_ssl.c:997)",file=sys.stderr); sys.exit(1)
    n=int(open(D+"/n").read()) if os.path.exists(D+"/n") else 0
    q="?n=2" if sum(1 for l in open(D+"/calls.log") if '"-J"' in l and v in l)>1 else "?n=1"
    f=lambda i,**k:dict(format_id=i,url=f"{B}/file/{i}{q}",protocol="https",**k)
    t={"PUBLICvid01":"Công khai: một/hai"}.get(v,"Video "+v)
    fm=[f("140",ext="m4a",vcodec="none",acodec="mp4a.40.2",abr=128,tbr=128,filesize=21037056),f("137",ext="mp4",vcodec="avc1.64",acodec="none",height=1080,width=1920,fps=30,tbr=4000,filesize=21037056)]
    st=t.replace(":","：").replace("/","⧸")
    print(json.dumps(dict(id=v,title=t,duration=30,formats=fm,filename=f"{st} [{v}].mp4",live_status="was_live",subtitles={"live_chat":[{"ext":"json","url":"x"}]},automatic_captions={"en":[{"ext":"json3","url":B+"/tt?tlang=en"}],"vi-orig":[{"ext":"json3","url":B+"/tt?lang=vi"}]} if v not in("NOSUBSvid01","NOCAPTIONS1") else {}))); sys.exit()
sys.exit(2)
