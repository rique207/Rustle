# Startup sound: soft jump, headphones, two claw notes and a wide D major 9 chord.
import numpy as np, wave, sys
R=44100; N=int(R*3.5); rng=np.random.default_rng(7)
dry=np.zeros((2,N)); send=np.zeros((2,N))
hz=lambda m:440*2**((m-69)/12)
def add(s,at,pan=0.,g=1.,wet=.3):
    i=int(at*R); s=s[:N-i]; a=(pan+1)*np.pi/4
    for c,k in enumerate((np.cos(a),np.sin(a))):
        dry[c,i:i+len(s)]+=s*g*k; send[c,i:i+len(s)]+=s*g*k*wet
def tt(d): return np.arange(int(d*R))/R
def fade(s,d=.01):
    n=int(d*R); s=s.copy(); s[-n:]*=np.linspace(1,0,n); return s
def bell(m,d=1.6,b=1.):   # marimba-like: warm body, short bright strike
    t=tt(d); f=hz(m)
    s=np.sin(2*np.pi*f*t)*np.exp(-t/.42)+.36*b*np.sin(2*np.pi*f*2.0*t)*np.exp(-t/.2)
    s+=.32*b*np.sin(2*np.pi*f*3.93*t)*np.exp(-t/.055)+.16*b*np.sin(2*np.pi*f*6.1*t)*np.exp(-t/.03)
    return fade(s*np.minimum(t/.0025,1))
def pad(m,d,seed):
    t=tt(d); s=0
    for k,c in enumerate((-6,0,5)):
        f=hz(m)*2**(c/1200); p=rng.random()*6.28
        for h in range(1,9):
            if f*h<9000: s=s+np.sin(2*np.pi*f*h*t+p*h)/h**1.7*np.exp(-t*(h-1)*.55)
    return fade(s/3*(1-np.exp(-t/.045))*np.exp(-t/.95),.3)
LAND,PH,L,RT,CH=.36,.62,.86,1.04,1.28
t=tt(.36)                                   # jump: a soft rising bubble
f=190+330*(t/.36)**1.6; add(np.sin(2*np.pi*np.cumsum(f)/R)*np.sin(np.pi*t/.36)**1.5,0.0,0,.13,.35)
t=tt(.5)                                    # landing: round, low
f=62+95*np.exp(-t/.028); add(fade(np.sin(2*np.pi*np.cumsum(f)/R)*np.exp(-t/.12)*np.minimum(t/.003,1)),LAND,0,.42,.08)
add(bell(62,1.,.6),LAND,0,.13)
add(bell(69,1.2),PH,0,.17,.4)
add(bell(74,1.4),L,-.55,.21,.45)
add(bell(78,1.4),RT,.55,.21,.45)
for at,p in ((L,-.55),(RT,.55),(CH,-.4),(CH+.01,.4)):   # the claws shut
    t=tt(.05); c=np.diff(rng.standard_normal(len(t)+1)); add(fade(c*np.exp(-t/.006)*np.minimum(t/.0008,1)),at,p,.05,.5)
t=tt(1.5)                                   # chord
f=73.42+50*np.exp(-t/.02); add(fade(np.sin(2*np.pi*np.cumsum(f)/R)*np.exp(-t/.5)*np.minimum(t/.004,1),.1),CH,0,.36,.05)
for k,(m,p) in enumerate([(50,0),(57,-.45),(61,.45),(64,-.7),(66,.7),(69,.0)]): add(pad(m,2.2,k),CH,p,.115,.5)
for k,(m,p) in enumerate([(81,-.3),(85,.4),(86,0),(90,-.6),(93,.6)]): add(bell(m,1.8,.7),CH+k*.045,p,.15-.02*k,.7)
# airy room
n=int(2.2*R); tr=np.arange(n)/R
def lp(x,fc):
    X=np.fft.rfft(x); q=np.fft.rfftfreq(len(x),1/R); return np.fft.irfft(X/(1+(q/fc)**2),len(x))
out=dry.copy()
for c in range(2):
    w=rng.standard_normal(n); ir=lp(w,5200)*np.exp(-tr/.42)*np.minimum(tr/.018,1); ir-=lp(ir,170); ir/=np.sqrt((ir**2).sum())
    M=N+n; out[c]+=np.fft.irfft(np.fft.rfft(send[c],M)*np.fft.rfft(ir,M),M)[:N]*.55
e=np.ones(N); k=int(.9*R); e[-k:]=np.cos(np.linspace(0,np.pi/2,k))**2; out*=e
out=np.tanh(out*1.15)/1.15
out*=10**(-14/20)/np.abs(out).max()
w=wave.open(sys.argv[1],'wb'); w.setnchannels(2); w.setsampwidth(2); w.setframerate(R)
w.writeframes((out.T*32767+rng.random((N,2))-.5).round().astype('<i2').tobytes()); w.close()
