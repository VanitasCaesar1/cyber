# Writes a 3D .cube LUT that maps each colour's luminance onto a palette ramp (a gradient map).
import sys
out, contrast = sys.argv[1], float(sys.argv[2])
stops = [(0.00,'0C0607'),(0.28,'2E1C1D'),(0.45,'523837'),(0.62,'A0675E'),(0.80,'B99796'),(1.00,'F4E6D9')]
rgb=lambda h:[int(h[i:i+2],16)/255 for i in (0,2,4)]
S=[(p,rgb(h)) for p,h in stops]
def ramp(l):
    for (p0,c0),(p1,c1) in zip(S,S[1:]):
        if l<=p1:
            t=(l-p0)/(p1-p0) if p1>p0 else 0
            return [a+(b-a)*t for a,b in zip(c0,c1)]
    return S[-1][1]
N=33
with open(out,'w') as f:
    f.write(f'LUT_3D_SIZE {N}\n')
    for b in range(N):
        for g in range(N):
            for r in range(N):
                R,G,B=r/(N-1),g/(N-1),b/(N-1)
                l=0.2126*R+0.7152*G+0.0722*B
                l=min(1,max(0,(l-0.5)*contrast+0.5))   # contrast around mid grey
                c=ramp(l); f.write('%.5f %.5f %.5f\n'%tuple(c))
