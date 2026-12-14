//! Click-through props. The source is one Shell icon, never the desktop.
use super::super::paint::{rect, Paint};
use super::*;

const INK: u32 = 0x372940;

pub(super) unsafe fn climbing(dc: HDC, height: i32, length: i32, rope: bool, sway: i32) {
    let p = Paint::new(dc);
    let bottom = height + 12;
    let y = bottom - length;
    let block = |x, y, w, h, c| p.fill(rect(x, y, w, h), c);
    if rope {
        for k in 0..=length / 3 {
            let x = 28 + sway * (3 * k) / height;
            block(x - 4, y + 3 * k, 9, 5, INK);
            block(
                x - 2,
                y + 3 * k,
                5,
                3,
                if k % 3 == 0 { 0xb25635 } else { 0xffcb69 },
            );
            block(x - 2, y + 3 * k, 2, 2, 0xffeb9a);
        }
        // Hook, silver edge and a red knot.
        block(15, y - 9, 18, 7, INK);
        block(14, y - 6, 7, 10, INK);
        block(24, y - 6, 9, 13, INK);
        block(17, y - 7, 13, 3, 0x91afc9);
        block(16, y - 5, 3, 6, 0xe4f6ff);
        block(26, y - 5, 4, 10, 0xd5f3ff);
        block(21, y + 2, 15, 8, INK);
        block(23, y + 3, 11, 4, 0xed5640);
        block(24, y + 3, 4, 2, 0xffbc64);
    } else {
        for rung in (y + 9..bottom - 3).step_by(16) {
            block(9, rung, 38, 8, INK);
            block(10, rung + 2, 36, 4, 0xc0783c);
            block(10, rung + 2, 36, 2, 0xffdd85);
        }
        for x in [7, 40] {
            block(x, y - 2, 9, length + 6, INK);
            block(x + 2, y, 5, length + 2, 0xc88244);
            block(x + 2, y, 2, length, 0xffcc77);
            for tip in [y, bottom - 6] {
                block(x - 1, tip, 11, 6, INK);
                block(x + 1, tip + 1, 7, 3, 0xef5a37);
            }
            for rung in (y + 11..bottom - 2).step_by(16) {
                block(x + 3, rung, 3, 3, 0x7e472b);
            }
        }
    }
}

pub(super) fn ball(src: &[u8], round: f64, angle: f64, squash: f64, opacity: f64) -> Vec<u8> {
    use desktop_icons::SIDE;
    let mut out = vec![0u8; 48 * 48 * 4];
    let (sin, cos) = angle.sin_cos();
    for j in 0..48 {
        for i in 0..48 {
            let x = (i as f64 - 23.5) * squash;
            let y = (j as f64 - 23.5) / squash;
            let r = x * x + y * y;
            let max = x.abs().max(y.abs());
            if max > 16. || r > 512. - round * 256. {
                continue;
            }
            let u = (16. + x * cos + y * sin).clamp(0., 31.) as i32;
            let v = (16. + y * cos - x * sin).clamp(0., 31.) as i32;
            let k = ((v * SIDE + u) * 4) as usize;
            let pix = &src[k..k + 4];
            let mut color = [0u8; 4];
            // Fill the transparent parts of the icon with a round shell.
            let alpha = pix[3] as f64;
            let shell = (255. - alpha) * round;
            let bg = if y > 7. {
                [180., 135., 78.]
            } else {
                [222., 230., 255.]
            };
            for channel in 0..3 {
                let base = pix[channel] as f64 + bg[channel] * shell / 255.;
                let shade = if r > 192. || y > 9. { 0.66 } else { 1. };
                color[channel] = (base * (1. + (shade - 1.) * round)) as u8;
            }
            color[3] = (alpha + shell) as u8;
            if round > 0.94 {
                if r >= 200. {
                    color = [64, 41, 55, 255];
                } else if (x + 6.).powi(2) + (y + 7.).powi(2) < 8. {
                    color = [240, 255, 255, 255];
                }
            }
            let index = (j * 48 + i) * 4;
            for (p, value) in out[index..index + 4].iter_mut().zip(color) {
                *p = (value as f64 * opacity) as u8;
            }
        }
    }
    out
}

pub(super) fn sparkle(pixels: &mut [u8], t: f64) {
    for (x, y) in [(6, 10), (41, 7), (42, 36)] {
        let size = 2 + ((t * 15. + x as f64).sin() + 1.) as i32;
        for d in -size..=size {
            for i in [(y + d) * 48 + x, y * 48 + x + d] {
                let offset = i as usize * 4;
                let color = if d.abs() >= size {
                    [52, 167, 255, 255]
                } else {
                    [172, 254, 255, 255]
                };
                pixels[offset..offset + 4].copy_from_slice(&color);
            }
        }
    }
}
