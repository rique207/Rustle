# The sound of the opening: eight feet land on piano keys, then a claw plays one chord.
# The times are those of the drawings in src/splash.rs. usage: python startup.py startup.wav
import numpy as np, wave, sys
R=44100; N=int(R*2.7); rng=np.random.default_rng(11)
dry=np.zeros((2,N)); send=np.zeros((2,N))
hz=lambda m:440*2**((m-69)/12)
tt=lambda d:np.arange(int(d*R))/R
LEAD=.02                                    # a sound card needs a moment to begin
def add(s,at,pan=0.,g=1.,wet=.2):
    i=int((at-LEAD)*R); s=s[:N-i]; a=(pan+1)*np.pi/4
    for c,k in enumerate((np.cos(a),np.sin(a))):
        dry[c,i:i+len(s)]+=s*g*k; send[c,i:i+len(s)]+=s*g*k*wet
def band(x,lo,hi):
    X=np.fft.rfft(x); q=np.fft.rfftfreq(len(x),1/R); return np.fft.irfft(X/(1+(q/hi)**4)*(1-1/(1+(q/lo)**4)),len(x))
def wood(low,hard):                         # the key hits its bed: a dry knock of three small resonances
    t=tt(.16); x=np.zeros(len(t))
    for f,d,g in ((low,.028,1.),(low*2.37,.013,.55),(low*4.9,.006,.3*hard)):
        x+=g*np.sin(2*np.pi*f*(1+rng.uniform(-.03,.03))*t)*np.exp(-t/d)
    n=band(rng.standard_normal(len(t)),500,2600+1500*hard)*np.exp(-t/.0035)
    x=(x+.55*hard*n)*np.minimum(t/.0007,1); x[-400:]*=np.linspace(1,0,400); return x
def string(m,d,ring,soft):                  # felt piano: stiff strings, high partials die first
    t=tt(d); f0=hz(m); x=np.zeros(len(t)); b=.00035
    for cents in (-1.1,.9):
        for h in range(1,13):
            f=h*f0*2**(cents/1200)*np.sqrt(1+b*h*h)
            if f>7000: break
            g=np.exp(-(h-1)*soft)*(.35+.65*abs(np.sin(np.pi*h*.13))/.4)
            x+=g*np.sin(2*np.pi*f*t+rng.uniform(0,.6))*np.exp(-t/(ring/(1+.42*(h-1))))
    x*=np.minimum(t/.003,1); k=min(len(t),int(.06*R)); x[-k:]*=np.linspace(1,0,k)**2; return x/3
RATE,TAP=24.,26
for k,m in enumerate((43,45,50,52,55,57,62,64)):   # feet, louder as they come closer
    at=(2+2*k)/RATE+rng.uniform(-.004,.004); pan=-.75+.95*k/7; g=(.35+.65*k/7)*(1.1 if k%2 else .9)*(1 if k<6 else .8)
    add(wood(330+14*k,.5),at,pan,.13*g,.35)
    add(string(m,.13,.07,1.1),at+.002,pan,.10*g,.3)
at=TAP/RATE
add(wood(168,.8),at,.35,.34,.3); add(wood(410,.6),at+.003,.4,.10,.4)
for k,(m,p,g) in enumerate(((31,0,.62),(43,-.1,.75),(50,-.3,.6),(57,.35,.5),(59,-.15,.55),(66,.3,.36))):   # G, D, A, B, F sharp
    add(string(m,1.55,.62-.004*(m-31),.62),at+.0035*k,p,.34*g,.35)
# a small room
n=int(.7*R); tr=np.arange(n)/R; out=dry.copy()
for c in range(2):
    ir=band(rng.standard_normal(n),220,3200)*np.exp(-tr/.13)*np.minimum(tr/.004,1); ir/=np.sqrt((ir**2).sum())
    M=N+n; out[c]+=np.fft.irfft(np.fft.rfft(send[c],M)*np.fft.rfft(ir,M),M)[:N]
out=np.tanh(out*.9)/.9
out*=10**(-14.5/20)/np.abs(out).max()
if __name__=='__main__':
    w=wave.open(sys.argv[1],'wb'); w.setnchannels(2); w.setsampwidth(2); w.setframerate(R)
    w.writeframes((out.T*32767+rng.random((N,2))-.5).round().astype('<i2').tobytes()); w.close()
