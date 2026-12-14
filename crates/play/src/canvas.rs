//! A buffer of pixels and the few shapes the game is drawn with.
//!
//! A pixel is `0x00RRGGBB`, the form the window wants. Everything clips to the canvas, so callers never need
//! to check whether a shape is on it.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

/// A rectangle: left, top, width, height.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }

    /// The rectangle made smaller by `by` on every side.
    pub fn inset(&self, by: i32) -> Rect {
        Rect::new(self.x + by, self.y + by, (self.w - 2 * by).max(0), (self.h - 2 * by).max(0))
    }
}

/// A colour between two: `part` of 256 of the way from `from` to `to`.
pub fn mix(from: u32, to: u32, part: u32) -> u32 {
    let part = part.min(256);
    let channel = |shift: u32| {
        let (a, b) = ((from >> shift) & 0xff, (to >> shift) & 0xff);
        ((a * (256 - part) + b * part) >> 8) << shift
    };
    channel(16) | channel(8) | channel(0)
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Canvas {
        let (width, height) = (width.max(1), height.max(1));
        Canvas { width, height, pixels: vec![0; (width * height) as usize] }
    }

    pub fn get(&self, x: i32, y: i32) -> Option<u32> {
        (x >= 0 && y >= 0 && x < self.width && y < self.height).then(|| self.pixels[(y * self.width + x) as usize])
    }

    fn set(&mut self, x: i32, y: i32, colour: u32) {
        if x >= 0 && y >= 0 && x < self.width && y < self.height {
            self.pixels[(y * self.width + x) as usize] = colour;
        }
    }

    /// The part of a rectangle that is on the canvas: left, top, right, bottom.
    fn clip(&self, r: Rect) -> (i32, i32, i32, i32) {
        (r.x.max(0), r.y.max(0), (r.x + r.w).min(self.width), (r.y + r.h).min(self.height))
    }

    /// A filled rectangle.
    pub fn fill(&mut self, r: Rect, colour: u32) {
        let (left, top, right, bottom) = self.clip(r);
        for y in top..bottom {
            let row = (y * self.width) as usize;
            if left < right {
                self.pixels[row + left as usize..row + right as usize].fill(colour);
            }
        }
    }

    /// A rectangle of `colour` laid over what is there, `part` of 256 strong.
    pub fn shade(&mut self, r: Rect, colour: u32, part: u32) {
        let (left, top, right, bottom) = self.clip(r);
        for y in top..bottom {
            for x in left..right {
                let at = (y * self.width + x) as usize;
                self.pixels[at] = mix(self.pixels[at], colour, part);
            }
        }
    }

    /// The edge of a rectangle, `thick` pixels wide, inside it.
    pub fn frame(&mut self, r: Rect, thick: i32, colour: u32) {
        self.fill(Rect::new(r.x, r.y, r.w, thick), colour);
        self.fill(Rect::new(r.x, r.y + r.h - thick, r.w, thick), colour);
        self.fill(Rect::new(r.x, r.y, thick, r.h), colour);
        self.fill(Rect::new(r.x + r.w - thick, r.y, thick, r.h), colour);
    }

    /// A filled disc.
    pub fn disc(&mut self, cx: i32, cy: i32, radius: i32, colour: u32) {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dy * dy <= radius * radius + radius / 2 {
                    self.set(cx + dx, cy + dy, colour);
                }
            }
        }
    }

    /// A line, `thick` pixels wide.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), thick: i32, colour: u32) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let steps = dx.abs().max(dy.abs()).max(1);
        for i in 0..=steps {
            let (x, y) = (from.0 + dx * i / steps, from.1 + dy * i / steps);
            self.fill(Rect::new(x - thick / 2, y - thick / 2, thick, thick), colour);
        }
    }

    /// One pixel of `colour` laid over what is there, `part` of 256 strong.
    pub fn blend(&mut self, x: i32, y: i32, colour: u32, part: u32) {
        if x >= 0 && y >= 0 && x < self.width && y < self.height {
            let at = (y * self.width + x) as usize;
            self.pixels[at] = mix(self.pixels[at], colour, part);
        }
    }

    /// A smooth-edged shape. `distance` gives, for a point, how far it is outside the shape in pixels (less
    /// than nothing inside); only the pixels from `(left, top)` to `(right, bottom)` are looked at. `part` of
    /// 256 is how strongly the colour is laid on.
    pub fn shape(&mut self, bounds: (f32, f32, f32, f32), colour: u32, part: u32, distance: impl Fn(f32, f32) -> f32) {
        let (left, top) = ((bounds.0.floor() as i32 - 1).max(0), (bounds.1.floor() as i32 - 1).max(0));
        let (right, bottom) =
            ((bounds.2.ceil() as i32 + 1).min(self.width), (bounds.3.ceil() as i32 + 1).min(self.height));
        for y in top..bottom {
            for x in left..right {
                // A pixel on the edge is covered in part: that is what makes the edge smooth.
                let cover = (0.5 - distance(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if cover > 0.0 {
                    let at = (y * self.width + x) as usize;
                    self.pixels[at] = mix(self.pixels[at], colour, (cover * part as f32) as u32);
                }
            }
        }
    }

    /// A line of text with its top left at `(x, y)`, each dot of a letter `scale` pixels across. Small letters
    /// are drawn as capitals. Returns the width drawn.
    pub fn text(&mut self, x: i32, y: i32, scale: i32, colour: u32, text: &str) -> i32 {
        let mut left = x;
        for letter in text.chars() {
            for (row, bits) in glyph(letter).iter().enumerate() {
                for column in 0..5 {
                    if bits & (0b10000 >> column) != 0 {
                        self.fill(Rect::new(left + column * scale, y + row as i32 * scale, scale, scale), colour);
                    }
                }
            }
            left += 6 * scale;
        }
        left - x
    }

    /// The canvas as a PNG file's bytes. Not packed: this is for a picture now and then, not for many.
    pub fn png(&self) -> Vec<u8> {
        // Each row: a filter byte of 0, then red, green, blue for each pixel.
        let mut raw = Vec::with_capacity((self.width as usize * 3 + 1) * self.height as usize);
        for row in self.pixels.chunks(self.width as usize) {
            raw.push(0);
            for pixel in row {
                raw.extend_from_slice(&[(pixel >> 16) as u8, (pixel >> 8) as u8, *pixel as u8]);
            }
        }
        // A zlib stream of stored blocks, each at most 65535 bytes.
        let mut data = vec![0x78, 0x01];
        let mut blocks = raw.chunks(65535).peekable();
        while let Some(block) = blocks.next() {
            data.push(blocks.peek().is_none() as u8);
            data.extend_from_slice(&(block.len() as u16).to_le_bytes());
            data.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
            data.extend_from_slice(block);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for byte in &raw {
            a = (a + *byte as u32) % 65521;
            b = (b + a) % 65521;
        }
        data.extend_from_slice(&((b << 16) | a).to_be_bytes());

        let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let mut chunk = |kind: &[u8; 4], body: &[u8]| {
            out.extend_from_slice(&(body.len() as u32).to_be_bytes());
            let start = out.len();
            out.extend_from_slice(kind);
            out.extend_from_slice(body);
            let crc = crc32(&out[start..]);
            out.extend_from_slice(&crc.to_be_bytes());
        };
        let mut header = Vec::new();
        header.extend_from_slice(&(self.width as u32).to_be_bytes());
        header.extend_from_slice(&(self.height as u32).to_be_bytes());
        header.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(b"IHDR", &header);
        chunk(b"IDAT", &data);
        chunk(b"IEND", &[]);
        out
    }
}

/// How wide [`Canvas::text`] draws a line.
pub fn text_width(scale: i32, text: &str) -> i32 {
    text.chars().count() as i32 * 6 * scale
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// A letter as seven rows of five dots, the left dot the high bit. Letters drawn for this game.
fn glyph(letter: char) -> [u8; 7] {
    let rows: [&str; 7] = match letter.to_ascii_uppercase() {
        'A' => ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
        'B' => ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
        'C' => ["01110", "10001", "10000", "10000", "10000", "10001", "01110"],
        'D' => ["11110", "10001", "10001", "10001", "10001", "10001", "11110"],
        'E' => ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
        'F' => ["11111", "10000", "10000", "11110", "10000", "10000", "10000"],
        'G' => ["01110", "10001", "10000", "10111", "10001", "10001", "01111"],
        'H' => ["10001", "10001", "10001", "11111", "10001", "10001", "10001"],
        'I' => ["01110", "00100", "00100", "00100", "00100", "00100", "01110"],
        'J' => ["00111", "00010", "00010", "00010", "00010", "10010", "01100"],
        'K' => ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
        'L' => ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
        'M' => ["10001", "11011", "10101", "10101", "10001", "10001", "10001"],
        'N' => ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
        'O' => ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
        'P' => ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
        'Q' => ["01110", "10001", "10001", "10001", "10101", "10010", "01101"],
        'R' => ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
        'S' => ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
        'T' => ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
        'U' => ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
        'V' => ["10001", "10001", "10001", "10001", "10001", "01010", "00100"],
        'W' => ["10001", "10001", "10001", "10101", "10101", "11011", "10001"],
        'X' => ["10001", "10001", "01010", "00100", "01010", "10001", "10001"],
        'Y' => ["10001", "10001", "01010", "00100", "00100", "00100", "00100"],
        'Z' => ["11111", "00001", "00010", "00100", "01000", "10000", "11111"],
        '0' => ["01110", "10001", "10011", "10101", "11001", "10001", "01110"],
        '1' => ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
        '2' => ["01110", "10001", "00001", "00010", "00100", "01000", "11111"],
        '3' => ["11110", "00001", "00001", "01110", "00001", "00001", "11110"],
        '4' => ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
        '5' => ["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
        '6' => ["00110", "01000", "10000", "11110", "10001", "10001", "01110"],
        '7' => ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
        '8' => ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
        '9' => ["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
        '.' => ["00000", "00000", "00000", "00000", "00000", "01100", "01100"],
        ',' => ["00000", "00000", "00000", "00000", "01100", "00100", "01000"],
        ':' => ["00000", "01100", "01100", "00000", "01100", "01100", "00000"],
        '!' => ["00100", "00100", "00100", "00100", "00100", "00000", "00100"],
        '?' => ["01110", "10001", "00001", "00010", "00100", "00000", "00100"],
        '-' => ["00000", "00000", "00000", "11111", "00000", "00000", "00000"],
        '+' => ["00000", "00100", "00100", "11111", "00100", "00100", "00000"],
        '/' => ["00001", "00001", "00010", "00100", "01000", "10000", "10000"],
        '(' => ["00010", "00100", "01000", "01000", "01000", "00100", "00010"],
        ')' => ["01000", "00100", "00010", "00010", "00010", "00100", "01000"],
        '%' => ["11001", "11001", "00010", "00100", "01000", "10011", "10011"],
        '\'' => ["00100", "00100", "00000", "00000", "00000", "00000", "00000"],
        '=' => ["00000", "00000", "11111", "00000", "11111", "00000", "00000"],
        '$' => ["00100", "01111", "10100", "01110", "00101", "11110", "00100"],
        ' ' => ["00000"; 7],
        _ => ["11111", "10001", "10001", "10001", "10001", "10001", "11111"],
    };
    rows.map(|row| row.bytes().fold(0, |bits, dot| (bits << 1) | (dot == b'1') as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_clip_to_the_canvas() {
        let mut canvas = Canvas::new(20, 10);
        canvas.fill(Rect::new(-5, -5, 100, 100), 0x112233);
        assert!(canvas.pixels.iter().all(|p| *p == 0x112233));
        canvas.disc(19, 9, 6, 0xffffff);
        canvas.line((-10, -10), (40, 30), 3, 0xff0000);
        canvas.frame(Rect::new(-3, 2, 30, 30), 2, 0x00ff00);
        canvas.text(15, 6, 2, 0x0000ff, "OUT");
        canvas.shade(Rect::new(10, -4, 40, 9), 0, 128);
        assert_eq!(canvas.pixels.len(), 200);
        assert_eq!(canvas.get(20, 0), None);
    }

    #[test]
    fn a_shade_is_part_way_between_two_colours() {
        assert_eq!(mix(0x000000, 0xffffff, 0), 0x000000);
        assert_eq!(mix(0x000000, 0xffffff, 256), 0xffffff);
        assert_eq!(mix(0x200000, 0x600000, 128), 0x400000);
    }

    #[test]
    fn text_is_six_dots_a_letter_and_small_letters_are_capitals() {
        let mut upper = Canvas::new(60, 10);
        let mut lower = upper.clone();
        assert_eq!(upper.text(0, 0, 1, 0xffffff, "POWER 12"), 48);
        lower.text(0, 0, 1, 0xffffff, "power 12");
        assert_eq!(upper, lower);
        assert_eq!(text_width(2, "ABC"), 36);
        assert!(upper.pixels.iter().filter(|p| **p != 0).count() > 60);
    }

    #[test]
    fn a_picture_is_a_well_formed_png() {
        let mut canvas = Canvas::new(300, 250);
        canvas.fill(Rect::new(10, 10, 50, 50), 0xff8800);
        let png = canvas.png();
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 300);
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
        // The well-known check value of the empty IEND chunk.
        assert_eq!(&png[png.len() - 4..], &0xae42_6082u32.to_be_bytes());
        // More than one stored block: the rows come to 225,250 bytes.
        assert!(png.len() > 225_250);
    }
}
