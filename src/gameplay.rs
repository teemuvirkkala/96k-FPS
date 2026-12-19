use crate::*;
/// Weapon timing is independent of rendering and receives every input edge
/// with its browser timestamp, so a complete tap between frames is retained.
pub struct Weapon {
    firing: bool,
    charging: bool,
    charge_start: f32,
    pending: bool,
    pending_power: f32,
    next: f32,
}

impl Weapon {
    pub const fn new() -> Self {
        Self {
            firing: false,
            charging: false,
            charge_start: 0.,
            pending: false,
            pending_power: 0.,
            next: 0.,
        }
    }

    fn energy(elapsed: f32) -> f32 {
        (elapsed / 1000.).clamp(0., 1.)
    }

    pub fn event(&mut self, kind: u32, at: f32) {
        if kind & 8 != 0 {
            *self = Self::new();
        } else if kind & 1 != 0 {
            if kind & 2 != 0 {
                self.charging = true;
                self.charge_start = at;
            } else {
                self.firing = true;
                if !self.charging && !self.pending {
                    self.pending = true;
                    self.pending_power = 0.;
                }
            }
        } else if kind & 2 != 0 {
            if self.charging {
                if kind & 4 == 0 {
                    self.pending_power = Self::energy(at - self.charge_start);
                    self.pending = true;
                }
                self.charging = false;
            }
        } else {
            self.firing = false;
        }
    }

    // Bits: shot, last shot power (0..1000), current charge (0..1000).
    pub fn update(&mut self, now: f32) -> u32 {
        let shot = self.pending || (self.firing && !self.charging && now >= self.next);
        let power = if shot && self.pending { self.pending_power } else { 0. };
        if shot {
            self.pending = false;
            self.next = now + 160.;
        }
        let charge = if self.charging {
            Self::energy(now - self.charge_start)
        } else {
            0.
        };
        (shot as u32) << 21
            | ((power.clamp(0., 1.) * 1000.) as u32) << 11
            | (charge * 1000.) as u32
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn weapon_event(kind: u32, at: f32) {
    // SAFETY: the single-threaded wasm instance serializes JS event calls.
    unsafe { (&mut *(&raw mut WEAPON)).event(kind, at) }
}

#[unsafe(no_mangle)]
pub extern "C" fn weapon_update(now: f32) -> u32 {
    // SAFETY: the single-threaded wasm instance serializes JS frame calls.
    unsafe { (&mut *(&raw mut WEAPON)).update(now) }
}

impl Player {
    pub(super) fn under_door(&self) -> bool {
        self.pos[1] > DOOR_BACK - PLAYER_RADIUS && self.pos[1] < DOOR_FRONT + PLAYER_RADIUS
    }

    pub(super) fn in_reach(&self) -> bool {
        ab(self.pos[0]) < 1.9 && ab(self.pos[1] + 12.2) < 2.5 && !self.under_door()
    }

    // Resolve one axis at a time against the room and expanded rectangles.
    pub(super) fn move_axis(
        &mut self,
        solids: &[[f32; 4]],
        axis: usize,
        d: f32,
        low: f32,
        high: f32,
    ) {
        const R: f32 = PLAYER_RADIUS;
        self.pos[axis] = mx(low + R, mn(high - R, self.pos[axis] + d));
        for s in solids {
            let [x, z] = self.pos;
            if x > s[0] - R && x < s[2] + R && z > s[1] - R && z < s[3] + R {
                self.pos[axis] = if d > 0. { s[axis] - R } else { s[axis + 2] + R };
            }
        }
    }
}

impl Door {
    pub(super) fn interact(&mut self, player: &Player) {
        if player.in_reach() {
            self.opening = !self.opening;
        }
    }

    pub(super) fn advance(&mut self, player: &Player, dt: f32) {
        if player.under_door() {
            self.opening = true;
        }
        self.lift = sat(self.lift + if self.opening { dt * 1.5 } else { -dt * 1.5 });
    }

    pub(super) fn destroy_cargo(&mut self, mask: u32) {
        self.destroyed |= mask;
    }
}

impl FrameOutput {
    pub(super) fn row(&mut self, r: usize, x: f32, y: f32, z: f32, w: f32) {
        self.values[FRAME_VIEW_START + r] = x;
        self.values[FRAME_VIEW_START + FRAME_ROW_STRIDE + r] = y;
        self.values[FRAME_VIEW_START + 2 * FRAME_ROW_STRIDE + r] = z;
        self.values[FRAME_VIEW_START + 3 * FRAME_ROW_STRIDE + r] = w;
    }
}
