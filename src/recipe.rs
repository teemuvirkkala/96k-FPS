// Wall boxes in centimetres. The low nibble selects one material for all faces.
const BOX: u8 = 0x10;
const END: u8 = 0;
const WIDTH: usize = 6;
const VERTICES: usize = 6 * 6;

pub(super) struct Recipe(&'static [u8]);

#[rustfmt::skip]
pub(super) const FRAME: Recipe = Recipe::new(&[
    // material, depth, bottom Y, signed center Z, height, half-width
    BOX | 2,  4, 135,           0, 62, 42, // plate
    BOX | 2, 18, 132,           0,  8, 48, // lower rail
    BOX | 2, 18, 192,           0,  8, 48, // upper rail
    BOX | 2, 15, 138, -42i8 as u8, 56,  4, // posts
    BOX | 2, 15, 138,          42, 56,  4,
    END,
]);

impl Recipe {
    // Validate the entire static stream at compile time, before any emission.
    const fn new(bytes: &'static [u8]) -> Self {
        let mut i = 0;
        while i < bytes.len() && bytes[i] != END {
            assert!(bytes.len() - i >= WIDTH);
            let op = bytes[i];
            assert!(op & 0xf0 == BOX);
            let mat = op & 15;
            assert!((mat as usize) < crate::NMAT && mat != 6);
            assert!(bytes[i + 1] > 0 && bytes[i + 4] > 0 && bytes[i + 5] > 0);
            i += WIDTH;
        }
        assert!(i + 1 == bytes.len());
        Self(bytes)
    }

    pub(super) fn emit(&self, available: usize, mut part: impl FnMut(f32, f32, f32, f32, f32, i32)) {
        // No SOLID, REST or chamfer: exactly 36 vertices and no collision storage.
        assert!(self.0.len() / WIDTH <= available / VERTICES);
        for b in self.0.chunks_exact(WIDTH) {
            part(
                b[1] as f32 / 100.,
                b[2] as f32 / 100.,
                b[3] as i8 as f32 / 100.,
                b[4] as f32 / 100.,
                b[5] as f32 / 100.,
                (b[0] & 15) as i32,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_width_in_data_only() {
        let decode = |bytes| {
            let mut boxes = Vec::new();
            Recipe::new(bytes).emit(36, |d, y, z, h, w, m| boxes.push((d, y, z, h, w, m)));
            boxes
        };
        let post = decode(&[0x12, 15, 138, 214, 56, 4, 0]);
        assert_eq!(post, [(0.15, 1.38, -0.42, 0.56, 0.04, 2)]);
        let wider = decode(&[0x12, 15, 138, 214, 56, 6, 0]);
        assert_eq!(wider, [(0.15, 1.38, -0.42, 0.56, 0.06, 2)]);
    }

    #[test]
    fn reject_before_first_box() {
        fn reject(bytes: &'static [u8], capacity: usize) {
            let mut emitted = false;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Recipe::new(bytes).emit(capacity, |_, _, _, _, _, _| emitted = true);
            }));
            assert!(result.is_err() && !emitted);
        }
        for end in 0..FRAME.0.len() {
            reject(&FRAME.0[..end], 180);
        }
        reject(&[END, END], 180);
        reject(&[0x22, 1, 0, 0, 1, 1, END], 36); // unknown primitive
        reject(&[0x16, 1, 0, 0, 1, 1, END], 36); // unused layer
        reject(&[0x1a, 1, 0, 0, 1, 1, END], 36); // past last layer
        reject(&[BOX, 0, 0, 0, 1, 1, END], 36);
        reject(&[BOX, 1, 0, 0, 0, 1, END], 36);
        reject(&[BOX, 1, 0, 0, 1, 0, END], 36);
        reject(FRAME.0, 179);
        let mut count = 0;
        FRAME.emit(180, |_, _, _, _, _, _| count += 1);
        assert_eq!(count, 5);
    }
}
