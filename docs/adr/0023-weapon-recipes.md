# ADR-0023 — Sample weapon tracks and synthesize finite cues

Accepted in 0.10.0-alpha. Extends [ADR-0017](0017-splitrail.md).

Rust owns the trigger, ammo and clock. The event export reports entry into
charging, including between frames. The frame export consumes a pending shot
once. Rendering, input repeats and audio completion never authorize a shot.

| Gameplay event | Motion | Sound recipe |
|---|---|---|
| Accepted primary shot | 0, 120 ms | 0, short falling pulse |
| Accepted charge start | 2, follows displayed charge | 1, rising tone |
| Early release, cancellation or reload | close rails | fade charge over 12 ms |
| Ready at 3000 ms | hold fully open | tone ends on its own |
| Full release and accepted shot | close rails, 1, 280 ms | fade charge, play 2 once |
| Empty or cooling | last shot still kicks, rails closed | last shot only |
| Refilled or rejected input | idle | silent |

## Author a track

Replace a row of `tracks` in `src/bolt.js` to assign a new track to that
target. For example, use `[0,0, 4,4, 12,12, 16,16]` for row 2 to spread
linearly. Pairs encode normalized time and displacement in sixteenths.
Use increasing times from 0 to 16. The sampler interpolates between keys
and holds the final value. Row 1 peaks at 64 for four times normal kick.
Elapsed milliseconds drive kick. The displayed charge drives shader groups
1–3 from [ADR-0022](0022-shared-profiles.md). Reduced motion retains rail
position as charge feedback and suppresses kick and animated sparks.
The same camera transform projects the display and the muzzle.

## Author a cue

Assign a new primary sound by replacing row 0 of `CUES` in `src/audio.rs`
with `(240, 900., 90., 3., 237., 0.22, 0.25)`. This sweeps a triangle
from 900 to 90 Hz over 240 ms with a 3 ms attack and 237 ms release.
Gain and seeded noise fraction are linear from 0 to 1. Zero noise gives
a pure triangle. Keep attack and release positive and duration within
1–3000 ms. Update duration assertions when changing lengths.

The first gesture generates three finite 16 kHz mono float buffers.
They occupy 238,080 bytes plus a shared 192,000-byte Wasm scratch array.
A finite rise needs no loop cleanup. Each playback gets a fresh source and
gain. Four sources may overlap including fades. A fifth cuts the oldest.
Mute, pause and focus loss fade active voices. Suspended contexts drop
cues and stop sources immediately so resuming cannot replay missed shots.

## Inspect the packed page

Run `npm test` and `npm run serve`. Open localhost port 8000 on desktop
and in landscape phone emulation. Click to lock the mouse or tap Resume.

1. Click left or release Normal Fire. Expect one kick, one pulse and 29 rounds.
2. Hold right or select High Power and hold Fire. Release early, then try
   sliding onto Cancel on touch. The rise stops without spending ammo.
3. Hold through READY for another second. The rails stay open in silence.
   Release for one long discharge and 19 rounds.
4. Pause mid-charge and resume. Repeat with focus loss. Expect no delayed
   shot or tone. Toggle Mute sound with Space in the pause menu and repeat.
5. Spend the remaining rounds with Normal. Extra presses during COOL
   produce no cue. After three seconds the counter returns to 30.
6. Repeat with reduced motion and with Web Audio disabled. Check the
   ammo display stays attached and bolts still originate at the muzzle.
