from PIL import Image, ImageDraw, ImageFilter
import numpy as np
from scipy.ndimage import label, find_objects, distance_transform_edt
import os, subprocess, shutil

OUT = r'D:\Desktop\Logo BAL\Animation BAL v2'
MASTER = r'C:\Users\DELL\Documents\Micelia-logo-elements\bal-logo-dark.png'
FFMPEG = r'C:\Users\DELL\AppData\Local\Microsoft\WinGet\Packages\Gyan.FFmpeg_Microsoft.Winget.Source_8wekyb3d8bbwe\ffmpeg-9.1-full_build\bin\ffmpeg.exe'
W,H,FPS,DURATION = 1920,1080,30,3.8
os.makedirs(OUT,exist_ok=True)
assets=os.path.join(OUT,'Sources'); os.makedirs(assets,exist_ok=True)
logo=Image.open(MASTER).convert('RGBA')
shutil.copyfile(MASTER,os.path.join(assets,'bal-logo-dark.png'))
symbol=logo.crop((0,0,302,320))
arr=np.array(symbol); alpha=arr[:,:,3]
labs,n=label(alpha>16)
ids=[]
for k,sl in enumerate(find_objects(labs),1):
    if sl and np.count_nonzero(labs[sl]==k)>1000: ids.append(k)
assert len(ids)==3, ids
ids.sort(key=lambda k: (float(np.where(labs==k)[0].mean()),float(np.where(labs==k)[1].mean())))
# Assign antialiased edge pixels to the closest connected shape.
ids=[ids[0]]+sorted(ids[1:],key=lambda k: float(np.where(labs==k)[1].mean()))
core=np.where(np.isin(labs,ids),labs,0)
_,inds=distance_transform_edt(core==0,return_indices=True)
nearest=core[tuple(inds)]
parts=[]
for j,k in enumerate(ids):
    p=arr.copy(); p[:,:,3]=np.where(nearest==k,alpha,0)
    im=Image.fromarray(p,'RGBA'); box=im.getbbox(); tight=im.crop(box)
    im.save(os.path.join(assets,f'piece-{j+1}.png')); parts.append((tight,box))

Y,X=np.mgrid[0:H,0:W]; rng=np.random.default_rng(12)
d=((X-W*.50)/(W*.68))**2+((Y-H*.48)/(H*.78))**2
v=np.maximum(0,1-d); grain=rng.normal(0,.42,(H,W))
bg=np.empty((H,W,3),dtype='uint8')
for c,(base,amp) in enumerate([(5,5),(13,13),(29,24)]): bg[:,:,c]=np.clip(base+amp*v+grain,0,255)
background=Image.fromarray(bg,'RGB').convert('RGBA')

def smooth(t):
    t=max(0.,min(1.,t)); return t*t*t*(t*(t*6-15)+10)
def composite(canvas,im,x,y):
    canvas.alpha_composite(im,(round(x),round(y)))
def sized(im,s): return im.resize((max(1,round(im.width*s)),max(1,round(im.height*s))),Image.Resampling.LANCZOS)

def render(t):
    canvas=background.copy()
    a=smooth((t-.12)/1.45); shift=smooth((t-1.68)/.82)
    s=1.72+(1.35-1.72)*shift
    endx=(W-logo.width*1.35)/2; endy=(H-logo.height*1.35)/2
    ox=(W-302*1.72)/2*(1-shift)+endx*shift
    oy=(H-320*1.72)/2*(1-shift)+endy*shift
    if a<.9999:
        offsets=[(0,-220,-17),(-270,135,15),(270,135,-15)]
        appear=smooth((t-.02)/.30)
        for (part,box),(dx,dy,angle) in zip(parts,offsets):
            x0,y0,x1,y1=box
            arc=np.sin(np.pi*a)
            cx=ox+(x0+x1)*s/2+dx*(1-a)
            cy=oy+(y0+y1)*s/2+dy*(1-a)+24*arc
            p=sized(part,s).rotate(angle*(1-a),Image.Resampling.BICUBIC,expand=True)
            if appear<1: p.putalpha(p.getchannel('A').point(lambda z:round(z*appear)))
            composite(canvas,p,cx-p.width/2,cy-p.height/2)
    else:
        sym=symbol.copy()
        # Light travels only inside the original artwork's alpha silhouette.
        q=(t-1.60)/.64
        if 0<q<1:
            ar=np.array(sym); xs=np.arange(sym.width)[None,:]; ys=np.arange(sym.height)[:,None]
            band=np.exp(-((xs-(q*410-55)-.19*(ys-160))/19)**2)
            opacity=(band*np.sin(np.pi*q)*.38)[:,:,None]
            ar[:,:,:3]=np.clip(ar[:,:,:3]*(1-opacity)+np.array([255,235,181])*opacity,0,255).astype('uint8')
            sym=Image.fromarray(ar,'RGBA')
        composite(canvas,sized(sym,s),ox,oy)
    reveal=smooth((t-2.12)/.78)
    if reveal>0:
        word=logo.crop((302,0,logo.width,logo.height))
        if reveal<1:
            wa=np.array(word); xx=np.arange(word.width)[None,:]
            matte=np.clip((reveal*(word.width+90)-xx)/90,0,1)
            wa[:,:,3]=(wa[:,:,3]*matte).astype('uint8'); word=Image.fromarray(wa,'RGBA')
        composite(canvas,sized(word,1.35),endx+302*1.35,endy)
    if t>=2.95:
        # Exact master artwork for the held frame.
        canvas=background.copy(); composite(canvas,sized(logo,1.35),endx,endy)
    return canvas.convert('RGB')

mp4=os.path.join(OUT,'BAL-intro-motion-v2-1080p.mp4')
cmd=[FFMPEG,'-y','-f','rawvideo','-vcodec','rawvideo','-pix_fmt','rgb24','-s',f'{W}x{H}','-r',str(FPS),'-i','-','-an','-c:v','libx264','-preset','medium','-crf','17','-pix_fmt','yuv420p','-movflags','+faststart',mp4]
p=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
thumbs=[]
try:
    for i in range(round(FPS*DURATION)):
        im=render(i/FPS); p.stdin.write(im.tobytes())
        if i in [8,23,37,49,65,79,99]: thumbs.append(im.resize((480,270),Image.Resampling.LANCZOS))
    p.stdin.close(); code=p.wait()
    if code: raise RuntimeError(f'ffmpeg exit {code}')
except: p.kill(); raise
sheet=Image.new('RGB',(960,1080),(5,13,29))
for i,im in enumerate(thumbs): sheet.paste(im,((i%2)*480,(i//2)*270))
sheet.save(os.path.join(OUT,'Storyboard.png'))
render(3.2).save(os.path.join(OUT,'Image-finale.png'))
with open(os.path.join(OUT,'LISEZ-MOI.txt'),'w',encoding='utf-8') as f:
    f.write('BAL — Intro motion v2\n3,8 s | 1920 × 1080 | 30 images/s | MP4 H.264, sans son\n\nLes trois formes sont isolées selon leurs contours transparents réels. Elles convergent, le symbole se replace et le nom se dévoile. Sources contient le logo et les trois pièces transparentes.\n')

