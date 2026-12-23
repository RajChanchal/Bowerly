# Makes the Mac App Store screenshots (2880x1800) from screens/*.png: python3 scripts/appstore-screenshots.py
# (Draws its own rounded corners: ImageDraw.rounded_rectangle crashes in Pillow 12 on Python 3.14.)
from PIL import Image, ImageDraw, ImageFont, ImageFilter
W,H=2880,1800
def rr(d,box,r,fill):
    x0,y0,x1,y1=box
    d.rectangle([x0+r,y0,x1-r,y1],fill=fill); d.rectangle([x0,y0+r,x1,y1-r],fill=fill)
    for cx,cy in [(x0,y0),(x1-2*r,y0),(x0,y1-2*r),(x1-2*r,y1-2*r)]:
        d.ellipse([cx,cy,cx+2*r,cy+2*r],fill=fill)
ink=(40,33,72); brand=(66,92,214)
items=[("en-analyze","Sorted by an AI that runs on your Mac"),
       ("en-review","Review every move before anything changes"),
       ("en-showcase","Browse your files and drag them anywhere"),
       ("en-categories","Your categories, your way"),
       ("en-history","Undo any sort, any time")]
font=ImageFont.truetype("/System/Library/Fonts/Supplemental/Arial Bold.ttf",92)
for i,(name,title) in enumerate(items,1):
    bg=Image.new("RGB",(W,H))
    d=ImageDraw.Draw(bg)
    for y in range(H):
        t=y/H; d.line([(0,y),(W,y)],fill=tuple(int(ink[k]*(1-t)+brand[k]*t) for k in range(3)))
    shot=Image.open(f"screens/{name}.png").convert("RGB")
    sw=2160; sh=int(shot.height*sw/shot.width)
    shot=shot.resize((sw,sh),Image.LANCZOS)
    x=(W-sw)//2; y=H-sh-80
    sm=Image.new("L",(W,H),0); rr(ImageDraw.Draw(sm),[x,y+20,x+sw,y+sh+20],28,150)
    sm=sm.filter(ImageFilter.GaussianBlur(40))
    bg.paste((10,8,25),mask=sm)
    m=Image.new("L",(sw,sh),0); rr(ImageDraw.Draw(m),[0,0,sw-1,sh-1],24,255)
    bg.paste(shot,(x,y),m)
    d=ImageDraw.Draw(bg)
    tw=d.textlength(title,font=font)
    d.text(((W-tw)/2,(y-92)/2-8),title,font=font,fill=(255,255,255))
    bg.save(f"appstore/screenshots/en-US/{i}-{name[3:]}.png")
print("ok")
