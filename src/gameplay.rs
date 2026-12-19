use crate::*;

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
