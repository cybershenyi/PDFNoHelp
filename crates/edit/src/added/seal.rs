//! Shared geometry for the editor overlay and the PDF image transform.
#[derive(Clone, Copy, Debug)]
pub struct SealGeometry {
    pub size: [f64; 2],
    pub bounds: [f64; 2],
    pub matrix: [f64; 6],
}

impl SealGeometry {
    /// Size is the long edge before rotation. The PDF box uses a bottom-left origin.
    pub fn new([width, height]: [usize; 2], long_edge: f64, clockwise: f64) -> Self {
        let scale = long_edge / width.max(height).max(1) as f64;
        let (w, h) = (width.max(1) as f64 * scale, height.max(1) as f64 * scale);
        let (sin, cos) = (-clockwise).to_radians().sin_cos();
        let x = w * cos.abs() + h * sin.abs();
        let y = w * sin.abs() + h * cos.abs();
        let (a, b, c, d) = (w * cos / x, w * sin / y, -h * sin / x, h * cos / y);
        Self {
            size: [w, h],
            bounds: [x, y],
            matrix: [a, b, c, d, (1. - a - c) / 2., (1. - b - d) / 2.],
        }
    }
}

#[test]
fn rotated_seal_fits_without_stretching() {
    for pixels in [[266, 204], [204, 266], [100, 100]] {
        for angle in [0., -15., 45., 90., 123., 180.] {
            let g = SealGeometry::new(pixels, 42., angle);
            let [x, y] = g.bounds;
            let [a, b, c, d, e, f] = g.matrix;
            let w = (a * x).hypot(b * y);
            let h = (c * x).hypot(d * y);
            assert!((w.max(h) - 42.).abs() < 1e-9);
            assert!((w / h - pixels[0] as f64 / pixels[1] as f64).abs() < 1e-9);
            assert!((a * c * x * x + b * d * y * y).abs() < 1e-9);
            for (u, v, offset) in [(a, c, e), (b, d, f)] {
                assert!((u.abs() + v.abs() - 1.).abs() < 1e-9);
                assert!((offset + (u + v) / 2. - 0.5).abs() < 1e-9);
            }
        }
    }
}
