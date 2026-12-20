use std::time::Instant;

/// One captured screen image: tightly packed BGRA, 4 bytes per pixel, no row padding.
#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    /// When the capture API handed us the image. Used for latency measurement.
    pub captured_at: Instant,
}

impl Frame {
    pub fn new(width: u32, height: u32, bgra: Vec<u8>) -> Self {
        debug_assert_eq!(bgra.len(), width as usize * height as usize * 4);
        Frame {
            width,
            height,
            bgra,
            captured_at: Instant::now(),
        }
    }

    /// H.264 (4:2:0) needs even dimensions. Returns the frame cropped by at most one
    /// column and one row; a no-op for the usual even-sized screens.
    pub fn to_even(self) -> Frame {
        let (w, h) = (self.width & !1, self.height & !1);
        if w == self.width && h == self.height {
            return self;
        }
        let src_stride = self.width as usize * 4;
        let dst_stride = w as usize * 4;
        let mut out = Vec::with_capacity(dst_stride * h as usize);
        for row in 0..h as usize {
            out.extend_from_slice(&self.bgra[row * src_stride..row * src_stride + dst_stride]);
        }
        Frame {
            width: w,
            height: h,
            bgra: out,
            captured_at: self.captured_at,
        }
    }
}

/// Removes row padding from a captured buffer whose rows are `stride` bytes apart.
pub fn unpad(width: u32, height: u32, stride: usize, data: &[u8], out: &mut Vec<u8>) {
    let row = width as usize * 4;
    out.clear();
    if stride == row {
        out.extend_from_slice(&data[..row * height as usize]);
        return;
    }
    out.reserve(row * height as usize);
    for y in 0..height as usize {
        out.extend_from_slice(&data[y * stride..y * stride + row]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_odd_frames_to_even() {
        let f = Frame::new(3, 3, (0..36).collect()).to_even();
        assert_eq!((f.width, f.height), (2, 2));
        assert_eq!(
            f.bgra,
            vec![0, 1, 2, 3, 4, 5, 6, 7, 12, 13, 14, 15, 16, 17, 18, 19]
        );
    }

    #[test]
    fn unpads_rows() {
        let data = [1, 1, 1, 1, 9, 9, 2, 2, 2, 2, 9, 9];
        let mut out = Vec::new();
        unpad(1, 2, 6, &data, &mut out);
        assert_eq!(out, vec![1, 1, 1, 1, 2, 2, 2, 2]);
    }
}
