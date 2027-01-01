// The instruments that come with Vault. Nothing is recorded or bundled: every note is
// built from its physics when an instrument is opened for the first time, then played
// back like any other sample.
use super::vault::{Bank, Sample, Zone};
use crate::project::Frame;
use std::{f32::consts::TAU, sync::Arc};
#[path = "drums.rs"]
mod drums;

pub struct Made {
    pub name: &'static str,
    pub group: &'static str,
    pub hint: &'static str,
    // Lowest and highest key worth playing.
    pub keys: (u8, u8),
    // Settings that suit it, by index in the parameters of Vault.
    pub set: &'static [(usize, f32)],
    build: Build,
}
#[derive(Clone, Copy)]
enum Build {
    String(&'static Stringed, &'static [f32]),
    Mallet(&'static Bar),
    Tine(bool),
    Section(&'static Section),
    Wind(&'static Wind),
    Sub(&'static Sub),
    Kit(&'static drums::Kit),
}
const fn made(
    name: &'static str,
    group: &'static str,
    hint: &'static str,
    keys: (u8, u8),
    build: Build,
    set: &'static [(usize, f32)],
) -> Made {
    Made { name, group, hint, keys, set, build }
}
use Build::*;
pub static SHELF: &[Made] = &[
    made("Concert Grand", "Piano", "Bright, wide and long", (24, 105), String(&GRAND, &[0.35, 0.65, 1.]),
        &[(3, 0.35), (22, 0.16), (23, 2.)]),
    made("Felt Piano", "Piano", "Soft hammers close to the ear", (28, 96), String(&FELT, &[0.45, 1.]),
        &[(3, 0.45), (22, 0.22), (4, 6500.)]),
    made("Tine Piano", "Piano", "Electric piano with bark", (28, 96), Tine(false),
        &[(3, 0.3), (9, 0.5), (20, 0.35), (27, 0.35), (22, 0.12)]),
    made("Nylon Guitar", "Guitar and harp", "Warm fingers on nylon", (40, 84), String(&NYLON, &[0.5, 1.]),
        &[(3, 0.25), (22, 0.16)]),
    made("Steel Guitar", "Guitar and harp", "Bright acoustic strings", (40, 88), String(&STEEL, &[0.5, 1.]),
        &[(3, 0.25), (22, 0.14)]),
    made("Harp", "Guitar and harp", "Long, clear plucks", (28, 100), String(&HARP, &[0.6, 1.]),
        &[(3, 1.6), (22, 0.3), (23, 2.)]),
    made("Upright Bass", "Bass", "Round wood with a soft thump", (24, 60), String(&UPRIGHT, &[0.6, 1.]),
        &[(3, 0.14), (12, 1.), (22, 0.05), (23, 0.)]),
    made("Finger Bass", "Bass", "Electric bass, tight and full", (23, 64), String(&FINGER, &[0.6, 1.]),
        &[(3, 0.1), (12, 1.), (22, 0.), (19, 0.12)]),
    made("String Ensemble", "Orchestra", "Ten players, wide and warm", (31, 96), Section(&STRINGS),
        &[(0, 0.16), (3, 0.6), (22, 0.32), (23, 2.), (9, 0.5)]),
    made("Solo Cello", "Orchestra", "One bow with slow vibrato", (36, 76), Wind(&CELLO),
        &[(0, 0.07), (3, 0.3), (12, 2.), (13, 0.07), (22, 0.3), (23, 2.)]),
    made("Brass Section", "Orchestra", "Opens up when played hard", (36, 84), Section(&BRASS),
        &[(0, 0.03), (3, 0.22), (9, 0.85), (22, 0.24), (23, 2.)]),
    made("Flute", "Orchestra", "Breathy and gentle", (60, 96), Wind(&FLUTE),
        &[(0, 0.05), (3, 0.2), (12, 2.), (13, 0.03), (22, 0.3), (23, 2.)]),
    made("Choir Aah", "Voices", "Open vowel, eight singers", (36, 84), Section(&AAH),
        &[(0, 0.2), (3, 0.8), (22, 0.45), (23, 3.)]),
    made("Choir Ooh", "Voices", "Closed vowel, soft and dark", (36, 84), Section(&OOH),
        &[(0, 0.28), (3, 0.9), (22, 0.45), (23, 3.)]),
    made("Marimba", "Mallets", "Warm wooden bars", (36, 96), Mallet(&MARIMBA), &[(3, 0.6), (22, 0.2)]),
    made("Vibraphone", "Mallets", "Metal bars with a slow motor", (48, 96), Mallet(&VIBES),
        &[(3, 0.9), (27, 0.5), (15, 4.6), (22, 0.25)]),
    made("Kalimba", "Mallets", "Thumb piano", (48, 96), Mallet(&KALIMBA), &[(3, 0.7), (22, 0.24)]),
    made("Glockenspiel", "Mallets", "Small shining bells", (60, 108), Mallet(&GLOCK),
        &[(3, 1.2), (22, 0.3), (23, 2.)]),
    made("Studio Kit", "Drums", "A real drum set, recorded up close", (35, 59), Kit(&drums::STUDIO),
        &[(3, 0.4), (22, 0.09), (23, 0.), (9, 0.45), (18, 0.3)]),
    made("Tape Kit", "Drums", "A real drum set on worn tape", (35, 59), Kit(&drums::TAPE),
        &[(3, 0.4), (22, 0.06), (23, 0.), (9, 0.3), (18, 0.35)]),
    made("Eight Kit", "Drums", "Deep analog machine drums", (35, 59), Kit(&drums::EIGHT),
        &[(3, 0.6), (22, 0.), (9, 0.1), (18, 0.05)]),
    // Projects remember an instrument by its place, so new ones only go to the end.
    made("Upright Piano", "Piano", "Woody and a little worn", (28, 100), String(&WORN, &[0.4, 1.]),
        &[(3, 0.35), (22, 0.12), (23, 0.)]),
    made("Reed Piano", "Piano", "Hollow electric piano that growls", (33, 93), Tine(true),
        &[(3, 0.2), (9, 0.5), (27, 0.45), (15, 5.6), (22, 0.1), (19, 0.1)]),
    made("Clavinet", "Piano", "Short, funky and sharp", (29, 89), String(&CLAV, &[0.5, 1.]),
        &[(3, 0.06), (22, 0.05), (19, 0.1)]),
    made("Harpsichord", "Piano", "Plucked strings with two stops", (29, 89), String(&QUILL, &[1.]),
        &[(3, 0.12), (8, 0.2), (9, 0.), (22, 0.25), (23, 2.)]),
    made("Drawbar Organ", "Organ and reeds", "Tonewheels with a turning speaker", (36, 96), Wind(&DRAWBAR),
        &[(0, 0.004), (3, 0.05), (8, 0.2), (9, 0.1), (20, 0.45), (27, 0.12), (15, 6.4), (22, 0.15), (19, 0.12)]),
    made("Church Organ", "Organ and reeds", "Pipes in a stone hall", (36, 96), Wind(&PIPES),
        &[(0, 0.03), (3, 0.25), (8, 0.1), (9, 0.), (22, 0.5), (23, 3.)]),
    made("Accordion", "Organ and reeds", "Three reeds that beat together", (41, 93), Section(&REEDS),
        &[(0, 0.03), (3, 0.1), (22, 0.14)]),
    made("Harmonica", "Organ and reeds", "Bluesy reed with hands around it", (55, 91), Wind(&HARP_REED),
        &[(0, 0.02), (3, 0.1), (12, 2.), (13, 0.04), (22, 0.18)]),
    made("Clean Electric", "Guitar and harp", "Single coils into a clean amp", (40, 88), String(&CLEAN, &[0.45, 1.]),
        &[(3, 0.2), (20, 0.15), (22, 0.16)]),
    made("Muted Electric", "Guitar and harp", "Palm mutes for rhythm", (40, 84), String(&MUTED, &[0.5, 1.]),
        &[(3, 0.15), (22, 0.1)]),
    made("Crunch Guitar", "Guitar and harp", "A loud valve amp, good for riffs", (38, 84), String(&CRUNCH, &[1.]),
        &[(3, 0.12), (8, 0.4), (9, 0.1), (22, 0.12)]),
    made("Twelve String", "Guitar and harp", "Pairs of strings that shimmer", (40, 84), String(&TWELVE, &[0.5, 1.]),
        &[(3, 0.3), (22, 0.18)]),
    made("Ukulele", "Guitar and harp", "Small, sunny and short", (55, 88), String(&UKE, &[0.5, 1.]),
        &[(3, 0.2), (22, 0.12), (23, 0.)]),
    made("Cavaquinho", "Guitar and harp", "Steel strings for samba and pagode", (57, 93), String(&CAVACO, &[0.5, 1.]),
        &[(3, 0.12), (22, 0.1), (23, 0.)]),
    made("Banjo", "Guitar and harp", "Strings over a drum skin", (48, 88), String(&BANJO, &[0.5, 1.]),
        &[(3, 0.2), (22, 0.1), (23, 0.)]),
    made("Koto", "Guitar and harp", "Long silk strings with a pick", (43, 91), String(&KOTO, &[0.5, 1.]),
        &[(3, 0.6), (22, 0.28), (23, 2.)]),
    made("Picked Bass", "Bass", "Electric bass with a hard pick", (23, 64), String(&PICKED, &[0.55, 1.]),
        &[(3, 0.09), (12, 1.), (22, 0.), (19, 0.2)]),
    made("Slap Bass", "Bass", "Thumb and pop on round strings", (23, 67), String(&SLAP, &[0.5, 1.]),
        &[(3, 0.07), (12, 1.), (22, 0.03), (19, 0.1)]),
    made("808 Bass", "Bass", "Deep, round and long", (24, 60), Sub(&SUB),
        &[(3, 0.12), (8, 0.3), (9, 0.), (12, 1.), (13, 0.03), (22, 0.), (18, 0.)]),
    made("Dirty 808", "Bass", "Pushed until it growls", (24, 60), Sub(&DIRT),
        &[(3, 0.1), (8, 0.3), (9, 0.), (12, 1.), (13, 0.03), (22, 0.), (18, 0.)]),
    made("Log Drum", "Bass", "The wooden bass of amapiano", (28, 72), Sub(&LOG),
        &[(3, 0.25), (12, 1.), (22, 0.06), (18, 0.05)]),
    made("Solo Violin", "Orchestra", "One bow, expressive", (55, 96), Wind(&VIOLIN),
        &[(0, 0.05), (3, 0.22), (12, 2.), (13, 0.05), (22, 0.32), (23, 2.)]),
    made("Pizzicato Strings", "Orchestra", "A section that plucks", (36, 91), String(&PLUCKED, &[0.5, 1.]),
        &[(3, 0.4), (22, 0.3), (23, 2.)]),
    made("Trumpet", "Orchestra", "Clear and proud", (52, 86), Wind(&TRUMPET),
        &[(0, 0.01), (3, 0.12), (9, 0.6), (12, 2.), (13, 0.025), (22, 0.24), (23, 2.)]),
    made("Muted Trumpet", "Orchestra", "Small and smoky", (52, 86), Wind(&MUTE),
        &[(0, 0.01), (3, 0.12), (12, 2.), (13, 0.025), (22, 0.24), (23, 2.)]),
    made("Trombone", "Orchestra", "Broad and low", (34, 72), Wind(&TROMBONE),
        &[(0, 0.015), (3, 0.14), (9, 0.6), (12, 2.), (13, 0.06), (22, 0.24), (23, 2.)]),
    made("French Horn", "Orchestra", "Round and far away", (36, 77), Wind(&HORN),
        &[(0, 0.04), (3, 0.25), (9, 0.6), (22, 0.38), (23, 2.)]),
    made("Clarinet", "Orchestra", "Dark, hollow and smooth", (50, 91), Wind(&CLARINET),
        &[(0, 0.02), (3, 0.12), (12, 2.), (13, 0.02), (22, 0.26), (23, 2.)]),
    made("Oboe", "Orchestra", "Thin, sweet and nasal", (58, 91), Wind(&OBOE),
        &[(0, 0.02), (3, 0.12), (12, 2.), (13, 0.02), (22, 0.28), (23, 2.)]),
    made("Alto Sax", "Orchestra", "Warm reed with breath", (49, 84), Wind(&ALTO),
        &[(0, 0.012), (3, 0.12), (9, 0.5), (12, 2.), (13, 0.03), (22, 0.2), (23, 2.)]),
    made("Tenor Sax", "Orchestra", "Full and husky", (44, 79), Wind(&TENOR),
        &[(0, 0.012), (3, 0.12), (9, 0.5), (12, 2.), (13, 0.03), (22, 0.2), (23, 2.)]),
    made("Pan Flute", "Orchestra", "Air over bamboo", (55, 93), Wind(&PAN),
        &[(0, 0.02), (3, 0.25), (22, 0.36), (23, 2.)]),
    made("Timpani", "Orchestra", "Kettledrums with soft sticks", (36, 60), Mallet(&TIMPANI),
        &[(3, 1.2), (22, 0.3), (23, 2.)]),
    made("Choir Mmm", "Voices", "Closed lips, very soft", (36, 84), Section(&MMM),
        &[(0, 0.25), (3, 0.8), (22, 0.42), (23, 3.)]),
    made("Choir Ehh", "Voices", "Bright vowel for hooks", (40, 84), Section(&EHH),
        &[(0, 0.08), (3, 0.5), (22, 0.36), (23, 2.)]),
    made("Xylophone", "Mallets", "Hard sticks on rosewood", (60, 108), Mallet(&XYLO), &[(3, 0.5), (22, 0.18)]),
    made("Steel Drum", "Mallets", "Caribbean pan", (52, 90), Mallet(&PANS), &[(3, 0.6), (22, 0.2)]),
    made("Handpan", "Mallets", "Soft fingers on steel", (45, 84), Mallet(&HANDPAN),
        &[(3, 1.4), (22, 0.32), (23, 2.)]),
    made("Toy Music Box", "Mallets", "A comb of thin steel", (60, 103), Mallet(&COMB),
        &[(3, 1.5), (22, 0.3)]),
    made("Celesta", "Mallets", "Small bells in a wooden case", (60, 105), Mallet(&CELESTA),
        &[(3, 1.), (22, 0.3), (23, 2.)]),
    made("Tubular Bells", "Mallets", "Long tubes for big moments", (55, 84), Mallet(&TUBES),
        &[(3, 2.5), (22, 0.35), (23, 3.)]),
    made("Trap Kit", "Drums", "Hard, short and bright", (35, 59), Kit(&drums::TRAP), &[(3, 0.5), (22, 0.), (9, 0.1), (18, 0.1)]),
    made("Dembow Kit", "Drums", "Reggaeton snares, congas and guiro", (35, 59), Kit(&drums::DEMBOW), &[(3, 0.4), (22, 0.03), (23, 0.), (9, 0.2), (18, 0.2)]),
    made("House Kit", "Drums", "Round kick, big clap and open hats", (35, 59), Kit(&drums::HOUSE), &[(3, 0.4), (22, 0.03), (23, 0.), (9, 0.15), (18, 0.1)]),
    made("Boom Bap Kit", "Drums", "A real drum set in an old sampler", (35, 59), Kit(&drums::BOOMBAP), &[(3, 0.4), (22, 0.03), (23, 0.), (9, 0.25), (18, 0.35)]),
    made("Rock Kit", "Drums", "A real drum set in a big room", (35, 59), Kit(&drums::ROCK), &[(3, 0.6), (22, 0.05), (23, 0.), (9, 0.4), (18, 0.3)]),
    made("Jazz Kit", "Drums", "A real small drum set, open and light", (35, 59), Kit(&drums::JAZZ), &[(3, 0.6), (22, 0.1), (23, 0.), (9, 0.5), (18, 0.4)]),
    made("Latin Kit", "Drums", "Congas, bongos, timbales and guiro", (35, 59), Kit(&drums::LATIN), &[(3, 0.5), (22, 0.08), (23, 0.), (9, 0.35), (18, 0.35)]),
    made("Samba Kit", "Drums", "Surdo, tamborim, pandeiro and cuica", (35, 59), Kit(&drums::SAMBA), &[(3, 0.5), (22, 0.08), (23, 0.), (9, 0.35), (18, 0.35)]),
    made("Baile Kit", "Drums", "Funk drums, tum and tcha", (35, 59), Kit(&drums::BAILE), &[(3, 0.4), (22, 0.02), (23, 0.), (9, 0.1), (18, 0.12)]),
    made("Afro Kit", "Drums", "Log drum, djembe and shekere", (35, 59), Kit(&drums::AFRO), &[(3, 0.5), (22, 0.06), (23, 0.), (9, 0.3), (18, 0.3)]),
    made("Techno Kit", "Drums", "Driven kick and cold metal", (35, 59), Kit(&drums::TECHNO), &[(3, 0.4), (22, 0.05), (23, 0.), (9, 0.1), (18, 0.05)]),
    made("Honky Tonk", "Piano", "An old bar piano, badly tuned", (28, 100), String(&HONKY, &[0.45, 1.]),
        &[(3, 0.3), (22, 0.1), (23, 0.)]),
    made("Bright Grand", "Piano", "Cuts through a full mix", (24, 105), String(&BRIGHT, &[0.45, 1.]),
        &[(3, 0.3), (22, 0.12), (23, 1.)]),
    made("Rock Organ", "Organ and reeds", "Drawbars through a loud amp", (36, 96), Wind(&ROCKER),
        &[(0, 0.004), (3, 0.06), (8, 0.2), (9, 0.1), (19, 0.45), (20, 0.5), (27, 0.16), (15, 6.6), (22, 0.15)]),
    made("Bandoneon", "Organ and reeds", "Two dry reeds for tango", (43, 88), Section(&BANDO),
        &[(0, 0.02), (3, 0.09), (22, 0.18)]),
    made("Melodica", "Organ and reeds", "A small keyboard with breath", (53, 89), Wind(&MELODICA),
        &[(0, 0.02), (3, 0.1), (22, 0.15)]),
    made("Jazz Guitar", "Guitar and harp", "Hollow body, warm and dark", (40, 84), String(&JAZZBOX, &[0.5, 1.]),
        &[(3, 0.22), (22, 0.14)]),
    made("Metal Guitar", "Guitar and harp", "High gain, tight and heavy", (35, 84), String(&METAL, &[1.]),
        &[(3, 0.08), (8, 0.3), (9, 0.05), (22, 0.08)]),
    made("Power Chords", "Guitar and harp", "Root, fifth and octave from one key", (35, 67), String(&POWER, &[1.]),
        &[(3, 0.1), (8, 0.3), (9, 0.05), (22, 0.1)]),
    made("Chug Guitar", "Guitar and harp", "Palm mutes with a lot of gain", (35, 67), String(&CHUG, &[0.6, 1.]),
        &[(3, 0.08), (8, 0.5), (22, 0.05)]),
    made("Surf Guitar", "Guitar and harp", "Bright twang with a deep spring", (40, 88), String(&SURF, &[0.5, 1.]),
        &[(3, 0.25), (27, 0.35), (15, 5.8), (22, 0.35), (23, 1.)]),
    made("Viola Caipira", "Guitar and harp", "Ten steel strings from the countryside", (45, 86), String(&CAIPIRA, &[0.5, 1.]),
        &[(3, 0.3), (22, 0.16), (23, 0.)]),
    made("Mandolin", "Guitar and harp", "Double strings, quick and sweet", (55, 93), String(&MANDOLIN, &[0.5, 1.]),
        &[(3, 0.15), (22, 0.14), (23, 0.)]),
    made("Charango", "Guitar and harp", "Ten small strings from the Andes", (55, 91), String(&CHARANGO, &[0.5, 1.]),
        &[(3, 0.2), (22, 0.18)]),
    made("Sitar", "Guitar and harp", "Buzzing strings that bloom", (43, 84), String(&SITAR, &[0.5, 1.]),
        &[(3, 0.6), (22, 0.24), (23, 2.)]),
    made("Oud", "Guitar and harp", "Dark lute without frets", (40, 79), String(&OUD, &[0.5, 1.]),
        &[(3, 0.2), (22, 0.16)]),
    made("Santoor", "Guitar and harp", "Hammered strings that sparkle", (48, 96), String(&SANTOOR, &[0.5, 1.]),
        &[(3, 1.2), (22, 0.3), (23, 2.)]),
    made("Fretless Bass", "Bass", "Singing notes that slide", (23, 64), String(&FRETLESS, &[0.6, 1.]),
        &[(3, 0.12), (12, 2.), (13, 0.06), (14, 0.12), (20, 0.2), (22, 0.04)]),
    made("Muted Bass", "Bass", "Short and round for reggae and soul", (23, 64), String(&DEADENED, &[0.6, 1.]),
        &[(3, 0.08), (12, 1.), (22, 0.)]),
    made("Drive Bass", "Bass", "A pick and a loud amp", (23, 64), String(&GRIT, &[0.6, 1.]),
        &[(3, 0.08), (12, 1.), (22, 0.)]),
    made("Violin Section", "Orchestra", "Twelve violins, silky", (55, 100), Section(&VIOLINS),
        &[(0, 0.12), (3, 0.5), (9, 0.5), (22, 0.32), (23, 2.)]),
    made("Low Strings", "Orchestra", "Cellos and basses together", (24, 62), Section(&LOWS),
        &[(0, 0.12), (3, 0.5), (9, 0.5), (22, 0.32), (23, 2.)]),
    made("Solo Viola", "Orchestra", "Between violin and cello", (48, 88), Wind(&VIOLA),
        &[(0, 0.05), (3, 0.24), (12, 2.), (13, 0.05), (22, 0.32), (23, 2.)]),
    made("Bowed Bass", "Orchestra", "A double bass with a bow", (28, 60), Wind(&BOWED),
        &[(0, 0.05), (3, 0.24), (12, 2.), (13, 0.05), (22, 0.32), (23, 2.)]),
    made("Erhu", "Orchestra", "Two silk strings, like a voice", (57, 91), Wind(&ERHU),
        &[(0, 0.04), (3, 0.2), (12, 2.), (13, 0.07), (22, 0.3), (23, 2.)]),
    made("Flugelhorn", "Orchestra", "A softer, rounder trumpet", (52, 84), Wind(&FLUGEL),
        &[(0, 0.015), (3, 0.13), (9, 0.5), (12, 2.), (13, 0.03), (22, 0.24), (23, 2.)]),
    made("Tuba", "Orchestra", "The floor of the brass", (26, 62), Wind(&TUBA),
        &[(0, 0.015), (3, 0.13), (9, 0.5), (12, 2.), (13, 0.03), (22, 0.24), (23, 2.)]),
    made("Horn Section", "Orchestra", "Saxes and trumpets for funk, salsa and samba", (41, 86), Section(&RIFFS),
        &[(0, 0.01), (3, 0.1), (9, 0.6), (22, 0.16), (23, 0.)]),
    made("Soprano Sax", "Orchestra", "Sweet and high", (56, 91), Wind(&SOPRANO),
        &[(0, 0.015), (3, 0.13), (9, 0.5), (12, 2.), (13, 0.03), (22, 0.24), (23, 2.)]),
    made("Baritone Sax", "Orchestra", "Deep reed with bite", (36, 72), Wind(&BARI),
        &[(0, 0.015), (3, 0.13), (9, 0.5), (12, 2.), (13, 0.03), (22, 0.24), (23, 2.)]),
    made("Bassoon", "Orchestra", "Dry, low and a little funny", (34, 74), Wind(&BASSOON),
        &[(0, 0.02), (3, 0.18), (12, 2.), (13, 0.025), (22, 0.32), (23, 2.)]),
    made("Piccolo", "Orchestra", "The highest flute", (74, 108), Wind(&PICCOLO),
        &[(0, 0.02), (3, 0.18), (12, 2.), (13, 0.025), (22, 0.32), (23, 2.)]),
    made("Recorder", "Orchestra", "Plain wooden flute", (60, 98), Wind(&RECORDER),
        &[(0, 0.02), (3, 0.18), (12, 2.), (13, 0.025), (22, 0.32), (23, 2.)]),
    made("Bansuri", "Orchestra", "Bamboo flute for trap and ambient", (50, 89), Wind(&BANSURI),
        &[(0, 0.02), (3, 0.18), (12, 2.), (13, 0.025), (22, 0.32), (23, 2.)]),
    made("Shakuhachi", "Orchestra", "Japanese flute full of wind", (50, 86), Wind(&SHAKU),
        &[(0, 0.02), (3, 0.18), (12, 2.), (13, 0.025), (22, 0.32), (23, 2.)]),
    made("Ocarina", "Orchestra", "Clay, pure and hollow", (60, 93), Wind(&OCARINA),
        &[(0, 0.02), (3, 0.18), (12, 2.), (13, 0.025), (22, 0.32), (23, 2.)]),
    made("Whistling", "Voices", "Somebody whistles your tune", (67, 100), Wind(&LIPS),
        &[(0, 0.03), (3, 0.12), (12, 2.), (13, 0.05), (22, 0.25)]),
    made("Choir Ohh", "Voices", "Round vowel, between aah and ooh", (36, 84), Section(&OHH),
        &[(0, 0.22), (3, 0.8), (22, 0.42), (23, 3.)]),
    made("Balafon", "Mallets", "African wood with a light buzz", (48, 91), Mallet(&BALAFON),
        &[(3, 0.4), (19, 0.12), (22, 0.15)]),
    made("Crystal Glass", "Mallets", "Wet fingers on glass", (60, 98), Wind(&GLASS),
        &[(0, 0.25), (3, 0.8), (22, 0.4), (23, 2.)]),
    made("Gamelan Gongs", "Mallets", "Bronze bars from Java", (48, 88), Mallet(&BRONZE),
        &[(3, 1.8), (22, 0.3), (23, 2.)]),
    made("Forro Kit", "Drums", "Zabumba, triangle and agogo", (35, 59), Kit(&drums::FORRO),
        &[(3, 0.5), (22, 0.05), (23, 0.), (9, 0.3), (18, 0.35)]),
    made("Phonk Kit", "Drums", "Crushed drums and loud cowbells", (35, 59), Kit(&drums::PHONK),
        &[(3, 0.4), (22, 0.02), (9, 0.1), (18, 0.1)]),
    made("Disco Kit", "Drums", "A real drum set, dry and tight", (35, 59), Kit(&drums::DISCO),
        &[(3, 0.4), (22, 0.04), (23, 1.), (9, 0.3), (18, 0.25)]),
    made("Orchestral Kit", "Drums", "Bass drum, snares, gong and wood", (35, 59), Kit(&drums::ORCHESTRA),
        &[(3, 1.5), (22, 0.3), (23, 2.), (9, 0.5), (18, 0.3)]),
];
// Keys of the pads, the same in every kit, and what they play in a plain one.
pub const PADS: [(u8, &str); 17] = [
    (35, "Soft kick"), (36, "Kick"), (37, "Rim"), (38, "Snare"), (39, "Clap"), (40, "Tight snare"),
    (41, "Low tom"), (42, "Closed hat"), (44, "Pedal hat"), (45, "Mid tom"), (46, "Open hat"),
    (48, "High tom"), (49, "Crash"), (51, "Ride"), (54, "Tambourine"), (56, "Cowbell"), (58, "Shaker"),
];
impl Made {
    pub fn pads(&self) -> [(u8, &'static str); 17] {
        match self.build {
            Kit(k) => std::array::from_fn(|i| (drums::KEYS[i], k.pads[i].0)),
            _ => PADS,
        }
    }
}

pub const SR: f32 = 44100.;
type Buf = Vec<Frame>;
fn hz_of(key: f32) -> f32 {
    440. * ((key - 69.) / 12.).exp2()
}
struct Dice(u32);
impl Dice {
    fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(2654435761) | 1)
    }
    // From -1 to 1.
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 / 2147483648.
    }
    fn unit(&mut self) -> f32 {
        self.roll() * 0.5 + 0.5
    }
}
fn silence(seconds: f32) -> Buf {
    vec![[0.; 2]; (seconds * SR) as usize]
}
fn sides(pan: f32) -> Frame {
    let a = (pan.clamp(-1., 1.) + 1.) * TAU / 8.;
    [a.cos() * 1.4142, a.sin() * 1.4142]
}
// Adds one ringing partial. `fall` is the time it takes to lose 60 dB.
fn ring(out: &mut [Frame], hz: f32, amp: f32, fall: f32, phase: f32, pan: f32) {
    if !(16. ..SR * 0.46).contains(&hz) || amp.abs() < 1e-6 {
        return;
    }
    let w = (TAU * hz / SR) as f64;
    let r = 10f64.powf(-3. / (fall.max(0.002) as f64 * SR as f64));
    let (s, c) = w.sin_cos();
    let (s, c) = (s * r, c * r);
    let (mut y, mut x) = (phase as f64).sin_cos();
    let g = sides(pan).map(|g| g * amp);
    let n = ((fall * 1.7 * SR) as usize).min(out.len());
    for f in &mut out[..n] {
        (x, y) = (x * c - y * s, x * s + y * c);
        f[0] += y as f32 * g[0];
        f[1] += y as f32 * g[1];
    }
}
#[derive(Clone, Copy)]
enum Pass {
    Low,
    Band,
    High,
}
fn filter(out: &mut [Frame], pass: Pass, hz: f32, q: f32) {
    let g = (TAU * 0.5 * hz.min(SR * 0.45) / SR).tan();
    let k = 1. / q;
    let a = 1. / (1. + g * (g + k));
    let mut z = [[0f32; 2]; 2];
    for f in out {
        for c in 0..2 {
            let v3 = f[c] - z[c][1];
            let v1 = a * z[c][0] + a * g * v3;
            let v2 = z[c][1] + g * v1;
            z[c] = [2. * v1 - z[c][0], 2. * v2 - z[c][1]];
            f[c] = match pass {
                Pass::Low => v2,
                Pass::Band => v1 * k,
                Pass::High => f[c] - k * v1 - v2,
            };
        }
    }
}
fn shape(out: &mut [Frame], f: impl Fn(f32) -> f32) {
    for (i, x) in out.iter_mut().enumerate() {
        let g = f(i as f32 / SR);
        *x = [x[0] * g, x[1] * g];
    }
}
fn add(out: &mut [Frame], x: &[Frame], gain: f32) {
    for (a, b) in out.iter_mut().zip(x) {
        a[0] += b[0] * gain;
        a[1] += b[1] * gain;
    }
}
// Noise that falls by 60 dB in `fall` seconds. `wide` runs from mono to stereo.
fn hiss(seconds: f32, fall: f32, wide: f32, dice: &mut Dice) -> Buf {
    let mut out = silence(seconds);
    let r = 10f32.powf(-3. / (fall * SR));
    let mut g = 1.;
    for f in &mut out {
        let (m, s) = (dice.roll(), dice.roll() * wide);
        *f = [(m + s) * g, (m - s) * g];
        g *= r;
    }
    out
}
fn warm(out: &mut [Frame], drive: f32) {
    for f in out {
        *f = f.map(|x| (x * drive).tanh() / drive);
    }
}
// Ends without a click.
fn close(out: &mut [Frame], seconds: f32) {
    let n = ((seconds * SR) as usize).min(out.len());
    let from = out.len() - n;
    for (i, f) in out[from..].iter_mut().enumerate() {
        let g = 1. - (i + 1) as f32 / n as f32;
        *f = [f[0] * g, f[1] * g];
    }
}

// Strings that are hit or plucked.
struct Stringed {
    // Where the string is excited, as a part of its length.
    at: f32,
    // Brightness in Hz of a hard note.
    cut: f32,
    slope: f32,
    // Seconds that the middle C rings, and how many octaves up halve that.
    fall: f32,
    per: f32,
    // Frequency above which the sound dies quickly.
    damp: f32,
    stiff: f32,
    // Difference between the strings of one note, in cents.
    apart: f32,
    // Noise of the hammer or the finger, and its color.
    knock: f32,
    tone: f32,
    rise: f32,
    wide: f32,
    body: &'static [(f32, f32)],
    long: f32,
    // Depth and range of the wood around the strings.
    wood: f32,
    span: (f32, f32),
    // Place of a pickup, and the amplifier behind it: gain and highest tone.
    pickup: f32,
    amp: (f32, f32),
    // A second string an octave higher, or at the same pitch on the high strings.
    twin: f32,
    // A fifth and an octave on top, for chords from one key.
    stack: bool,
    // Cents above the pitch at the start of a hard note, and the click of a pick or a fret.
    sharp: f32,
    click: f32,
    // Two takes that alternate.
    takes: u8,
}
const PLAIN: Stringed = Stringed {
    at: 0.15, cut: 3000., slope: 0.9, fall: 4., per: 1.6, damp: 2000., stiff: 0.2, apart: 0.,
    knock: 0.1, tone: 1200., rise: 0.001, wide: 0.3, body: &[], long: 4., wood: 0., span: (110., 4200.),
    pickup: 0., amp: (0., 0.), twin: 0., stack: false, sharp: 0., click: 0., takes: 1,
};
static WORN: Stringed = Stringed {
    at: 0.105, cut: 2900., slope: 0.72, fall: 7.5, per: 1.5, damp: 2100., stiff: 1.5, apart: 1.7,
    knock: 0.17, tone: 1100., rise: 0.0012, wide: 0.5, body: &[(92., 0.7), (150., 0.8), (240., 0.6), (410., 0.4)],
    long: 5., wood: 0.34, span: (140., 3800.), ..PLAIN
};
static CLAV: Stringed = Stringed {
    at: 0.09, cut: 5200., slope: 0.62, fall: 3.2, per: 1.8, damp: 2600., stiff: 0.3, knock: 0.05, tone: 2600.,
    rise: 0.0005, wide: 0.05, long: 3., pickup: 0.17, amp: (0.9, 6200.), click: 0.16, ..PLAIN
};
static QUILL: Stringed = Stringed {
    at: 0.11, cut: 8200., slope: 0.5, fall: 4.5, per: 1.6, damp: 4200., stiff: 0.2, apart: 0.5, knock: 0.05, tone: 3000.,
    rise: 0.0004, wide: 0.4, long: 4., wood: 0.3, twin: 0.4, click: 0.22, ..PLAIN
};
static CLEAN: Stringed = Stringed {
    at: 0.14, cut: 5600., slope: 0.78, fall: 7., per: 1.7, damp: 3000., stiff: 0.3, knock: 0.03, tone: 2200.,
    rise: 0.0007, wide: 0.08, long: 5., pickup: 0.235, amp: (0.75, 5200.), sharp: 7., click: 0.07, takes: 2, ..PLAIN
};
static MUTED: Stringed = Stringed {
    at: 0.1, cut: 3000., slope: 0.8, fall: 0.55, per: 3., damp: 1100., stiff: 0.3, knock: 0.24, tone: 500.,
    rise: 0.0008, wide: 0.08, long: 1.2, pickup: 0.13, amp: (1.6, 4200.), sharp: 12., click: 0.1, takes: 2, ..PLAIN
};
static CRUNCH: Stringed = Stringed {
    at: 0.12, cut: 4600., slope: 0.8, fall: 9., per: 2., damp: 2800., stiff: 0.25, knock: 0.05, tone: 900.,
    rise: 0.0008, wide: 0.06, long: 5., pickup: 0.11, amp: (14., 4300.), sharp: 9., click: 0.1, takes: 2, ..PLAIN
};
static TWELVE: Stringed = Stringed {
    at: 0.13, cut: 5800., slope: 0.78, fall: 5.2, per: 1.6, damp: 3600., stiff: 0.3, apart: 0.8, knock: 0.09, tone: 3200.,
    rise: 0.0006, wide: 0.6, body: &[(104., 0.8), (205., 0.8), (330., 0.4)], long: 4.5, wood: 0.4, twin: 0.55,
    sharp: 4., click: 0.14, takes: 2, ..PLAIN
};
static UKE: Stringed = Stringed {
    at: 0.22, cut: 2600., slope: 0.9, fall: 1.7, per: 1.5, damp: 1900., stiff: 0.1, knock: 0.13, tone: 1700.,
    rise: 0.001, wide: 0.25, body: &[(250., 0.9), (420., 0.7), (700., 0.3)], long: 2.5, wood: 0.5, span: (220., 4500.),
    sharp: 5., click: 0.05, takes: 2, ..PLAIN
};
static CAVACO: Stringed = Stringed {
    at: 0.12, cut: 5600., slope: 0.72, fall: 1.9, per: 1.6, damp: 3600., stiff: 0.25, knock: 0.12, tone: 2800.,
    rise: 0.0005, wide: 0.25, body: &[(290., 0.9), (510., 0.6), (820., 0.3)], long: 2.5, wood: 0.5, span: (260., 5200.),
    sharp: 6., click: 0.15, takes: 2, ..PLAIN
};
static BANJO: Stringed = Stringed {
    at: 0.1, cut: 6000., slope: 0.6, fall: 1.5, per: 1.8, damp: 3800., stiff: 0.25, knock: 0.2, tone: 2400.,
    rise: 0.0004, wide: 0.2, body: &[(310., 1.), (640., 0.7), (980., 0.5)], long: 2.2, wood: 0.6, span: (300., 5600.),
    sharp: 8., click: 0.14, takes: 2, ..PLAIN
};
static KOTO: Stringed = Stringed {
    at: 0.08, cut: 4200., slope: 0.72, fall: 4.2, per: 1.5, damp: 2600., stiff: 0.1, knock: 0.1, tone: 2000.,
    rise: 0.0006, wide: 0.3, body: &[(180., 0.5), (340., 0.5)], long: 4., wood: 0.45, span: (160., 4800.),
    sharp: 14., click: 0.18, takes: 2, ..PLAIN
};
static PICKED: Stringed = Stringed {
    at: 0.1, cut: 2600., slope: 0.62, fall: 6., per: 1.5, damp: 1500., stiff: 0.3, knock: 0.06, tone: 1200.,
    rise: 0.001, wide: 0.03, long: 4., pickup: 0.2, sharp: 8., click: 0.16, takes: 2, ..PLAIN
};
static SLAP: Stringed = Stringed {
    at: 0.07, cut: 4200., slope: 0.6, fall: 4.5, per: 1.5, damp: 2200., stiff: 0.35, knock: 0.14, tone: 700.,
    rise: 0.0007, wide: 0.03, long: 3.2, pickup: 0.14, sharp: 20., click: 0.34, takes: 2, ..PLAIN
};
static PLUCKED: Stringed = Stringed {
    at: 0.27, cut: 1500., slope: 1., fall: 0.85, per: 1.5, damp: 1100., stiff: 0.05, apart: 3., knock: 0.14, tone: 700.,
    rise: 0.002, wide: 0.8, body: &[(190., 0.5), (290., 0.6), (470., 0.4)], long: 1.6, wood: 0.6, span: (200., 3600.),
    takes: 2, ..PLAIN
};
static HONKY: Stringed = Stringed {
    at: 0.11, cut: 3800., slope: 0.68, fall: 6., per: 1.5, damp: 2600., stiff: 1.6, apart: 6., knock: 0.16, tone: 1500.,
    rise: 0.0009, wide: 0.55, body: &[(110., 0.6), (220., 0.7), (390., 0.5)], long: 4.5, wood: 0.34, span: (160., 4200.), ..PLAIN
};
static BRIGHT: Stringed = Stringed {
    at: 0.118, cut: 5600., slope: 0.66, fall: 10., per: 1.45, damp: 3400., stiff: 1., apart: 0.6, knock: 0.13, tone: 1500.,
    rise: 0.0008, wide: 0.6, body: &[(75., 0.4), (130., 0.5), (260., 0.4)], long: 6., wood: 0.16, span: (130., 4600.), ..PLAIN
};
static JAZZBOX: Stringed = Stringed {
    at: 0.2, cut: 1500., slope: 0.9, fall: 4.2, per: 1.7, damp: 1300., stiff: 0.3, knock: 0.05, tone: 900., rise: 0.0016,
    wide: 0.06, body: &[(125., 0.7), (240., 0.5)], long: 4., wood: 0.3, span: (120., 2200.), pickup: 0.27, amp: (0.5, 3200.),
    sharp: 4., takes: 2, ..PLAIN
};
static METAL: Stringed = Stringed {
    at: 0.08, cut: 5200., slope: 0.72, fall: 10., per: 2.2, damp: 3200., stiff: 0.22, knock: 0.05, tone: 700., rise: 0.0006,
    wide: 0.05, long: 5., pickup: 0.08, amp: (34., 4700.), sharp: 7., click: 0.1, takes: 2, ..PLAIN
};
static POWER: Stringed = Stringed {
    at: 0.09, cut: 4200., slope: 0.8, fall: 9., per: 2.2, damp: 2600., stiff: 0.15, knock: 0.05, tone: 700., rise: 0.0007,
    wide: 0.05, long: 5., pickup: 0.09, amp: (16., 4400.), stack: true, sharp: 5., click: 0.1, takes: 2, ..PLAIN
};
static CHUG: Stringed = Stringed {
    at: 0.08, cut: 3600., slope: 0.78, fall: 0.5, per: 3.5, damp: 1300., stiff: 0.22, knock: 0.3, tone: 420., rise: 0.0006,
    wide: 0.05, long: 1.1, pickup: 0.08, amp: (20., 4300.), sharp: 14., click: 0.1, takes: 2, ..PLAIN
};
static SURF: Stringed = Stringed {
    at: 0.07, cut: 7200., slope: 0.66, fall: 5.5, per: 1.7, damp: 4000., stiff: 0.3, knock: 0.04, tone: 2600., rise: 0.0005,
    wide: 0.08, long: 4., pickup: 0.07, amp: (1.2, 6200.), sharp: 9., click: 0.12, takes: 2, ..PLAIN
};
static CAIPIRA: Stringed = Stringed {
    at: 0.11, cut: 5400., slope: 0.74, fall: 4., per: 1.6, damp: 3400., stiff: 0.3, apart: 1.1, knock: 0.11, tone: 2800.,
    rise: 0.0006, wide: 0.5, body: &[(145., 0.8), (270., 0.8), (450., 0.4)], long: 4., wood: 0.5, span: (140., 4800.),
    twin: 0.7, sharp: 6., click: 0.14, takes: 2, ..PLAIN
};
static MANDOLIN: Stringed = Stringed {
    at: 0.1, cut: 6200., slope: 0.7, fall: 2., per: 1.6, damp: 4000., stiff: 0.25, apart: 1.6, knock: 0.11, tone: 3200.,
    rise: 0.0005, wide: 0.4, body: &[(260., 0.8), (480., 0.6), (760., 0.3)], long: 2.5, wood: 0.5, span: (240., 5400.),
    sharp: 6., click: 0.16, takes: 2, ..PLAIN
};
static CHARANGO: Stringed = Stringed {
    at: 0.16, cut: 4400., slope: 0.76, fall: 1.9, per: 1.6, damp: 3200., stiff: 0.1, apart: 1.4, knock: 0.12, tone: 2400.,
    rise: 0.0008, wide: 0.45, body: &[(300., 0.9), (540., 0.6)], long: 2.5, wood: 0.5, span: (260., 5000.), twin: 0.35,
    sharp: 5., click: 0.08, takes: 2, ..PLAIN
};
static SITAR: Stringed = Stringed {
    at: 0.06, cut: 6800., slope: 0.45, fall: 4.8, per: 1.7, damp: 5200., stiff: 0.05, knock: 0.08, tone: 1800., rise: 0.0008,
    wide: 0.4, body: &[(150., 0.5), (310., 0.5)], long: 4.5, wood: 0.5, span: (180., 5600.), amp: (2.2, 7000.), twin: 0.25,
    sharp: 22., click: 0.1, takes: 2, ..PLAIN
};
static OUD: Stringed = Stringed {
    at: 0.13, cut: 2100., slope: 0.82, fall: 2.1, per: 1.6, damp: 1500., stiff: 0.12, apart: 1.2, knock: 0.16, tone: 1200.,
    rise: 0.001, wide: 0.3, body: &[(115., 0.9), (215., 0.8), (380., 0.4)], long: 2.8, wood: 0.5, span: (110., 3200.),
    sharp: 9., click: 0.1, takes: 2, ..PLAIN
};
static SANTOOR: Stringed = Stringed {
    at: 0.09, cut: 6400., slope: 0.7, fall: 5., per: 1.6, damp: 4200., stiff: 0.25, apart: 2., knock: 0.12, tone: 3600.,
    rise: 0.0005, wide: 0.6, body: &[(210., 0.5), (420., 0.5)], long: 4., wood: 0.4, span: (200., 5200.), click: 0.1,
    takes: 2, ..PLAIN
};
static FRETLESS: Stringed = Stringed {
    at: 0.19, cut: 1000., slope: 0.62, fall: 5., per: 1.5, damp: 1100., stiff: 0.15, knock: 0.04, tone: 700., rise: 0.006,
    wide: 0.04, long: 4., pickup: 0.13, sharp: -28., takes: 2, ..PLAIN
};
static DEADENED: Stringed = Stringed {
    at: 0.28, cut: 700., slope: 0.9, fall: 0.8, per: 1.7, damp: 600., stiff: 0.2, knock: 0.14, tone: 420., rise: 0.0025,
    wide: 0.03, long: 1.6, pickup: 0.28, sharp: 5., takes: 2, ..PLAIN
};
static GRIT: Stringed = Stringed {
    at: 0.1, cut: 2800., slope: 0.66, fall: 6., per: 1.6, damp: 1700., stiff: 0.28, knock: 0.06, tone: 900., rise: 0.0008,
    wide: 0.03, long: 4., pickup: 0.16, amp: (5., 3400.), sharp: 8., click: 0.14, takes: 2, ..PLAIN
};
static GRAND: Stringed = Stringed {
    at: 0.122, cut: 3600., slope: 0.75, fall: 11., per: 1.45, damp: 2600., stiff: 1., apart: 0.55,
    knock: 0.10, tone: 900., rise: 0.0011, wide: 0.55,
    body: &[(68., 0.5), (110., 0.6), (185., 0.5), (290., 0.3), (430., 0.2)], long: 7., wood: 0.14, span: (120., 3200.), ..PLAIN
};
static FELT: Stringed = Stringed {
    at: 0.14, cut: 950., slope: 0.85, fall: 7.5, per: 1.5, damp: 1500., stiff: 0.9, apart: 0.9,
    knock: 0.22, tone: 420., rise: 0.004, wide: 0.45,
    body: &[(80., 0.8), (140., 0.8), (230., 0.6), (370., 0.4)], long: 5.5, wood: 0.24, span: (110., 2200.), ..PLAIN
};
static NYLON: Stringed = Stringed {
    at: 0.19, cut: 2100., slope: 0.95, fall: 3.6, per: 1.7, damp: 1500., stiff: 0.12, apart: 0.,
    knock: 0.09, tone: 1500., rise: 0.0012, wide: 0.28,
    body: &[(98., 1.), (196., 0.9), (270., 0.5), (410., 0.35), (560., 0.2)], long: 4., wood: 0.45, span: (110., 3600.), sharp: 4., click: 0.03, takes: 2, ..PLAIN
};
static STEEL: Stringed = Stringed {
    at: 0.13, cut: 5200., slope: 0.8, fall: 5.5, per: 1.6, damp: 3400., stiff: 0.35, apart: 0.3,
    knock: 0.10, tone: 3200., rise: 0.0006, wide: 0.35,
    body: &[(104., 0.8), (205., 0.8), (330., 0.4), (480., 0.3)], long: 5., wood: 0.45, sharp: 5., click: 0.12, takes: 2, ..PLAIN
};
static HARP: Stringed = Stringed {
    at: 0.31, cut: 2300., slope: 1.05, fall: 5., per: 1.35, damp: 2300., stiff: 0.08, apart: 0.,
    knock: 0.05, tone: 1100., rise: 0.0015, wide: 0.4,
    body: &[(130., 0.4), (240., 0.5), (390., 0.4)], long: 5., wood: 0.3, takes: 2, ..PLAIN
};
static UPRIGHT: Stringed = Stringed {
    at: 0.24, cut: 700., slope: 0.8, fall: 2.3, per: 1.6, damp: 620., stiff: 0.2, apart: 0.,
    knock: 0.17, tone: 520., rise: 0.004, wide: 0.12,
    body: &[(62., 0.8), (104., 1.), (168., 0.7), (260., 0.4)], long: 3.5, wood: 0.5, span: (80., 1900.), sharp: 7., click: 0.05, takes: 2, ..PLAIN
};
static FINGER: Stringed = Stringed {
    at: 0.21, cut: 1100., slope: 0.7, fall: 6.5, per: 1.5, damp: 900., stiff: 0.25, apart: 0.,
    knock: 0.07, tone: 800., rise: 0.002, wide: 0.04, body: &[], long: 4.5, pickup: 0.26, sharp: 5., click: 0.02, takes: 2, ..PLAIN
};
fn stringed(s: &Stringed, key: u8, vel: f32, turn: u8) -> Buf {
    let mut dice = Dice::new(key as u32 * 77 + 5 + turn as u32 * 40503);
    // The finger never lands on the same spot twice.
    let spot = s.at * (1. + 0.1 * dice.roll());
    let f = hz_of(key as f32);
    let up = (key as f32 - 60.) / 12.;
    let fall = s.fall * (-up / s.per).exp2();
    let mut out = silence((fall * 1.25).clamp(0.9, s.long));
    // Harder notes are brighter, and high notes keep some of their harmonics.
    let cut = s.cut * (0.28 + 0.72 * vel.powf(1.4)) * (up * 0.35).exp2();
    let stiff = s.stiff * (8e-5 + 2.2e-4 * (up * 0.9).exp());
    for n in 1..=64 {
        let k = n as f32;
        let hz = f * k * (1. + stiff * k * k).sqrt();
        if hz > 15000. {
            break;
        }
        let amp = (TAU * 0.5 * k * spot).sin().abs().max(0.03) * k.powf(-s.slope)
            * (-(hz - f).max(0.) / cut).exp();
        if amp < 2e-5 {
            break;
        }
        // Real strings are uneven, and a pickup hears some partials better than others.
        let amp = amp * (1. + 0.28 * dice.roll() * (k / 3.).min(1.))
            * if s.pickup > 0. { (TAU * 0.5 * k * s.pickup).sin().abs().max(0.05) } else { 1. };
        let last = fall / (1. + (hz / s.damp).powf(1.25));
        let pan = dice.roll() * s.wide * (0.35 + (k / 8.).min(0.65));
        let ph = dice.roll() * 0.5;
        if s.apart > 0. {
            // Three strings drift apart: first strong and short, then soft and long.
            for (cents, g, l) in [(-1., 0.42, 0.55), (0.15, 0.40, 0.62), (1.1, 0.18, 1.5)] {
                let cents = cents * s.apart * (0.8 + 0.4 * dice.unit());
                ring(&mut out, hz * (cents / 1200.).exp2(), amp * g, last * l, ph, pan + cents * 0.15);
            }
        } else {
            ring(&mut out, hz, amp * 0.8, last * 0.7, ph, pan);
            ring(&mut out, hz * 1.00025, amp * 0.2, last * 1.5, ph, -pan);
        }
        if s.stack {
            ring(&mut out, hz * 1.4983, amp * 0.8, last * 0.7, ph + 2., pan);
            ring(&mut out, hz * 2.0012, amp * 0.6, last * 0.65, ph + 1., pan);
        }
        if s.twin > 0. {
            let up = if key < 59 { 2. } else { 1. };
            ring(&mut out, hz * up * (1.0014 + 0.0006 * dice.roll()), amp * s.twin, last * 0.7, ph + 1., -pan - 0.35);
        }
    }
    for &(hz, g) in s.body {
        let q = 0.09 + 0.12 * dice.unit();
        ring(&mut out, hz, g * s.knock * 0.8 * vel, q, 0., dice.roll() * 0.3);
    }
    let mut noise = hiss(0.12, 0.07, 0.4, &mut dice);
    filter(&mut noise, Pass::Low, s.tone * (0.6 + 0.7 * vel) * (up * 0.3).exp2(), 0.7);
    add(&mut out, &noise, s.knock * 2.4 * vel);
    if s.click > 0. {
        let mut c = hiss(0.03, 0.012, 0.2, &mut dice);
        filter(&mut c, Pass::Band, (s.cut * 0.8).clamp(1800., 5200.), 0.7);
        add(&mut out, &c, s.click * 2.2 * (0.3 + 0.7 * vel * vel));
    }
    // The wood is the same for every note of an instrument.
    corpus(&mut out, (s.cut + s.tone * 7.) as u32, s.span, if s.long > 5. { 10 } else { 18 }, s.wood);
    shape(&mut out, |t| 1. - (-t / s.rise).exp());
    bend(&mut out, s.sharp * vel * vel * (-up * 0.3).exp2().min(1.5), 0.035);
    if s.amp.0 > 0. {
        amp(&mut out, s.amp.0 * (0.6 + 0.4 * vel), s.amp.1);
    }
    close(&mut out, 0.25);
    out
}
// Bars and tongues: a few partials that are no harmonics.
struct Bar {
    partials: &'static [(f32, f32, f32)],
    fall: f32,
    per: f32,
    stick: f32,
    tone: f32,
}
static XYLO: Bar = Bar {
    partials: &[(1., 1., 1.), (3., 0.45, 0.45), (6.1, 0.2, 0.2), (9.4, 0.08, 0.1)],
    fall: 0.75, per: 1.3, stick: 0.3, tone: 3600.,
};
static PANS: Bar = Bar {
    partials: &[(1., 1., 1.), (2.003, 0.75, 0.85), (3.01, 0.32, 0.6), (4.03, 0.2, 0.45), (5.07, 0.1, 0.3), (1.5, 0.06, 0.4), (6.9, 0.05, 0.15)],
    fall: 1.5, per: 1.8, stick: 0.16, tone: 1900.,
};
static HANDPAN: Bar = Bar {
    partials: &[(1., 1., 1.), (2.001, 0.5, 0.85), (2.998, 0.28, 0.7), (4.02, 0.07, 0.3), (5.3, 0.04, 0.15)],
    fall: 4.2, per: 2., stick: 0.16, tone: 700.,
};
static COMB: Bar = Bar {
    partials: &[(1., 1., 1.), (2.01, 0.14, 0.7), (5.8, 0.22, 0.22), (6.27, 0.12, 0.3), (11.4, 0.07, 0.08)],
    fall: 3.2, per: 2., stick: 0.14, tone: 4200.,
};
static CELESTA: Bar = Bar {
    partials: &[(1., 1., 1.), (2., 0.06, 0.6), (4.1, 0.14, 0.35), (6.8, 0.06, 0.16), (10.2, 0.03, 0.08)],
    fall: 3.4, per: 2., stick: 0.12, tone: 1500.,
};
static TUBES: Bar = Bar {
    partials: &[(1., 0.55, 1.), (2., 1., 0.9), (3.01, 0.85, 0.7), (4.17, 0.7, 0.55), (5.43, 0.5, 0.4), (6.79, 0.35, 0.3), (8.21, 0.25, 0.22)],
    fall: 8., per: 3., stick: 0.12, tone: 3000.,
};
static TIMPANI: Bar = Bar {
    partials: &[(1., 1., 1.), (1.504, 0.55, 0.8), (1.992, 0.38, 0.62), (2.445, 0.22, 0.45), (2.89, 0.14, 0.35), (0.63, 0.25, 0.12)],
    fall: 1.3, per: 2., stick: 0.3, tone: 420.,
};
static BALAFON: Bar = Bar {
    partials: &[(1., 1., 1.), (2.9, 0.34, 0.35), (4.8, 0.2, 0.22), (7.3, 0.12, 0.12), (2.02, 0.1, 0.5)],
    fall: 0.85, per: 1.3, stick: 0.34, tone: 1500.,
};
static BRONZE: Bar = Bar {
    partials: &[(1., 1., 1.), (1.006, 0.45, 0.95), (2.68, 0.34, 0.5), (3.91, 0.22, 0.35), (5.22, 0.16, 0.25), (7.1, 0.09, 0.14)],
    fall: 5.5, per: 2.2, stick: 0.18, tone: 2200.,
};
static MARIMBA: Bar = Bar {
    partials: &[(1., 1., 1.), (3.93, 0.28, 0.28), (9.3, 0.10, 0.09), (0.5, 0.05, 0.6)],
    fall: 1.5, per: 1.2, stick: 0.22, tone: 900.,
};
static VIBES: Bar = Bar {
    partials: &[(1., 1., 1.), (4., 0.22, 0.42), (10.1, 0.07, 0.1), (2.01, 0.03, 0.7)],
    fall: 7., per: 2., stick: 0.08, tone: 2400.,
};
static KALIMBA: Bar = Bar {
    partials: &[(1., 1., 1.), (2., 0.12, 0.6), (5.42, 0.24, 0.13), (6.3, 0.14, 0.1), (13.2, 0.05, 0.05)],
    fall: 2.2, per: 1.7, stick: 0.2, tone: 1800.,
};
static GLOCK: Bar = Bar {
    partials: &[(1., 1., 1.), (2.76, 0.42, 0.55), (5.4, 0.22, 0.3), (8.93, 0.1, 0.16)],
    fall: 4.5, per: 2., stick: 0.1, tone: 6000.,
};
fn mallet(b: &Bar, key: u8, vel: f32, turn: u8) -> Buf {
    let mut dice = Dice::new(key as u32 * 31 + 9 + turn as u32 * 52361);
    let f = hz_of(key as f32);
    let fall = b.fall * (-(key as f32 - 72.) / 12. / b.per).exp2();
    let mut out = silence((fall * 1.2).clamp(0.5, 6.));
    for (i, &(r, a, l)) in b.partials.iter().enumerate() {
        // Every bar is cut a little differently, and every stroke finds another spot.
        let a = if i == 0 { a } else { a * (0.35 + 0.65 * vel) * (1. + 0.3 * dice.roll()) };
        let r = if i == 0 { r } else { r * (1. + 0.002 * dice.roll()) };
        let pan = if i == 0 { 0. } else { dice.roll() * 0.6 };
        ring(&mut out, f * r, a * 0.6, fall * l, 0., pan);
        ring(&mut out, f * r * 1.0006, a * 0.4, fall * l * 1.1, 0.3, -pan);
    }
    let mut noise = hiss(0.08, 0.035, 0.3, &mut dice);
    filter(&mut noise, Pass::Low, b.tone * (0.6 + 0.6 * vel), 0.8);
    add(&mut out, &noise, b.stick * 2. * vel);
    corpus(&mut out, b.tone as u32, (180., 5000.), 12, 0.12);
    shape(&mut out, |t| 1. - (-t / 0.0012).exp());
    close(&mut out, 0.2);
    out
}
// A hammer on a tine in front of a pickup, which bends loud notes.
fn tine(reed: bool, key: u8, vel: f32) -> Buf {
    if reed {
        return reeds(key, vel);
    }
    let f = hz_of(key as f32);
    let up = (key as f32 - 60.) / 12.;
    let fall = 7. * (-up / 1.9).exp2();
    let mut out = silence((fall * 1.1).clamp(1., 6.));
    ring(&mut out, f, 0.8, fall, 0., 0.);
    ring(&mut out, f * 1.0005, 0.2, fall * 1.4, 1., 0.);
    let bite = 0.25 + 0.75 * vel;
    let bend = (0.25 + 1.5 * vel * vel) * (-up * 0.4).exp2().min(1.6);
    for x in &mut out {
        let v = x[0] * bend + 0.32;
        let y = (v / (1. + v * v * 0.55) - 0.32 / (1. + 0.32 * 0.32 * 0.55)) / bend;
        *x = [y * 0.9, y * 0.9];
    }
    ring(&mut out, f * 6.27, 0.10 * bite, 0.42 * (-up / 2.).exp2(), 0., 0.25);
    ring(&mut out, f * 6.31, 0.05 * bite, 0.3, 0.5, -0.3);
    ring(&mut out, f * 17.55, 0.035 * bite * vel, 0.09, 0., 0.);
    let mut thud = hiss(0.06, 0.03, 0.2, &mut Dice::new(key as u32));
    filter(&mut thud, Pass::Low, 700., 0.8);
    add(&mut out, &thud, 0.18 * vel);
    filter(&mut out, Pass::High, 28., 0.7);
    shape(&mut out, |t| 1. - (-t / 0.0014).exp());
    close(&mut out, 0.3);
    out
}

// A steel reed between two plates: it swings further to one side than to the other.
fn reeds(key: u8, vel: f32) -> Buf {
    let f = hz_of(key as f32);
    let up = (key as f32 - 60.) / 12.;
    let fall = 4.6 * (-up / 1.8).exp2();
    let mut out = silence((fall * 1.1).clamp(0.9, 4.5));
    ring(&mut out, f, 0.85, fall, 0., 0.);
    ring(&mut out, f * 1.0006, 0.15, fall * 1.3, 1., 0.);
    let near = (0.34 + 0.42 * vel * vel) * (-up * 0.25).exp2().min(1.15);
    for x in &mut out {
        let v = x[0] * near;
        let y = v / (1. - 0.9 * v.min(0.95)) * 0.8;
        *x = [y / near; 2];
    }
    filter(&mut out, Pass::High, (f * 0.7).max(70.), 0.8);
    ring(&mut out, f * 6.9, 0.05 * vel, 0.16, 0., 0.15);
    let dice = &mut Dice::new(key as u32 + 400);
    let mut thud = hiss(0.06, 0.028, 0.2, dice);
    filter(&mut thud, Pass::Band, 900., 0.8);
    add(&mut out, &thud, 0.22 * vel);
    filter(&mut out, Pass::Low, 2600. + 3600. * vel, 0.7);
    shape(&mut out, |t| 1. - (-t / 0.0012).exp());
    close(&mut out, 0.3);
    out
}

// Many players or singers on one note, looped where they are steady.
struct Section {
    players: usize,
    // Spread of their tuning in cents, and depth of their vibrato.
    loose: f32,
    vibrato: f32,
    // A pulse is hollow and vocal, a saw is a bow.
    pulse: f32,
    cut: f32,
    air: f32,
    // Resonances: frequency, width and gain. Voices follow these alone.
    body: &'static [(f32, f32, f32)],
    vocal: bool,
    // Seconds until the tone is fully open.
    swell: f32,
    // Depth of the wood, and the cents that each player slides up from.
    wood: f32,
    slide: f32,
}
static REEDS: Section = Section {
    players: 3, loose: 8., vibrato: 0., pulse: 0.22, cut: 5200., air: 0.012,
    body: &[(420., 2., 0.4), (980., 2., 0.5), (2100., 2., 0.35)], vocal: false, swell: 0., wood: 0.4, slide: 6.,
};
static BANDO: Section = Section {
    players: 2, loose: 2., vibrato: 0., pulse: 0.3, cut: 4400., air: 0.014,
    body: &[(380., 2., 0.5), (860., 2., 0.6), (1700., 2., 0.3)], vocal: false, swell: 0., wood: 0.45, slide: 5.,
};
static VIOLINS: Section = Section {
    players: 12, loose: 12., vibrato: 13., pulse: 0., cut: 6200., air: 0.016,
    body: &[(290., 4., 0.3), (470., 4., 0.3), (1100., 2., 0.3), (2800., 1.6, 0.7)], vocal: false, swell: 0., wood: 0.5, slide: 20.,
};
static LOWS: Section = Section {
    players: 7, loose: 9., vibrato: 7., pulse: 0., cut: 3200., air: 0.02,
    body: &[(100., 3., 0.5), (190., 3., 0.5), (420., 2., 0.4), (1100., 2., 0.3)], vocal: false, swell: 0., wood: 0.5, slide: 18.,
};
static RIFFS: Section = Section {
    players: 5, loose: 7., vibrato: 4., pulse: 0.14, cut: 5600., air: 0.02,
    body: &[(620., 1.6, 0.6), (1350., 1.6, 0.8), (2600., 2., 0.5)], vocal: false, swell: 0.025, wood: 0.25, slide: 60.,
};
static OHH: Section = Section {
    players: 8, loose: 12., vibrato: 14., pulse: 0.35, cut: 3600., air: 0.04,
    body: &[(500., 6., 1.), (880., 7., 0.6), (2550., 9., 0.1)], vocal: true, swell: 0., wood: 0., slide: 35.,
};
static MMM: Section = Section {
    players: 8, loose: 11., vibrato: 11., pulse: 0.35, cut: 1500., air: 0.02,
    body: &[(270., 4., 1.), (1050., 8., 0.08), (2200., 9., 0.02)], vocal: true, swell: 0., wood: 0., slide: 30.,
};
static EHH: Section = Section {
    players: 7, loose: 13., vibrato: 13., pulse: 0.35, cut: 5600., air: 0.045,
    body: &[(540., 6., 1.), (1820., 8., 0.8), (2550., 9., 0.5), (3500., 9., 0.14)], vocal: true, swell: 0., wood: 0., slide: 40.,
};
static STRINGS: Section = Section {
    players: 10, loose: 11., vibrato: 9., pulse: 0., cut: 4600., air: 0.018,
    body: &[(290., 3., 0.5), (480., 3., 0.4), (1100., 2., 0.35), (2600., 1.6, 0.5)],
    vocal: false, swell: 0., wood: 0.5, slide: 18.,
};
static BRASS: Section = Section {
    players: 5, loose: 6., vibrato: 2.5, pulse: 0.25, cut: 3600., air: 0.01,
    body: &[(520., 1.5, 0.6), (1300., 1.4, 0.7), (2300., 2., 0.3)],
    vocal: false, swell: 0.07, wood: 0.15, slide: 35.,
};
static AAH: Section = Section {
    players: 8, loose: 13., vibrato: 16., pulse: 0.35, cut: 5200., air: 0.05,
    body: &[(730., 7., 1.), (1150., 8., 0.6), (2750., 9., 0.24), (3500., 9., 0.14)],
    vocal: true, swell: 0., wood: 0., slide: 35.,
};
static OOH: Section = Section {
    players: 8, loose: 12., vibrato: 13., pulse: 0.35, cut: 2600., air: 0.035,
    body: &[(360., 5., 1.), (760., 7., 0.42), (2500., 9., 0.05)],
    vocal: true, swell: 0., wood: 0., slide: 35.,
};
fn section(s: &Section, key: u8) -> (Buf, [u32; 2]) {
    let mut dice = Dice::new(key as u32 * 13 + 3);
    let f = hz_of(key as f32);
    let (start, end, fade) = (1.5, 4.9, 1.3);
    let mut out = silence(end);
    for p in 0..s.players {
        let seat = (p as f32 + 0.5) / s.players as f32 * 2. - 1.;
        let g = sides(seat * 0.85);
        let tune = (dice.roll() * s.loose / 1200.).exp2();
        let rate = 4.7 + dice.roll() * 0.7;
        let deep = s.vibrato * (0.7 + 0.5 * dice.unit()) / 1200. * 0.6931;
        let (mut ph, mut lfo) = (dice.unit(), dice.unit());
        let (late, mut drift) = (0.05 * dice.unit(), 0.);
        let (d2, wander) = (1. / SR, dice.unit() * 6.);
        // Nobody holds a note perfectly still.
        let (breath, slow) = (dice.unit() * 6., 2.1 + 1.6 * dice.unit());
        let slide = s.slide * (0.4 + 0.9 * dice.unit()) / 1200. * 0.6931;
        let mut force = 1.;
        for (i, o) in out.iter_mut().enumerate() {
            let t = i as f32 * d2;
            lfo = (lfo + rate * d2).fract();
            if i % 64 == 0 {
                drift = (t * 0.9 + wander).sin() * 0.0009 + (t * 2.3 + wander * 2.).sin() * 0.0005
                    - slide * (-(t - late).max(0.) / 0.06).exp();
                force = 1. + 0.13 * (t * slow * 2. + breath).sin() + 0.08 * (t * slow * 5.3 + breath * 3.).sin();
            }
            let grown = (t / 0.5).min(1.);
            let d = f * tune * (1. + (TAU * lfo).sin() * deep * grown + drift) * d2;
            ph = (ph + d).fract();
            let saw = 2. * ph - 1. - super::blep(ph, d);
            let y = if s.pulse > 0. {
                let q = (ph + s.pulse).fract();
                saw - (2. * q - 1. - super::blep(q, d)) * 0.85
            } else {
                saw
            } * ((t - late) / 0.03).clamp(0., 1.) * force;
            o[0] += y * g[0];
            o[1] += y * g[1];
        }
    }
    let mut noise = hiss(end, 900., 1., &mut dice);
    filter(&mut noise, Pass::Band, (f * 3.).clamp(700., 4200.), 0.6);
    add(&mut out, &noise, s.air * s.players as f32);
    if s.vocal {
        // Small voices have smaller mouths.
        let size = 1. + ((key as f32 - 55.) / 12.).clamp(-0.6, 1.4) * 0.09;
        let dry = out.clone();
        out.fill([0.; 2]);
        for &(hz, q, g) in s.body {
            let mut b = dry.clone();
            // The lowest resonance follows notes above it, as singers do.
            let hz = if hz < 1000. { (hz * size).max(f * 1.02) } else { hz * size };
            filter(&mut b, Pass::Band, hz, q * 0.75);
            add(&mut out, &b, g);
        }
        add(&mut out, &dry, 0.025);
    } else {
        let dry = out.clone();
        for &(hz, q, g) in s.body {
            let mut b = dry.clone();
            filter(&mut b, Pass::Band, hz, q);
            add(&mut out, &b, g);
        }
        corpus(&mut out, s.cut as u32, (200., 5200.), 22, s.wood);
        filter(&mut out, Pass::High, f * 0.6, 0.7);
    }
    let cut = s.cut * ((key as f32 - 60.) / 12. * 0.3).exp2();
    if s.swell > 0. {
        // Brass starts dark and opens.
        let mut dark = out.clone();
        filter(&mut dark, Pass::Low, cut * 0.22, 0.8);
        for (i, (o, d)) in out.iter_mut().zip(&dark).enumerate() {
            let u = 1. - (-(i as f32) / SR / s.swell).exp();
            *o = [d[0] + (o[0] - d[0]) * u, d[1] + (o[1] - d[1]) * u];
        }
    }
    filter(&mut out, Pass::Low, cut, 0.7);
    filter(&mut out, Pass::Low, cut * 1.7, 0.6);
    let [a, b, x] = [start, end, fade].map(|t| (t * SR) as usize);
    for k in 0..x {
        let u = k as f32 / x as f32 * TAU / 4.;
        let (old, new) = (out[b - x + k], out[a - x + k]);
        out[b - x + k] = [0, 1].map(|c| old[c] * u.cos() + new[c] * u.sin());
    }
    let tail = out[a..a + 8].to_vec();
    out.extend(tail);
    (out, [a as u32, b as u32])
}
// One player. The loop holds whole periods, so it repeats without any seam.
struct Wind {
    harmonics: &'static [f32],
    vibrato: f32,
    swell: f32,
    rate: f32,
    breath: f32,
    tone: f32,
    body: &'static [(f32, f32, f32)],
    // The list of harmonics starts an octave below the note.
    low: bool,
    // Wood around a bow, small changes of pitch in cents, and the seconds in which a
    // brass tone opens from dark to bright.
    wood: f32,
    drift: f32,
    opens: f32,
    // Cents that the note slides up from, and the puff of air at its start.
    slide: f32,
    puff: f32,
}
const STILL: Wind = Wind {
    harmonics: &[1.], vibrato: 0., swell: 0., rate: 5., breath: 0.01, tone: 2., body: &[], low: false,
    wood: 0., drift: 2.5, opens: 0., slide: 0., puff: 0.,
};
static DRAWBAR: Wind = Wind {
    harmonics: &[0.75, 1., 0.7, 0.55, 0., 0.22, 0., 0.3, 0., 0.06, 0., 0.08, 0., 0., 0., 0.14],
    low: true, drift: 0.6, breath: 0.004, tone: 5., puff: 0.05, ..STILL
};
static PIPES: Wind = Wind {
    harmonics: &[0.5, 1., 0.18, 0.8, 0.1, 0.35, 0.06, 0.5, 0.04, 0.1, 0.03, 0.22, 0.02, 0.05, 0.02, 0.2],
    low: true, drift: 1.2, breath: 0.03, tone: 3., opens: 0.02, puff: 0.09, ..STILL
};
static HARP_REED: Wind = Wind {
    harmonics: &[0.75, 1., 0.85, 0.62, 0.66, 0.5, 0.36, 0.3, 0.26, 0.2, 0.15, 0.11, 0.08, 0.06, 0.04],
    vibrato: 6., swell: 0.22, rate: 5.5, breath: 0.03, tone: 4., body: &[(900., 2., 0.5), (2300., 2., 0.5)],
    drift: 4., slide: 30., opens: 0.015, ..STILL
};
static VIOLIN: Wind = Wind {
    harmonics: &[
        1., 0.85, 0.72, 0.62, 0.5, 0.42, 0.4, 0.3, 0.25, 0.22, 0.18, 0.16, 0.14, 0.12, 0.1, 0.085, 0.07, 0.06, 0.05, 0.04,
    ],
    vibrato: 19., swell: 0.09, rate: 5.75, breath: 0.03, tone: 5.,
    body: &[(280., 5., 0.5), (460., 5., 0.5), (1000., 2., 0.3), (2700., 1.6, 0.6)],
    wood: 0.7, drift: 4., opens: 0.02, slide: 28., puff: 0.12, ..STILL
};
static TRUMPET: Wind = Wind {
    harmonics: &[0.62, 0.95, 1., 0.9, 0.78, 0.62, 0.48, 0.36, 0.27, 0.2, 0.14, 0.1, 0.07, 0.05, 0.035, 0.025],
    vibrato: 9., swell: 0.1, rate: 5.25, breath: 0.012, tone: 3., body: &[(1250., 1.6, 0.4), (2400., 2., 0.3)],
    drift: 3., opens: 0.03, slide: 45., puff: 0.08, ..STILL
};
static MUTE: Wind = Wind {
    harmonics: &[0.2, 0.3, 0.42, 0.6, 0.85, 1., 0.9, 0.72, 0.6, 0.45, 0.36, 0.28, 0.2, 0.15, 0.1, 0.07],
    vibrato: 10., swell: 0.1, rate: 5., breath: 0.03, tone: 4., body: &[(1700., 2.5, 0.8), (3100., 3., 0.4)],
    drift: 3.5, opens: 0.018, slide: 40., puff: 0.08, ..STILL
};
static TROMBONE: Wind = Wind {
    harmonics: &[0.6, 0.95, 1., 0.88, 0.74, 0.6, 0.47, 0.37, 0.29, 0.22, 0.17, 0.13, 0.1, 0.07, 0.05, 0.04, 0.03, 0.02],
    vibrato: 7., swell: 0.08, rate: 4.75, breath: 0.012, tone: 4., body: &[(520., 1.5, 0.5), (1300., 2., 0.3)],
    drift: 3., opens: 0.045, slide: 50., puff: 0.07, ..STILL
};
static HORN: Wind = Wind {
    harmonics: &[1., 0.95, 0.62, 0.36, 0.2, 0.12, 0.075, 0.045, 0.03, 0.02, 0.012],
    vibrato: 3., swell: 0.05, rate: 4.5, breath: 0.012, tone: 3., body: &[(340., 1.5, 0.5), (700., 2., 0.3)],
    drift: 3., opens: 0.06, slide: 40., puff: 0.05, ..STILL
};
static CLARINET: Wind = Wind {
    harmonics: &[1., 0.04, 0.62, 0.05, 0.38, 0.09, 0.2, 0.1, 0.13, 0.08, 0.07, 0.05, 0.03],
    vibrato: 3., swell: 0.05, rate: 4.75, breath: 0.022, tone: 3., drift: 2.5, opens: 0.016, slide: 15., puff: 0.05, ..STILL
};
static OBOE: Wind = Wind {
    harmonics: &[0.55, 0.85, 1., 0.72, 0.42, 0.28, 0.3, 0.2, 0.13, 0.09, 0.06, 0.04, 0.025],
    vibrato: 10., swell: 0.14, rate: 5.25, breath: 0.014, tone: 4., body: &[(1100., 3., 0.6), (2800., 3., 0.35)],
    drift: 2.5, opens: 0.012, slide: 15., puff: 0.04, ..STILL
};
static ALTO: Wind = Wind {
    harmonics: &[1., 0.9, 0.72, 0.55, 0.5, 0.34, 0.28, 0.24, 0.18, 0.15, 0.12, 0.09, 0.07, 0.05, 0.04, 0.03],
    vibrato: 13., swell: 0.14, rate: 5., breath: 0.07, tone: 3.5, body: &[(650., 2., 0.5), (1350., 2.5, 0.45), (2600., 3., 0.3)],
    drift: 5., opens: 0.022, slide: 55., puff: 0.16, ..STILL
};
static TENOR: Wind = Wind {
    harmonics: &[0.85, 1., 0.85, 0.62, 0.52, 0.4, 0.34, 0.26, 0.22, 0.17, 0.14, 0.11, 0.09, 0.07, 0.05, 0.04, 0.03],
    vibrato: 12., swell: 0.14, rate: 4.75, breath: 0.1, tone: 4., body: &[(480., 2., 0.5), (1050., 2.5, 0.5), (2200., 3., 0.3)],
    drift: 5., opens: 0.026, slide: 60., puff: 0.2, ..STILL
};
static ROCKER: Wind = Wind {
    harmonics: &[0.8, 1., 1., 0.8, 0., 0.5, 0., 0.5, 0., 0.3, 0., 0.3, 0., 0., 0., 0.3],
    low: true, drift: 0.8, breath: 0.004, tone: 5., puff: 0.08, ..STILL
};
static MELODICA: Wind = Wind {
    harmonics: &[0.9, 1., 0.6, 0.75, 0.42, 0.4, 0.3, 0.22, 0.17, 0.12, 0.09, 0.06, 0.04],
    vibrato: 2., swell: 0.1, rate: 5., breath: 0.03, tone: 4., body: &[(1200., 2., 0.4)], drift: 3., opens: 0.014, slide: 20., ..STILL
};
static VIOLA: Wind = Wind {
    harmonics: &[0.95, 0.95, 0.75, 0.6, 0.5, 0.45, 0.33, 0.27, 0.24, 0.18, 0.15, 0.13, 0.1, 0.09, 0.07, 0.06, 0.05, 0.04, 0.03],
    vibrato: 17., swell: 0.08, rate: 5.25, breath: 0.03, tone: 5.,
    body: &[(220., 5., 0.5), (360., 5., 0.5), (800., 2., 0.4), (2100., 1.8, 0.4)],
    wood: 0.7, drift: 4., opens: 0.025, slide: 28., puff: 0.11, ..STILL
};
static BOWED: Wind = Wind {
    harmonics: &[
        0.6, 1., 0.85, 0.66, 0.55, 0.42, 0.36, 0.3, 0.24, 0.2, 0.17, 0.15, 0.12, 0.1, 0.09, 0.08, 0.07, 0.06, 0.05, 0.045, 0.04, 0.03,
    ],
    vibrato: 9., swell: 0.06, rate: 4.5, breath: 0.04, tone: 6., body: &[(62., 4., 0.5), (110., 4., 0.6), (240., 3., 0.4), (700., 2., 0.3)],
    wood: 0.6, drift: 4., opens: 0.05, slide: 20., puff: 0.12, ..STILL
};
static ERHU: Wind = Wind {
    harmonics: &[0.75, 1., 0.9, 0.75, 0.55, 0.6, 0.42, 0.3, 0.26, 0.18, 0.14, 0.1, 0.08, 0.06, 0.04],
    vibrato: 30., swell: 0.14, rate: 6., breath: 0.035, tone: 4., body: &[(750., 4., 0.7), (1500., 4., 0.5), (2900., 3., 0.4)],
    wood: 0.5, drift: 6., opens: 0.018, slide: 70., puff: 0.1, ..STILL
};
static FLUGEL: Wind = Wind {
    harmonics: &[0.95, 1., 0.72, 0.48, 0.3, 0.19, 0.12, 0.08, 0.05, 0.032, 0.02],
    vibrato: 9., swell: 0.08, rate: 5., breath: 0.02, tone: 3., body: &[(800., 1.6, 0.4)], drift: 3., opens: 0.035, slide: 40., puff: 0.08, ..STILL
};
static TUBA: Wind = Wind {
    harmonics: &[0.9, 1., 0.8, 0.55, 0.38, 0.26, 0.17, 0.11, 0.07, 0.05, 0.03, 0.02],
    vibrato: 3., swell: 0.05, rate: 4.5, breath: 0.014, tone: 5., body: &[(240., 1.5, 0.4)], drift: 3., opens: 0.06, slide: 35., puff: 0.08, ..STILL
};
static SOPRANO: Wind = Wind {
    harmonics: &[1., 0.75, 0.62, 0.55, 0.36, 0.3, 0.22, 0.17, 0.13, 0.1, 0.07, 0.05, 0.03],
    vibrato: 14., swell: 0.13, rate: 5.25, breath: 0.05, tone: 3., body: &[(1000., 2.5, 0.5), (2000., 3., 0.4)],
    drift: 4., opens: 0.018, slide: 45., puff: 0.12, ..STILL
};
static BARI: Wind = Wind {
    harmonics: &[0.7, 0.95, 1., 0.8, 0.65, 0.55, 0.45, 0.36, 0.3, 0.25, 0.2, 0.17, 0.14, 0.11, 0.09, 0.07, 0.05, 0.04, 0.03],
    vibrato: 8., swell: 0.1, rate: 4.5, breath: 0.09, tone: 6., body: &[(350., 2., 0.5), (780., 2.5, 0.5), (1800., 3., 0.3)],
    drift: 5., opens: 0.035, slide: 50., puff: 0.2, ..STILL
};
static BASSOON: Wind = Wind {
    harmonics: &[0.5, 0.8, 1., 0.9, 0.55, 0.35, 0.25, 0.2, 0.17, 0.12, 0.09, 0.07, 0.05, 0.03],
    vibrato: 6., swell: 0.08, rate: 5., breath: 0.016, tone: 5., body: &[(470., 3., 0.8), (1180., 3., 0.3)],
    drift: 2.5, opens: 0.02, slide: 15., puff: 0.07, ..STILL
};
static PICCOLO: Wind = Wind {
    harmonics: &[1., 0.28, 0.1, 0.03, 0.012], vibrato: 8., swell: 0.14, rate: 5.5, breath: 0.09, tone: 1.4,
    drift: 3.5, slide: 20., puff: 0.3, opens: 0.006, ..STILL
};
static RECORDER: Wind = Wind {
    harmonics: &[1., 0.07, 0.24, 0.03, 0.06, 0.012], vibrato: 3., swell: 0.1, rate: 5., breath: 0.06, tone: 2.,
    drift: 3., slide: 18., puff: 0.28, opens: 0.006, ..STILL
};
static BANSURI: Wind = Wind {
    harmonics: &[1., 0.46, 0.2, 0.09, 0.05, 0.025, 0.012], vibrato: 14., swell: 0.2, rate: 4.75, breath: 0.17, tone: 1.8,
    drift: 5., slide: 60., puff: 0.35, opens: 0.012, ..STILL
};
static SHAKU: Wind = Wind {
    harmonics: &[1., 0.3, 0.36, 0.1, 0.1, 0.04, 0.02], vibrato: 20., swell: 0.3, rate: 4.25, breath: 0.34, tone: 2.2,
    drift: 7., slide: 90., puff: 0.6, opens: 0.015, ..STILL
};
static OCARINA: Wind = Wind {
    harmonics: &[1., 0.035, 0.05, 0.01], vibrato: 7., swell: 0.12, rate: 5., breath: 0.05, tone: 1.5,
    drift: 3., slide: 25., puff: 0.2, opens: 0.006, ..STILL
};
static LIPS: Wind = Wind {
    harmonics: &[1., 0.02, 0.006], vibrato: 20., swell: 0.14, rate: 5.5, breath: 0.1, tone: 1.1,
    drift: 9., slide: 80., puff: 0.15, ..STILL
};
static GLASS: Wind = Wind {
    harmonics: &[1., 0.05, 0.03, 0.01], vibrato: 1., swell: 0.16, rate: 4.25, breath: 0.02, tone: 2., drift: 2.5, slide: 6., ..STILL
};
static PAN: Wind = Wind {
    harmonics: &[1., 0.04, 0.2, 0.02, 0.05, 0.01], vibrato: 5., swell: 0.16, rate: 4.5, breath: 0.3, tone: 1.5,
    drift: 4., slide: 35., puff: 0.5, opens: 0.01, ..STILL
};
static FLUTE: Wind = Wind {
    harmonics: &[1., 0.34, 0.16, 0.05, 0.025, 0.01],
    vibrato: 7., swell: 0.16, rate: 5., breath: 0.11, tone: 1.6, drift: 3.5, slide: 20., puff: 0.3, opens: 0.008, ..STILL
};
static CELLO: Wind = Wind {
    harmonics: &[
        0.8, 1., 0.75, 0.62, 0.42, 0.45, 0.3, 0.22, 0.24, 0.18, 0.14, 0.12, 0.1, 0.08, 0.07, 0.06,
        0.05, 0.045, 0.04, 0.034, 0.03, 0.026, 0.022, 0.02,
    ],
    vibrato: 15., swell: 0.07, rate: 5., breath: 0.02, tone: 4.,
    body: &[(105., 6., 0.6), (190., 5., 0.7), (420., 4., 0.5), (1050., 2., 0.35), (2300., 2., 0.4)],
    wood: 0.6, drift: 4., opens: 0.03, slide: 25., puff: 0.1, ..STILL
};
fn wind(s: &Wind, key: u8, vel: f32) -> (Buf, [u32; 2], f32) {
    let mut dice = Dice::new(key as u32 * 5 + 1);
    let want = hz_of(key as f32) * if s.low { 0.5 } else { 1. };
    // Whole periods of the note and of its vibrato in four seconds.
    let f = (want * 4.).round() / 4.;
    let (a, l) = ((0.9 * SR) as usize, (4. * SR) as usize);
    let mut out = silence(4.9);
    let deep = s.vibrato / 1200. * 0.6931;
    let phases: Vec<f32> = s.harmonics.iter().map(|_| dice.roll() * 0.6).collect();
    let step = TAU as f64 / SR as f64;
    // Slow changes that also fit the loop, so that no two seconds are alike.
    let waves: [(f32, f32); 5] = std::array::from_fn(|i| (TAU * 0.25 * [1., 2., 3., 5., 7.][i], dice.unit() * TAU));
    let much = s.drift / 1200. * 0.6931 * 0.5;
    let slide = s.slide * (0.5 + 0.5 * vel) / 1200. * 0.6931;
    // Softer notes have less of the high harmonics.
    let soft = 0.3 + 0.7 * vel;
    let tilt: Vec<f32> = (0..s.harmonics.len()).map(|k| soft.powf(k as f32 * 0.3)).collect();
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f64 / SR as f64;
        let on = ((t as f32 - 0.25) / 0.55).clamp(0., 1.);
        let w = (s.rate as f64 * t * TAU as f64) as f32;
        // The integral of the vibrato, so that the note returns to where it began.
        let ph = f as f64 * i as f64 * step
            - ((f * deep / s.rate) as f64) * (w.cos() as f64) * on as f64;
        let mut off = slide * 0.035 * ((-(t as f32) / 0.035).exp() - 1.);
        let mut force = 1.;
        for (i, (w, p)) in waves.iter().enumerate() {
            let x = w * t as f32 + p;
            off -= much * x.cos() / w;
            force += x.sin() * [0.03, 0.025, 0.02, 0.014, 0.01][i] * (s.drift / 4.).min(1.2);
        }
        let ph = ((ph + (f * TAU * off) as f64) % (TAU as f64)) as f32;
        let loud = (1. + w.sin() * s.swell * on) * force;
        let mut y = [0f32; 2];
        for (k, (h, p)) in s.harmonics.iter().zip(&phases).enumerate() {
            let k1 = k as f32 + 1.;
            if f * k1 > 15000. {
                break;
            }
            let open = if s.opens > 0. { 1. - (-(t as f32) / (s.opens * (0.3 + 0.28 * k1))).exp() } else { 1. };
            let v = (ph * k1 + p).sin() * h * open * tilt[k] * if k > 0 { loud } else { 1. };
            let side = if k % 2 == 0 { 0.12 } else { -0.12 };
            y[0] += v * (1. - side);
            y[1] += v * (1. + side);
        }
        *o = y.map(|v| v * loud);
    }
    if !s.body.is_empty() {
        let dry = out.clone();
        for &(hz, q, g) in s.body {
            let mut b = dry.clone();
            filter(&mut b, Pass::Band, hz, q);
            add(&mut out, &b, g);
        }
    }
    corpus(&mut out, s.harmonics.len() as u32 * 97 + 5, (230., 5600.), 24, s.wood);
    if s.puff > 0. {
        let mut puff = hiss(0.16, 0.09, 0.3, &mut dice);
        filter(&mut puff, Pass::Band, (f * 2.6).clamp(700., 5000.), 0.8);
        shape(&mut puff, |t| 1. - (-t / 0.006).exp());
        add(&mut out, &puff, s.puff * (0.4 + 0.6 * vel));
    }
    let mut noise = hiss(4.9, 900., 0.5, &mut dice);
    filter(&mut noise, Pass::Band, f * s.tone, 1.4);
    // The breath fades into its own beginning, because noise has no period.
    let x = (0.5 * SR) as usize;
    let end = a + l;
    for k in 0..x {
        let u = k as f32 / x as f32 * TAU / 4.;
        let (old, new) = (noise[end - x + k], noise[a - x + k]);
        noise[end - x + k] = [0, 1].map(|c| old[c] * u.cos() + new[c] * u.sin());
    }
    add(&mut out, &noise, s.breath * 2.2);
    out.truncate(end);
    let tail = out[a..a + 8].to_vec();
    out.extend(tail);
    (out, [a as u32, end as u32], (want / f).log2() * 1200.)
}

// A room: eight delays that feed each other, each pass a little darker.
fn room(x: &mut Buf, time: f32, size: f32, mix: f32) {
    let sizes = [11.3, 13.9, 17.3, 19.9, 23.9, 27.1, 31.7, 37.3].map(|ms: f32| (ms * size * SR / 1000.) as usize + 1);
    let mut lines = sizes.map(|n| vec![0f32; n]);
    let back = sizes.map(|n| 10f32.powf(-3. * n as f32 / SR / time));
    let mut dull = [0f32; 8];
    let n = x.len();
    x.resize(n + (time * 0.9 * SR) as usize, [0.; 2]);
    for (i, f) in x.iter_mut().enumerate() {
        let got: [f32; 8] = std::array::from_fn(|k| lines[k][i % sizes[k]]);
        let sum = got.iter().sum::<f32>() * 0.25;
        let mut wet = [0f32; 2];
        for k in 0..8 {
            wet[k % 2] += got[k] * if k % 4 < 2 { 1. } else { -1. };
            dull[k] += (got[k] - sum - dull[k]) * 0.62;
            lines[k][i % sizes[k]] = f[k % 2] + dull[k] * back[k];
        }
        *f = [f[0] + wet[0] * mix, f[1] + wet[1] * mix];
    }
}
// Wood: many narrow resonances that stay where they are while the notes move.
fn corpus(x: &mut [Frame], seed: u32, (lo, hi): (f32, f32), count: usize, depth: f32) {
    if depth <= 0. {
        return;
    }
    let dice = &mut Dice::new(seed);
    let dry = x.to_vec();
    for i in 0..count {
        let hz = lo * (hi / lo).powf((i as f32 + 0.5 + 0.45 * dice.roll()) / count as f32);
        let mut b = dry.clone();
        filter(&mut b, Pass::Band, hz, 7. + 9. * dice.unit());
        let g = depth * (0.5 + 0.8 * dice.unit()) * if i % 2 == 0 { 1. } else { -1. };
        let s = sides(dice.roll() * 0.5);
        add(x, &b.iter().map(|f| [f[0] * s[0], f[1] * s[1]]).collect::<Vec<_>>(), g);
    }
}
// Starts away from the pitch by some cents and gets there quickly, as a hard pluck does.
fn bend(x: &mut Buf, cents: f32, speed: f32) {
    if cents == 0. {
        return;
    }
    let dry = x.clone();
    let mut at = 1f64;
    for (i, f) in x.iter_mut().enumerate() {
        let k = at as usize;
        if k + 2 >= dry.len() {
            *f = [0.; 2];
            continue;
        }
        let u = (at - k as f64) as f32;
        *f = [0, 1].map(|c| {
            let [a, b, d, e] = [dry[k - 1][c], dry[k][c], dry[k + 1][c], dry[k + 2][c]];
            b + 0.5 * u * (d - a + u * (2. * a - 5. * b + 4. * d - e + u * (3. * (b - d) + e - a)))
        });
        at += (cents / 1200. * (-(i as f32) / SR / speed).exp()).exp2() as f64;
    }
}
// A guitar amplifier and its loudspeaker.
fn amp(x: &mut [Frame], gain: f32, top: f32) {
    filter(x, Pass::High, 110., 0.7);
    let peak = loudest(x).max(1e-6);
    for f in x.iter_mut() {
        *f = f.map(|v| {
            let v = v / peak * gain;
            ((v + 0.18 * gain.min(1.)).tanh() - (0.18 * gain.min(1.)).tanh()) / gain.min(1.5)
        });
    }
    let mut edge = x.to_vec();
    filter(&mut edge, Pass::Band, 2500., 1.);
    add(x, &edge, 0.7);
    filter(x, Pass::High, 85., 0.8);
    filter(x, Pass::Low, top, 0.9);
    filter(x, Pass::Low, top * 1.15, 0.7);
}
// The long low tone of an old machine, and the log drum that grew out of it.
struct Sub {
    drop: f32,
    speed: f32,
    fall: f32,
    drive: f32,
    click: f32,
    // Second and third partial at the start.
    knock: [f32; 2],
}
static SUB: Sub = Sub { drop: 1.6, speed: 0.016, fall: 4.2, drive: 1.25, click: 0.14, knock: [0.06, 0.] };
static DIRT: Sub = Sub { drop: 1.9, speed: 0.014, fall: 3.6, drive: 5.5, click: 0.22, knock: [0.1, 0.05] };
static LOG: Sub = Sub { drop: 0.5, speed: 0.02, fall: 0.95, drive: 2.4, click: 0.3, knock: [0.5, 0.3] };
fn sub(s: &Sub, key: u8, vel: f32) -> Buf {
    let f = hz_of(key as f32);
    let mut out = silence(s.fall * 1.05);
    let mut ph = 0f64;
    let step = 10f32.powf(-3. / (s.fall * SR));
    let mut g = 1.;
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / SR;
        let x = (ph * std::f64::consts::TAU) as f32;
        let k = (-t / (s.fall * 0.07)).exp();
        let y = x.sin() + (2. * x).sin() * s.knock[0] * k + (3. * x).sin() * s.knock[1] * k;
        // The saturation eases off as the note fades, like a real circuit.
        let y = ((y * g + 0.06) * s.drive).tanh() / s.drive.min(1.6);
        *o = [y; 2];
        ph = (ph + (f * (1. + s.drop * vel * (-t / s.speed).exp()) / SR) as f64).fract();
        g *= step;
    }
    filter(&mut out, Pass::High, 18., 0.7);
    filter(&mut out, Pass::Low, (f * 14.).clamp(900., 5200.), 0.7);
    let dice = &mut Dice::new(key as u32 * 3 + 11);
    let mut c = hiss(0.03, 0.012, 0.1, dice);
    filter(&mut c, Pass::Band, 2300., 0.8);
    add(&mut out, &c, s.click * 2. * vel);
    close(&mut out, 0.3);
    out
}

fn loudest(x: &[Frame]) -> f32 {
    x.iter().flatten().fold(0f32, |m, v| m.max(v.abs()))
}
// How loud the start of a note seems, as the strongest tenth of a second.
fn weight(x: &[Frame]) -> f32 {
    let n = (0.1 * SR) as usize;
    x[..x.len().min(n * 12)]
        .chunks(n)
        .map(|c| (c.iter().flatten().map(|v| v * v).sum::<f32>() / (2 * n) as f32).sqrt())
        .fold(1e-6, f32::max)
}
struct Job {
    zone: Zone,
    vel: f32,
    turn: u8,
}
fn jobs(m: &Made) -> Vec<Job> {
    let mut list = vec![];
    // Force at which one of n layers begins.
    let edge = |i: usize, n: usize| (127. * (i as f32 / n as f32).powf(0.8)) as u8;
    if let Kit(kit) = m.build {
        for (k, (key, name)) in m.pads().iter().enumerate() {
            // Each pad reaches up to the next one.
            let hi = PADS.get(k + 1).map_or(*key + 1, |n| n.0 - 1);
            let (turns, layers) = drums::takes(kit, k);
            let n = layers.len();
            for (i, &vel) in layers.iter().enumerate() {
                for turn in 0..turns {
                    list.push(Job {
                        zone: Zone {
                            file: name.to_string(),
                            root: *key,
                            lo: *key,
                            hi,
                            vlo: if i == 0 { 0 } else { edge(i, n) + 1 },
                            vhi: if i + 1 == n { 127 } else { edge(i + 1, n) },
                            turn,
                            turns,
                            once: true,
                            choke: matches!(key, 42 | 44 | 46) as u8,
                            ..Default::default()
                        },
                        vel,
                        turn,
                    });
                }
            }
        }
        return list;
    }
    let step = match m.build {
        String(..) | Mallet(_) | Tine(_) | Sub(_) => 4,
        _ => 5,
    };
    let layers: &[f32] = match m.build {
        String(_, l) => l,
        Mallet(_) | Tine(_) => &[0.4, 1.],
        Wind(w) if !w.low => &[0.45, 1.],
        _ => &[1.],
    };
    let turns = match m.build {
        String(s, _) => s.takes,
        Mallet(_) => 2,
        _ => 1,
    };
    let roots: Vec<u8> = (m.keys.0..=m.keys.1).step_by(step).map(|k| k + 1).collect();
    for (k, &root) in roots.iter().enumerate() {
        let lo = if k == 0 { 0 } else { (roots[k - 1] + root) / 2 + 1 };
        let hi = roots.get(k + 1).map_or(127, |n| (root + n) / 2);
        let n = layers.len();
        for (i, &vel) in layers.iter().enumerate() {
            for turn in 0..turns {
                list.push(Job {
                    zone: Zone {
                        file: format!("{} {}", m.name, super::KEYS[root as usize % 12]),
                        root,
                        lo,
                        hi,
                        vlo: if i == 0 { 0 } else { edge(i, n) + 1 },
                        vhi: if i + 1 == n { 127 } else { edge(i + 1, n) },
                        turn,
                        turns,
                        ..Default::default()
                    },
                    vel,
                    turn,
                });
            }
        }
    }
    list
}
fn pad(key: u8) -> usize {
    drums::KEYS.iter().position(|k| *k == key).unwrap_or(0)
}
fn play(m: &Made, job: Job) -> (Zone, Arc<Sample>) {
    let mut zone = job.zone;
    let mut frames = match m.build {
        String(s, _) => stringed(s, zone.root, job.vel, job.turn),
        Mallet(b) => mallet(b, zone.root, job.vel, job.turn),
        Tine(reed) => tine(reed, zone.root, job.vel),
        Sub(s) => sub(s, zone.root, job.vel),
        Section(s) => {
            let (x, l) = section(s, zone.root);
            zone.looped = Some(l);
            x
        }
        Wind(s) => {
            let (x, l, cents) = wind(s, zone.root, job.vel);
            zone.looped = Some(l);
            zone.tune = cents;
            x
        }
        Kit(k) => drums::strike(k, pad(zone.root), job.vel, job.turn),
    };
    // Every note of an instrument is about as loud as the others; the velocity of the
    // player does the rest. Drums are balanced against each other by their peaks.
    let gain = if let Kit(k) = m.build {
        drums::goal(k.pads[pad(zone.root)].1) / loudest(&frames).max(1e-6)
    } else {
        let top = (zone.root as f32 - 72.).max(0.) / 12.;
        let bass = (48. - zone.root as f32).max(0.) / 12.;
        let low = if let Sub(_) = m.build { 1.6 } else { 1. };
        (0.17 * low * (1. - 0.12 * top + 0.12 * bass) / weight(&frames)).min(0.95 / loudest(&frames).max(1e-6))
    };
    for f in &mut frames {
        *f = f.map(|v| v * gain);
    }
    (zone, Arc::new(Sample { frames, hz: SR }))
}
pub fn build(i: usize, step: &(dyn Fn(f32) + Sync)) -> Bank {
    let m = &SHELF[i];
    let jobs = jobs(m);
    let count = jobs.len();
    let queue = std::sync::Mutex::new(jobs.into_iter().enumerate().collect::<Vec<_>>());
    let done = std::sync::Mutex::new(Vec::with_capacity(count));
    // Leaves processors for the song that may be playing. That only holds when the instruments
    // of a song wait for each other, and the first ones are ready sooner this way.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let hands = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 8);
    std::thread::scope(|s| {
        for _ in 0..hands {
            s.spawn(|| {
                crate::pool::calm();
                loop {
                    let Some((k, job)) = queue.lock().unwrap().pop() else {
                        break;
                    };
                    let zone = play(m, job);
                    let mut done = done.lock().unwrap();
                    done.push((k, zone));
                    step(done.len() as f32 / count as f32);
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    Bank { zones: done.into_iter().map(|d| d.1).collect(), missing: vec![], full: false }
}

#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn kits_are_complete() {
        let check = |m: &Made| {
            let Kit(kit) = m.build else { return };
            for (i, (key, name)) in m.pads().into_iter().enumerate() {
                assert_eq!(key, PADS[i].0);
                let (turns, layers) = drums::takes(kit, i);
                let hits: Vec<Buf> = (0..turns).map(|t| drums::strike(kit, i, 1., t)).collect();
                for x in &hits {
                    assert!(x.iter().flatten().all(|v| v.is_finite()) && loudest(x) > 0.2, "{} {name}", m.name);
                    let drift = x.iter().map(|f| f[0]).sum::<f32>() / x.len() as f32;
                    assert!(drift.abs() < 0.05, "{} {name} leans by {drift}", m.name);
                    assert!(loudest(&x[x.len() - 20..]) < 0.01, "{} {name} ends with a click", m.name);
                }
                // Two strokes of a drummer are alike, not the same.
                assert!(hits.len() == 1 || hits[0] != hits[1], "{} {name}", m.name);
                // Every force and turn of every key finds one recording.
                let zones: Vec<Zone> = jobs(m).into_iter().map(|j| j.zone).filter(|z| z.root == key).collect();
                assert_eq!(zones.len(), turns as usize * layers.len());
                for vel in 1..128 {
                    let n = zones.iter().filter(|z| (z.vlo..=z.vhi).contains(&vel)).count();
                    assert_eq!(n, turns as usize, "{} {name} at {vel}", m.name);
                }
            }
        };
        let kits: Vec<&Made> = SHELF.iter().filter(|m| m.group == "Drums").collect();
        std::thread::scope(|s| kits.chunks(kits.len().div_ceil(4)).for_each(|c| {
            s.spawn(move || c.iter().for_each(|m| check(m)));
        }));
        for (i, m) in SHELF.iter().enumerate() {
            assert!(SHELF[..i].iter().all(|o| o.name != m.name), "{}", m.name);
        }
    }
    // Writes what the instruments sound like, for looking at and listening to.
    #[test]
    #[ignore = "Writes files"]
    fn samples() {
        let dir = std::path::PathBuf::from(std::env::var("SAMPLES").unwrap());
        // KITS=1: only the drums, with every force and turn.
        let kits = std::env::var_os("KITS").is_some();
        for (i, m) in SHELF.iter().enumerate().filter(|x| !kits || x.1.group == "Drums") {
            let t = std::time::Instant::now();
            let bank = build(i, &|_| {});
            let size: usize = bank.zones.iter().map(|z| z.1.frames.len() * 8).sum();
            println!("SIZE {:18} {:5.2} s {:4} zones {:4} MB", m.name, t.elapsed().as_secs_f32(), bank.zones.len(), size >> 20);
            let mid = (m.keys.0 + m.keys.1) / 2;
            let drums = m.group == "Drums";
            let near = bank.zones.iter().map(|z| z.0.root).min_by_key(|r| r.abs_diff(mid)).unwrap();
            for (z, s) in &bank.zones {
                if kits || z.turn == 0 && z.vhi == 127 && (drums || z.root == near) {
                    let raw: Vec<u8> = s.frames.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
                    std::fs::write(dir.join(format!("{i:02}-{}-{}-{}{}.raw", m.name, z.root, z.file, if kits { format!("-{}-{}", z.vhi, z.turn) } else { "".into() })), raw).unwrap();
                }
            }
        }
    }
}
