# Mixes single hits of "Virtuosity Drums" (Versilian Studios, CC0-1.0) for src/native/real.bin.
# Usage: mix-drums.py <folder with decoded .f32 files: name.rate.channels.f32> <output folder>
# https://github.com/sfzinstruments/virtuosity_drums at 9f04cf9a734527edfbb0a4eee1f674e45bbf71bc
import glob, os, sys
import numpy as np
SR = 44100
def resample(x, sr):
    n = len(x); m = int(round(n * SR / sr)); n2 = n + 4096; m2 = int(round(n2 * SR / sr))
    X = np.fft.rfft(np.pad(x, ((0, n2 - n), (0, 0))), axis=0)[: m2 // 2 + 1]
    return np.fft.irfft(X, m2, axis=0)[:m] * (m2 / n2)
def shape(x, *bands):
    # Zero phase would ring before the hit, so every band is a small biquad.
    for kind, hz, gain, q in bands:
        w = 2 * np.pi * hz / SR; c, s = np.cos(w), np.sin(w); al = s / (2 * q); A = 10 ** (gain / 40)
        if kind == 'hp': b = [(1 + c) / 2, -(1 + c), (1 + c) / 2]; a = [1 + al, -2 * c, 1 - al]
        elif kind == 'bell': b = [1 + al * A, -2 * c, 1 - al * A]; a = [1 + al / A, -2 * c, 1 - al / A]
        else:
            r = 2 * np.sqrt(A) * al
            b = [A * (A + 1 + (A - 1) * c + r), -2 * A * (A - 1 + (A + 1) * c), A * (A + 1 + (A - 1) * c - r)]
            a = [A + 1 - (A - 1) * c + r, 2 * (A - 1 - (A + 1) * c), A + 1 - (A - 1) * c - r]
        n = 1 << int(np.ceil(np.log2(len(x) * 2))); z = np.exp(-2j * np.pi * np.arange(n // 2 + 1) / n)
        H = (b[0] + b[1] * z + b[2] * z * z) / (a[0] + a[1] * z + a[2] * z * z)
        x = np.fft.irfft(np.fft.rfft(x, n, axis=0) * H[:, None], n, axis=0)[: len(x)]
    return x
def start(x):
    a = np.abs(x).max(1); return int(np.argmax(a > a.max() * 0.1))
# Part of every microphone, equalizer, longest length and quietest end.
RULES = {
    'kick_snon': ((('kickmic', 1.), ('oh', .22), ('room', .10)), (('hp', 32, 0, .7), ('bell', 320, -6, .9), ('shelf', 2200, 13, .7)), .9, -52),
    'kick_snoff': ((('kickmic', 1.), ('oh', .2), ('room', .08)), (('hp', 30, 0, .7), ('bell', 300, -4, .9), ('shelf', 2000, 6, .7)), .9, -52),
    'snare_center': ((('snaremic', 1.), ('oh', .75), ('room', .18)), (('hp', 90, 0, .7), ('bell', 200, -3, 1.), ('bell', 430, -5, .9), ('shelf', 2800, 10, .7)), .8, -54),
    'snare_rimshot': ((('snaremic', 1.), ('oh', .75), ('room', .18)), (('hp', 100, 0, .7), ('bell', 500, -4, 1.), ('shelf', 3500, 6, .7)), .8, -54),
    'snare_crossstick': ((('snaremic', 1.), ('oh', .6), ('room', .12)), (('hp', 180, 0, .7), ('shelf', 5000, 2, .7)), .5, -52),
    'hh_closed': ((('oh', 1.), ('mid', .15)), (('hp', 320, 0, .7),), .5, -52),
    'hh_pedal': ((('oh', 1.), ('mid', .1)), (('hp', 420, 0, .7), ('shelf', 5000, 4, .7)), .5, -46),
    'hh_open': ((('oh', 1.), ('mid', .2)), (('hp', 300, 0, .7),), 2.2, -50),
    'htom_center': ((('oh', .7), ('mid', 1.), ('room', .1)), (('hp', 60, 0, .7), ('bell', 420, -4, .9), ('bell', 4000, 3, .8)), 1.2, -50),
    'ltom_center': ((('oh', .7), ('mid', 1.), ('room', .1)), (('hp', 45, 0, .7), ('bell', 380, -4, .9), ('bell', 3800, 3, .8)), 1.5, -50),
    'crash_crash': ((('oh', 1.), ('mid', .25)), (('hp', 180, 0, .7), ('shelf', 6000, 3, .7)), 4., -50),
    'ride_ride': ((('oh', 1.), ('mid', .2)), (('hp', 260, 0, .7),), 3.2, -50),
}
def main():
    src, out = sys.argv[1:3]
    files = {os.path.basename(f).split('.')[0]: f for f in glob.glob(src + '/*.f32')}
    def load(n):
        _, sr, ch, _ = os.path.basename(files[n]).split('.')
        x = np.fromfile(files[n], '<f4').reshape(-1, int(ch)).astype(float)
        return resample(x[:, [0, 0]] if ch == '1' else x[:, :2], int(sr))
    names = sorted(n[3:] for n in files if n.startswith('oh_'))
    # Optional: which part of how many, to run side by side.
    part, parts_of = (int(v) for v in (sys.argv[3:5] or (0, 1)))
    for name in names[part::parts_of]:
        mics, eq, longest, quiet = RULES[name.rsplit('_vl', 1)[0]]
        parts = []
        for mic, g in mics:
            x = load(mic + '_' + name); parts.append((x, start(x), g / np.abs(x).max()))
        # Every microphone hears the hit at the same moment; only the room comes a little later.
        lead = min(p[1] for p in parts); n = min(len(p[0]) - p[1] for p in parts)
        y = sum(x[on - lead: on - lead + n] * g for (x, on, g) in parts)
        y = shape(y, *eq)
        a = np.abs(y).max(1); top = a.max()
        first = max(int(np.argmax(a > top * (0.07 if 'pedal' in name else 0.012))) - 40, 0)
        env = np.sqrt(np.convolve(a * a, np.ones(441) / 441, 'same'))
        last = len(env) - int(np.argmax(env[::-1] > env.max() * 10 ** (quiet / 20)))
        y = y[first: min(last, first + int(longest * SR))]
        y[:24] *= np.linspace(0, 1, 24)[:, None]
        tail = min(len(y) // 2, int(longest * SR * 0.35)); y[-tail:] *= (np.cos(np.linspace(0, np.pi, tail)) * .5 + .5)[:, None]
        (y * (0.95 * 32767 / np.abs(y).max())).round().astype('<i2').tofile(f'{out}/{name}.i16')
main()
