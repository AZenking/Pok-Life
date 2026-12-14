#[cfg(any(windows, test))]
pub(crate) mod bath;
#[cfg(any(windows, test))]
pub(crate) mod props;

use std::{collections::BTreeMap, fs, io, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Pose {
    Idle,
    Walk,
    Sleep,
    Eat,
    Wake,
    Hop,
    Run,
    Groom,
}

impl Pose {
    pub const ALL: [Self; 8] = [
        Self::Idle,
        Self::Walk,
        Self::Sleep,
        Self::Eat,
        Self::Wake,
        Self::Hop,
        Self::Run,
        Self::Groom,
    ];
    pub fn file(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Walk => "walk",
            Self::Sleep => "sleep",
            Self::Eat => "eat",
            Self::Wake => "wake",
            Self::Hop => "hop",
            Self::Run => "run",
            Self::Groom => "groom",
        }
    }
}

pub(crate) struct Frame {
    pub width: i32,
    pub height: i32,
    pub anchor: (i32, i32),
    pub millis: u32,
    pub pixels: Vec<u8>,
    #[cfg(any(windows, test))]
    pub(crate) visible_bounds: (i32, i32, i32, i32),
}

impl Frame {
    fn new(width: i32, height: i32, anchor: (i32, i32), millis: u32, pixels: Vec<u8>) -> Self {
        #[cfg(any(windows, test))]
        let visible_bounds = {
            let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
            for (i, pixel) in pixels.chunks_exact(4).enumerate() {
                if pixel[3] != 0 {
                    let (x, y) = (i as i32 % width, i as i32 / width);
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x + 1);
                    bottom = bottom.max(y + 1);
                }
            }
            if right == 0 {
                (0, 0, 0, 0)
            } else {
                (left, top, right, bottom)
            }
        };
        Self {
            width,
            height,
            anchor,
            millis,
            pixels,
            #[cfg(any(windows, test))]
            visible_bounds,
        }
    }

    #[cfg(any(windows, test))]
    pub fn position(
        &self,
        foot: (i32, i32),
        scale: i32,
        bounds: (i32, i32, i32, i32),
    ) -> (i32, i32) {
        let (left, top, right, bottom) = self.visible_bounds;
        // Transparent padding may extend outside the work area without moving the foot.
        let clamp = |target: i32, edge_start: i32, edge_end: i32, min: i32, max: i32| {
            let lower = edge_start - min * scale;
            let upper = edge_end - max * scale;
            i32::clamp(target, lower, upper.max(lower))
        };
        (
            clamp(
                foot.0 - self.anchor.0 * scale,
                bounds.0,
                bounds.2,
                left,
                right,
            ),
            clamp(
                foot.1 - self.anchor.1 * scale,
                bounds.1,
                bounds.3,
                top,
                bottom,
            ),
        )
    }

    #[cfg(any(windows, test))]
    pub fn resize_pixel(&self, percent: i32) -> Frame {
        let scaled = |v: i32| (v * percent + 50) / 100;
        let (w, h) = (scaled(self.width).max(1), scaled(self.height).max(1));
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let row = (2 * y + 1) * self.height / (2 * h);
            for x in 0..w {
                let col = (2 * x + 1) * self.width / (2 * w);
                let offset = ((row * self.width + col) * 4) as usize;
                pixels.extend_from_slice(&self.pixels[offset..offset + 4]);
            }
        }
        Self::new(
            w,
            h,
            (
                scaled(self.anchor.0).min(w - 1),
                scaled(self.anchor.1).min(h),
            ),
            self.millis,
            pixels,
        )
    }

    #[cfg(any(windows, test))]
    pub fn resize_hd(&self, percent: i32) -> Frame {
        let resized = |v: i32| ((v * percent + 50) / 100).max(1);
        let (width, height) = (resized(self.width), resized(self.height));
        let axis = |len: i32, out: i32| {
            (0..out)
                .map(|i| {
                    let t = (((2 * i + 1) * len * 128 / out) - 128).clamp(0, (len - 1) * 256);
                    (
                        (t >> 8) as usize,
                        ((t >> 8) + 1).min(len - 1) as usize,
                        (t & 255) as u32,
                    )
                })
                .collect::<Vec<_>>()
        };
        let xs = axis(self.width, width);
        let mut buf = Vec::with_capacity((width * height * 4) as usize);
        // Bilinear filtering in premultiplied BGRA keeps transparent edges clean.
        for (a, b, wy) in axis(self.height, height) {
            for &(l, r, wx) in &xs {
                for ch in 0..4 {
                    let row = |y: usize| {
                        let base = y * self.width as usize * 4 + ch;
                        u32::from(self.pixels[base + 4 * l]) * (256 - wx)
                            + u32::from(self.pixels[base + 4 * r]) * wx
                    };
                    buf.push(((row(a) * (256 - wy) + row(b) * wy + 32768) >> 16) as u8);
                }
            }
        }
        Self::new(
            width,
            height,
            (
                ((self.anchor.0 * percent + 50) / 100).min(width - 1),
                (self.anchor.1 * percent + 50) / 100,
            ),
            self.millis,
            buf,
        )
    }

    pub fn draw(&self, scale: i32, lit: bool) -> Vec<u8> {
        if scale == 1 && !lit {
            return self.pixels.clone();
        }
        let width = self.width as usize * 4;
        let mut pixels = Vec::with_capacity(self.pixels.len() * scale as usize * scale as usize);
        for line in self.pixels.chunks_exact(width) {
            let row_start = pixels.len();
            for pixel in line.chunks_exact(4) {
                for _ in 0..scale {
                    pixels.extend_from_slice(pixel);
                }
            }
            let row_end = pixels.len();
            for _ in 1..scale {
                pixels.extend_from_within(row_start..row_end);
            }
        }
        if lit {
            highlight(&mut pixels);
        }
        pixels
    }
}

struct Clip {
    directions: usize,
    count: usize,
    frames: Vec<Frame>,
}

/// Reads and validates the 20-byte header of a PLF2 (raw) or PLF3 (run-length) clip.
/// Returns width, height, frames per direction, directions and whether pixels are packed.
fn header(data: &[u8]) -> io::Result<(u32, u32, u32, u32, bool)> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid PLF animation header");
    let packed = match data.get(..4) {
        Some(b"PLF2") => false,
        Some(b"PLF3") => true,
        _ => return Err(invalid()),
    };
    if data.len() < 20 {
        return Err(invalid());
    }
    let read = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
    let (width, height, count, directions) = (read(4), read(8), read(12), read(16));
    if !(1..=128).contains(&width)
        || !(1..=128).contains(&height)
        || !matches!(directions, 1 | 2 | 8)
        || !(1..=if directions == 2 { 96 } else { 32 }).contains(&count)
    {
        return Err(invalid());
    }
    Ok((width, height, count, directions, packed))
}

/// PLF3 pixel runs: a little-endian u16 whose top bit marks literal pixels that follow;
/// otherwise it is a run of fully transparent pixels. The low 15 bits are the pixel count.
fn unpack(body: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(size);
    let mut i = 0;
    while i < body.len() {
        let run = usize::from(u16::from_le_bytes([*body.get(i)?, *body.get(i + 1)?]));
        i += 2;
        let n = (run & 0x7fff) * 4;
        if n == 0 || out.len() + n > size {
            return None;
        }
        if run & 0x8000 != 0 {
            out.extend_from_slice(body.get(i..i + n)?);
            i += n;
        } else {
            out.resize(out.len() + n, 0);
        }
    }
    (out.len() == size).then_some(out)
}

impl Clip {
    fn parse(data: &[u8]) -> io::Result<Self> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid PLF animation");
        let (width, height, count, directions, packed) = header(data)?;
        let read = |i: usize| {
            data.get(i..i + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .ok_or_else(invalid)
        };
        let size = (width * height * 4) as usize;
        let total = (count * directions) as usize;
        if !packed && data.len() != 20 + (size + 12) * total {
            return Err(invalid());
        }
        let mut frames = Vec::with_capacity(total);
        let mut at = 20;
        for _ in 0..total {
            let (millis, x, y) = (read(at)?, read(at + 4)?, read(at + 8)?);
            at += 12;
            let pixels = if packed {
                let len = read(at)? as usize;
                at += 4;
                let body = data.get(at..at + len).ok_or_else(invalid)?;
                at += len;
                unpack(body, size).ok_or_else(invalid)?
            } else {
                at += size;
                data[at - size..at].to_vec()
            };
            if !(1..=60_000).contains(&millis)
                || x >= width
                || y > height
                || pixels
                    .chunks_exact(4)
                    .any(|p| p[..3].iter().any(|c| *c > p[3]))
            {
                return Err(invalid());
            }
            frames.push(Frame::new(
                width as i32,
                height as i32,
                (x as i32, y as i32),
                millis,
                pixels,
            ));
        }
        if at != data.len() {
            return Err(invalid());
        }
        Ok(Self {
            directions: directions as usize,
            count: count as usize,
            frames,
        })
    }
}

pub(crate) struct AnimationSet {
    clips: BTreeMap<Pose, Clip>,
    pixel_art: bool,
}

const MAX_CLIP: u64 = 17 * 1024 * 1024;

impl AnimationSet {
    /// Cheap startup validation: required clips exist and their headers are sane.
    /// Pixel data is only decoded when a pet actually uses the species.
    pub fn check(root: &Path) -> io::Result<()> {
        use std::io::Read;
        for pose in Pose::ALL {
            let path = root.join(format!("{}.plf", pose.file()));
            let result = (|| {
                let mut file = fs::File::open(&path)?;
                let len = file.metadata()?.len();
                let mut head = [0u8; 20];
                file.read_exact(&mut head)?;
                let (w, h, count, directions, packed) = header(&head)?;
                let raw = 20 + (u64::from(w * h * 4) + 12) * u64::from(count * directions);
                if len > MAX_CLIP || !packed && len != raw {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "animation size mismatch",
                    ));
                }
                Ok(())
            })();
            match result {
                Err(e)
                    if e.kind() == io::ErrorKind::NotFound
                        && matches!(pose, Pose::Wake | Pose::Hop | Pose::Run | Pose::Groom) => {}
                Err(e) => return Err(io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
                Ok(()) => {}
            }
        }
        Ok(())
    }

    /// A saved preference can outlive one of the two optional animation sets.
    #[cfg(any(windows, test))]
    pub fn load_hd(root: &Path, prefer_pixel: bool) -> io::Result<Self> {
        let pixel = root.join("pixel");
        let (first, second) = if prefer_pixel {
            (pixel.as_path(), root)
        } else {
            (root, pixel.as_path())
        };
        Self::load(first).or_else(|_| Self::load(second))
    }

    /// Load the supplied portrait or the first forward-facing idle frame.
    pub fn portrait(root: &Path) -> io::Result<Frame> {
        let card = root.join("card.plf");
        let path = if card.is_file() {
            card
        } else if !root.join("idle.plf").is_file() && root.join("pixel/idle.plf").is_file() {
            root.join("pixel/idle.plf")
        } else {
            root.join("idle.plf")
        };
        if fs::metadata(&path)?.len() > MAX_CLIP {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "animation exceeds 17 MiB",
            ));
        }
        let mut bytes = fs::read(&path)?;
        // An HD idle loop contains 80 frames, only the first belongs on a card.
        let (w, h, _, _, packed) = header(&bytes)?;
        if !packed {
            bytes.truncate(32 + (w * h * 4) as usize);
            bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
            bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
        }
        let mut clip = Clip::parse(&bytes)?;
        Ok(clip.frames.swap_remove(0))
    }

    pub fn load(root: &Path) -> io::Result<Self> {
        let mut clips = BTreeMap::new();
        for pose in Pose::ALL {
            let path = root.join(format!("{}.plf", pose.file()));
            let clip = (|| {
                if fs::metadata(&path)?.len() > MAX_CLIP {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "animation exceeds 17 MiB",
                    ));
                }
                Clip::parse(&fs::read(&path)?)
            })();
            match clip {
                Ok(clip) => {
                    clips.insert(pose, clip);
                }
                Err(e)
                    if e.kind() == io::ErrorKind::NotFound
                        && matches!(pose, Pose::Wake | Pose::Hop | Pose::Run | Pose::Groom) => {}
                Err(e) => return Err(io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
            }
        }
        Ok(Self {
            clips,
            pixel_art: root.ends_with("pixel"),
        })
    }

    #[cfg(any(windows, test))]
    pub fn companion(n: u16) -> Self {
        // Original placeholders carry an elemental motif until a local pack is installed.
        let (dark, light, emblem, crown) = match n {
            1..=3 => (
                0x166951u32,
                0x58c994u32,
                0xc8ef6au32,
                [".......GG..", "....GGGyg..", "...GygyG...", "....GGG...."],
            ),
            4..=6 => (
                0x9f3831,
                0xff8653,
                0xffda50,
                [".....G.....", "....GgG....", "...GgygG...", "....GyG...."],
            ),
            7..=9 => (
                0x255691,
                0x57bef1,
                0xb8fffa,
                [".....G.....", "....GyG....", "...GyggG...", "....GGG...."],
            ),
            10..=12 => (
                0x566929,
                0xbadc5d,
                0xffdc75,
                ["...G...G...", "...y...y...", "....G.G....", "....GGG...."],
            ),
            16..=18 => (
                0x9b5c42,
                0xe6b779,
                0xffea8e,
                ["...........", "....GGG....", "...GyyyG...", "....GGG...."],
            ),
            _ => (
                0x734088,
                0xc599e4,
                0xffb8cf,
                ["...........", "...G...G...", "..GyG.GyG..", "...GGGGG..."],
            ),
        };
        let mut art = Self::original(false);
        for (&pose, clip) in &mut art.clips {
            for frame in &mut clip.frames {
                for (i, px) in frame.pixels.chunks_exact_mut(4).enumerate() {
                    let color = if pose != Pose::Sleep && i < 44 {
                        match crown[i / 11].as_bytes()[i % 11] {
                            b'G' => dark,
                            b'g' => light,
                            b'y' => emblem,
                            _ => {
                                px.fill(0);
                                continue;
                            }
                        }
                    } else {
                        match px[0] {
                            60 | 94 => dark,
                            137 => light,
                            174 => 0xfffae5,
                            _ => continue,
                        }
                    };
                    px.copy_from_slice(&(color | 0xff000000).to_le_bytes());
                }
                *frame = Frame::new(
                    frame.width,
                    frame.height,
                    frame.anchor,
                    frame.millis,
                    std::mem::take(&mut frame.pixels),
                );
            }
        }
        art
    }

    #[cfg(any(windows, test))]
    pub fn original(bloom: bool) -> Self {
        let mut clips = BTreeMap::new();
        for pose in Pose::ALL {
            let mut frames = Vec::new();
            for index in 0..2 {
                let rows = if pose == Pose::Sleep {
                    NAP
                } else if bloom {
                    BLOOM
                } else {
                    SPROUT
                };
                let mut pixels = Vec::new();
                for (y, row) in rows.iter().enumerate() {
                    for (x, dot) in row.bytes().enumerate() {
                        let color = match dot {
                            b'G' => [60, 110, 43, 255],
                            b'g' => [137, 196, 89, 255],
                            b'y' => [108, 226, 255, 255],
                            b'p' => [158, 119, 248, 255],
                            b'.' if index == 1
                                && y == 9
                                && (x == 2 || x == 8)
                                && pose == Pose::Walk =>
                            {
                                [94, 154, 63, 255]
                            }
                            b'#' if index == 1 && pose == Pose::Idle => [137, 196, 89, 255],
                            b'#' => [34, 52, 27, 255],
                            b'w' => [174, 245, 221, 255],
                            _ => [0; 4],
                        };
                        pixels.extend_from_slice(&color);
                    }
                }
                frames.push(Frame::new(
                    11,
                    11,
                    (5, 10),
                    if pose == Pose::Walk {
                        155
                    } else if index == 0 {
                        920
                    } else {
                        180
                    },
                    pixels,
                ));
            }
            clips.insert(
                pose,
                Clip {
                    directions: 1,
                    count: 2,
                    frames,
                },
            );
        }
        Self {
            clips,
            pixel_art: false,
        }
    }

    pub fn pixel_art(&self) -> bool {
        self.pixel_art
    }

    pub fn has(&self, pose: Pose) -> bool {
        self.clips.contains_key(&pose)
    }
    fn clip(&self, pose: Pose) -> &Clip {
        self.clips.get(&pose).unwrap_or_else(|| {
            &self.clips[&match pose {
                Pose::Run => Pose::Walk,
                Pose::Groom => Pose::Eat,
                _ => Pose::Idle,
            }]
        })
    }

    pub fn frame(&self, pose: Pose, direction: usize, index: usize) -> &Frame {
        let clip = self.clip(pose);
        // The two-view HD clips store their original left-facing angle and its mirror.
        let view = if clip.directions == 2 {
            usize::from(matches!(direction % 8, 1..=3))
        } else {
            direction % clip.directions
        };
        &clip.frames[view * clip.count + index % clip.count]
    }

    pub fn count(&self, pose: Pose) -> (usize, usize) {
        let clip = self.clip(pose);
        (clip.count, clip.directions)
    }
}

#[cfg(any(windows, test))]
const SPROUT: [&str; 11] = [
    "...........",
    "...G...G...",
    "..GgG.GgG..",
    "....GgG....",
    "...ggggg...",
    "..ggggggg..",
    "..g#ggg#g..",
    "..gggwggg..",
    "...ggggg...",
    "...G...G...",
    "...........",
];
#[cfg(any(windows, test))]
const BLOOM: [&str; 11] = [
    ".....p.....",
    "...ppppp...",
    "..ppyyypp..",
    "...ppppp...",
    ".....G.....",
    "...ggggg...",
    "..g#ggg#g..",
    "..gggwggg..",
    "...ggggg...",
    "...G...G...",
    "...........",
];
#[cfg(any(windows, test))]
const NAP: [&str; 11] = [
    "...........",
    "...........",
    "...........",
    "...........",
    "....G......",
    "...GgG.....",
    "..gggggg...",
    ".gggggggg..",
    ".gg#gg#gg..",
    "..GGggGG...",
    "...........",
];

#[cfg(any(windows, test))]
pub(crate) struct Frames {
    pub width: i32,
    pub height: i32,
    pub bytes: Vec<u8>,
}
#[cfg(any(windows, test))]
impl Frames {
    pub fn parse(data: &[u8]) -> io::Result<Self> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid PLF1 sprite");
        if data.len() < 16 || &data[..4] != b"PLF1" {
            return Err(invalid());
        }
        let field = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
        let (w, h, n) = (field(4), field(8), field(12));
        if !(1..=512).contains(&w) || !(1..=512).contains(&h) || !(1..=32).contains(&n) {
            return Err(invalid());
        }
        if data.len() != 16 + (w * h * 4 * n) as usize {
            return Err(invalid());
        }
        Ok(Self {
            width: w as i32,
            height: h as i32,
            bytes: data[16..].to_vec(),
        })
    }
    pub fn frame_bytes(&self) -> usize {
        (self.width * self.height * 4) as usize
    }
}

// Blend toward premultiplied white. Keeping alpha preserves the window's hit area.
pub(crate) fn highlight(frame: &mut [u8]) {
    for pixel in frame.chunks_exact_mut(4) {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) + alpha) / 2) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<u8> {
        let mut b = b"PLF1".to_vec();
        for v in [1u32, 2, 2] {
            b.extend(v.to_le_bytes());
        }
        b.extend([0u8; 16]);
        b
    }
    #[test]
    fn decodes_exact_frames() {
        let f = Frames::parse(&sample()).unwrap();
        assert_eq!(f.bytes.len() / f.frame_bytes(), 2);
    }
    #[test]
    fn rejects_truncation() {
        let mut b = sample();
        b.pop();
        assert!(Frames::parse(&b).is_err());
    }
    #[test]
    fn packed_clips_match_raw_clips_and_reject_bad_runs() {
        // 3x1 frame: transparent, opaque red, transparent.
        let pixels = [0u8, 0, 0, 0, 0, 0, 255, 255, 0, 0, 0, 0];
        let mut raw = b"PLF2".to_vec();
        for v in [3u32, 1, 1, 1, 100, 1, 1] {
            raw.extend(v.to_le_bytes());
        }
        raw.extend(pixels);
        let mut packed = b"PLF3".to_vec();
        for v in [3u32, 1, 1, 1, 100, 1, 1] {
            packed.extend(v.to_le_bytes());
        }
        let runs = [1u8, 0, 1, 0x80, 0, 0, 255, 255, 1, 0];
        packed.extend((runs.len() as u32).to_le_bytes());
        packed.extend(runs);
        let (a, b) = (Clip::parse(&raw).unwrap(), Clip::parse(&packed).unwrap());
        assert_eq!(a.frames[0].pixels, b.frames[0].pixels);
        let mut short = packed.clone();
        let n = short.len();
        short[n - 2] = 2; // the last transparent run now overflows the frame
        assert!(Clip::parse(&short).is_err());
        packed.push(0);
        assert!(Clip::parse(&packed).is_err(), "trailing bytes");
    }

    #[test]
    fn rejects_unbounded_dimensions() {
        let mut b = sample();
        b[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Frames::parse(&b).is_err());
    }

    #[test]
    fn feedback_preserves_the_hit_mask_and_premultiplied_edges() {
        let mut frame = [0, 0, 0, 0, 4, 16, 32, 32, 1, 65, 255, 255];
        highlight(&mut frame);
        assert_eq!(frame, [0, 0, 0, 0, 18, 24, 32, 32, 128, 160, 255, 255]);
    }

    #[test]
    fn transparent_padding_does_not_lift_the_foot_near_the_taskbar() {
        let area = (0, 0, 100, 100);
        let foot = (50, 98);
        let original = AnimationSet::original(false);
        let frame = original.frame(Pose::Idle, 0, 0);
        let mut pixels = frame.pixels.clone();
        pixels.resize(pixels.len() + 11 * 12 * 4, 0);
        let padded = Frame::new(11, 23, frame.anchor, frame.millis, pixels);
        for scale in [2, 3, 4] {
            let expected = (
                foot.0 - frame.anchor.0 * scale,
                foot.1 - frame.anchor.1 * scale,
            );
            assert_eq!(frame.position(foot, scale, area), expected);
            assert_eq!(padded.position(foot, scale, area), expected);
        }
    }
}
