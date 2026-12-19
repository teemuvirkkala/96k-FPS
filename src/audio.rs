// Mono at 16 kHz. Duration (ms), start/end Hz, attack/release ms, gain, noise mix.
const CUES: [(usize, f32, f32, f32, f32, f32, f32); 3] = [
    (180, 780., 65., 2., 178., 0.29, 0.38),
    (3000, 100., 640., 2400., 80., 0.13, 0.),
    (540, 420., 36., 4., 536., 0.33, 0.52),
];

static mut PCM: [f32; 48000] = [0.; 48000];

#[unsafe(no_mangle)]
pub extern "C" fn cue_len(id: usize) -> usize {
    CUES[id].0 * 16
}

#[unsafe(no_mangle)]
pub extern "C" fn synth(id: usize) -> *const f32 {
    let (_, low, end, attack, release, gain, noise) = CUES[id];
    let last = cue_len(id) - 1;
    let mut phase = 0.;
    let mut seed = 1u32;
    // SAFETY: single-threaded, copied out before the next export call.
    let out = unsafe { &mut *(&raw mut PCM) };
    for (i, sample) in out[..=last].iter_mut().enumerate() {
        let t = i as f32 / last as f32;
        phase += (low + (end - low) * t) / 16000.;
        phase -= crate::floorf(phase);
        let tone = 1. - (phase * 4. - 2.).abs();
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let hiss = seed as i32 as f32 / 2147483648.;
        let envelope = (i as f32 / attack).min((last - i) as f32 / release).min(16.) / 16.;
        *sample = gain * envelope * (tone + noise * (hiss - tone));
    }
    out.as_ptr()
}
