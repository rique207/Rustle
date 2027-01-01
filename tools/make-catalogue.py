# Writes sounds/catalogue.txt, the list of free sounds that Rustle searches in its browser.
# Rustle reads that file from the main branch, so a new collection reaches everyone without an
# update. Only collections that are in the public domain (CC0) belong here.
#   python tools/make-catalogue.py <folder for the lists that were fetched>
# It needs the GitHub command line tool, signed in.
import collections, json, os, re, subprocess, sys, urllib.parse, urllib.request

# Repository: (name that is shown, words to find its sounds by, what is left out).
SOUNDS = {
    "Robj1925/free-sfx-library": ("Free SFX Library", "", r"^(?!sounds/)|/plopsnd/|/sound-cc0/|plinkfx/.*\.ogg$|HTC Samples Vo"),
    "facebookincubator/Meta-open-sound": ("Meta Open Sound", "", r"instruments/"),
    "sonic-pi-net/sonic-pi": ("Sonic Pi", "", r"^(?!etc/samples/)"),
    "MckAudio/MckSamplePacks": ("Mck Sample Packs", "drum machine", r"^DR5/"),
    "octalmusic/octal-samples": ("Octal", "house", ""),
    "Gradigang-Solutions/kringel-samples": ("Kringel", "", r"SonicPi"),
    "Yale-OMI/sample-pack-vol-1": ("Yale OMI", "", ""),
    "NeoSoundFonts/SimonePiervergili-SoundEffects": ("Simone Piervergili", "", ""),
    "SecondWindMC/CircuitUI-SFX": ("Circuit UI", "retro game", r"^addons/"),
    "subsoap/chip-sounds": ("Chip Sounds", "retro 8-bit game", ""),
    "PanderMusubi/sound-effects-library-weapons": ("Weapons", "weapon", r"\.ogg$"),
}
# Recorded instruments: a few notes of each are enough, without their repeated takes.
PLAYED = {
    "sgossner/VCSL": "Versilian Community", "sgossner/VSCO-2-CE": "VSCO 2", "freepats/world-percussion": "FreePats",
    **{f"sfzinstruments/{n}": "Karoryfer" for n in """karoryfer.squidpipes karoryfer.gogodze-phu-vol-ii karoryfer.gogodze-phu-vol-i
    karoryfer.bear-sax karoryfer.war-tuba karoryfer.weresax karoryfer.string-cyborgs karoryfer.shinyguitar karoryfer.scarypiano
    karoryfer-bigcat.cello karoryfer.meatbass karoryfer.pastabass karoryfer.272-merry-orks karoryfer.cowsynth karoryfer.emilyguitar
    karoryfer.ergo karoryfer.fashionbass karoryfer.growlybass karoryfer.swagbass karoryfer.caveman-cosmonaut Karoryfer.TheHatWithThePhat
    Karoryfer.HorsePulse karoryfer.black-and-green-guitars karoryfer.sneakybass karoryfer.frankensnare karoryfer.unruly-drums
    karoryfer.big-rusty-drums karoryfer.swirly-drums karoryfer.black-and-blue-basses karoryfer.big-little-bass""".split()},
    **{f"sfzinstruments/{n}": "SFZ Instruments" for n in
       "dsmolken.double-bass virtuosity_drums body_percussion ganjo hungarian_zither aliexpress-erhu cithara-barbarica Osiris_Piano".split()},
}
ARCHIVE = {"producer-space-cc0-sample-library": ("Producer Space", r"^(?!.*/Packs/)")}
LARGEST = 10_000_000
AUDIO = re.compile(r"\.(wav|flac|mp3|ogg)$", re.I)
NOTE = re.compile(r"(?<![a-z])([a-g](?:#|b|s)?)(-?\d)(?![a-z0-9])", re.I)
TAKE = re.compile(r"(?<![a-z])(rr|round|take|tk|r|v|vl|vel|velocity|dyn|layer|alt|seq|pos)[ _-]?\d+(?![a-z0-9])", re.I)

cache = sys.argv[1]
def kept(name, get):
    path = os.path.join(cache, re.sub(r"[^\w.-]", "_", name) + ".json")
    if not os.path.exists(path):
        data = get()
        json.loads(data)
        open(path, "wb").write(data)
    return json.load(open(path, encoding="utf8"))
gh = lambda path: subprocess.run(["gh", "api", path], capture_output=True, check=True).stdout

def title(path, drop=0):
    parts = path.rsplit(".", 1)[0].split("/")[drop:]
    def words(t):
        t = re.sub(r"(?<=[a-z])(?=[A-Z][a-z])", " ", t)
        return " ".join(re.sub(r"[_\-.+]+", " ", t).split())
    name, near = words(parts[-1]), [words(p) for p in parts[:-1]]
    skip = {"samples", "sounds", "sound", "audio", "ogg", "wav", "mp3", "sfx", "sample wav", "packs", "corpora", "producer space", "etc", "lavender cc0 sounds"}
    near = [p for p in near if p.lower() not in skip]
    # The folder tells what it is when the file only has a number or a code.
    plain = re.sub(r"\b(rr|v|vl|r)?\d+\b", "", name, flags=re.I)
    if near and len(re.findall(r"[a-z]{4,}", plain, re.I)) < 2:
        have = name.lower()
        last = near[-1]
        if last.lower() not in have:
            name = f"{last} {name}"
    return name[:80].strip(), " ".join(near)

# What the short names of recorded drums stand for.
SHORT = {"sn": "snare", "k": "kick", "kd": "kick", "bd": "kick", "hh": "hi-hat", "ch": "closed hi-hat", "oh": "overhead", "crs": "crash", "cr": "crash",
         "rd": "ride", "cym": "cymbal", "ltom": "low tom", "htom": "high tom", "mtom": "mid tom", "tamb": "tambourine", "susp": "suspended cymbal",
         "stac": "staccato", "pizz": "pizzicato", "sus": "sustained", "vib": "vibrato", "ohr": "overhead", "cl": "close", "btm": "bottom", "prep": "", "samples": ""}
def spoken(name, kind):
    name = TAKE.sub(" ", name.replace("_", " "))
    words = []
    for w in re.sub(r"(?<=[a-z])(?=[A-Z][a-z])", " ", name).split():
        tom = re.fullmatch(r"t(\d\d)", w)
        words += [f"tom {tom[1]}"] if tom else SHORT.get(w.lower(), w).split()
    text = " ".join(dict.fromkeys(words))
    if len(re.findall(r"[a-z]{4,}", text, re.I)) < 2 and kind.split()[0] not in text.lower():
        text = f"{kind} {text}"
    return text

def thin(files):
    # Two notes of each sound, or one that is played rather loudly when it has no notes.
    groups = collections.defaultdict(list)
    for path, size in files:
        flat = path.replace("_", " ")
        key = TAKE.sub("", flat)
        key = re.sub(r"\b\d+\b", "", NOTE.sub("", key))
        groups[re.sub(r"[\s\-.]+", " ", key).lower()].append((path, size))
    out = []
    for list_ in groups.values():
        list_.sort(key=lambda f: [int(t) if t.isdigit() else t.lower() for t in re.split(r"(\d+)", f[0])])
        n = len(list_)
        if any(NOTE.search(p.replace("_", " ")) for p, _ in list_):
            out += list_ if n <= 2 else [list_[n // 4], list_[n - 1 - n // 4]]
        else:
            # The name ends with the strength first and the take second, or the other way round.
            level = lambda f: [int(x) for x in re.findall(r"(?i)(?:vl|vel|v|dyn)[ _-]?(\d+)", f[0])] or [0]
            list_.sort(key=level)
            out.append(list_[-1])
    return out

out, total = [], 0
def write(name, page, base, files, words="", kind=""):
    global total
    seen, lines = collections.Counter(), []
    for path, size in sorted(files):
        t, near = title(path)
        if kind:
            t = spoken(path.rsplit(".", 1)[0].split("/")[-1], kind)[:80]
        t = t[:1].upper() + t[1:]
        if not t:
            continue
        seen[t.lower()] += 1
        if seen[t.lower()] > 1:
            t += f" {seen[t.lower()]}"
        more = " ".join(w for w in dict.fromkeys(f"{words} {near}".lower().split()) if w not in t.lower())
        clean = lambda s: re.sub(r"[\t\r\n]", " ", s)
        lines.append(f"{clean(t)}\t{clean(more)[:90]}\t{max(size // 1000, 1)}\t{urllib.parse.quote(path)}")
    out.append(f"@\t{name}\t{page}\t{base}")
    out.extend(lines)
    total += len(lines)
    print(f"{len(lines):6} {name}  {page}")

for repo in [*SOUNDS, *PLAYED]:
    about = kept("about_" + repo, lambda: gh(f"repos/{repo}"))
    if (about.get("license") or {}).get("spdx_id") != "CC0-1.0" and repo not in ("sonic-pi-net/sonic-pi", "facebookincubator/Meta-open-sound"):
        print("   no CC0:", repo, about.get("license"))
        continue
    tree = kept("T_" + repo, lambda: gh(f"repos/{repo}/git/trees/HEAD?recursive=1"))
    assert not tree.get("truncated"), repo
    name, words, out_ = SOUNDS.get(repo) or (PLAYED[repo], "", r"(?i)release|noise|mute.?stop|snon|sympath|_ppp?[_.]|bleed")
    files = [(f["path"], f["size"]) for f in tree["tree"] if AUDIO.search(f["path"]) and 2000 < f.get("size", 0) < LARGEST
             and not (out_ and re.search(out_, f["path"])) and not f["path"].split("/")[-1].startswith(".")]
    if repo in PLAYED:
        files = thin(files)
        words = re.sub(r"(?i)karoryfer|dsmolken|bigcat|vcsl|vsco|^.*?/|[-_.]", " ", repo.split("/")[1])
    branch = about["default_branch"]
    write(name, f"https://github.com/{repo}", f"https://raw.githubusercontent.com/{repo}/{branch}/", files, words, " ".join(words.split()) if repo in PLAYED and repo.startswith("sfz") else "")
for item, (name, out_) in ARCHIVE.items():
    def get():
        return urllib.request.urlopen(f"https://archive.org/metadata/{item}", timeout=60).read()
    data = kept("archive_" + item, get)
    assert "publicdomain/zero" in data["metadata"]["licenseurl"]
    files = [(f["name"], int(f["size"])) for f in data["files"] if AUDIO.search(f["name"]) and f["source"] == "original" and int(f["size"]) < LARGEST]
    files = [f for f in files if not re.search(out_, f[0])]
    write(name, f"https://archive.org/details/{item}", f"https://archive.org/download/{item}/", files)
open("sounds/catalogue.txt", "w", encoding="utf8", newline="\n").write("Rustle sounds 1\n" + "\n".join(out) + "\n")
print(total, "sounds", os.path.getsize("sounds/catalogue.txt") // 1000, "kB")
