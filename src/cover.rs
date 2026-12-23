use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Sender},
    thread,
};

use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

use crate::library;

pub type Pixels = SharedPixelBuffer<Rgb8Pixel>;

const LARGE: u32 = 400;
const SMALL: u32 = 40;

pub struct Request {
    pub id: i32,
    pub song: PathBuf,
    pub cover: String,
}

pub fn loader(
    covers: PathBuf,
    deliver: impl Fn(i32, Pixels, Pixels) + Send + 'static,
) -> Sender<Request> {
    let (sender, requests) = mpsc::channel::<Request>();
    thread::spawn(move || {
        while let Ok(request) = requests.recv() {
            if let Some(pixels) = decode(&covers.join(&request.cover), &request.song) {
                let large = square(&pixels, LARGE);
                let small = square(&large, SMALL);
                deliver(request.id, large, small);
            }
        }
    });
    sender
}

fn decode(cached: &Path, song: &Path) -> Option<Pixels> {
    let bytes = fs::read(cached).ok().or_else(|| {
        let bytes = library::cover_bytes(song)?;
        let _ = fs::write(cached, &bytes);
        Some(bytes)
    })?;
    opaque(&bytes)
}

fn opaque(bytes: &[u8]) -> Option<Pixels> {
    let image = Image::load_from_data(bytes, None).ok()?;
    if let Some(pixels) = image.to_rgb8() {
        return Some(pixels);
    }
    let source = image.to_rgba8_premultiplied()?;
    let mut target = Pixels::new(source.width(), source.height());
    for (to, from) in target.make_mut_slice().iter_mut().zip(source.as_slice()) {
        *to = Rgb8Pixel::new(from.r, from.g, from.b);
    }
    Some(target)
}

pub fn wallpaper(path: &Path, limit: u32) -> Option<Pixels> {
    let bytes = fs::read(path).ok()?;
    let pixels = opaque(&bytes)?;
    let longest = pixels.width().max(pixels.height());
    if longest <= limit {
        return Some(pixels);
    }
    let scale = |side: u32| (side * limit / longest).max(1);
    let (width, height) = (scale(pixels.width()), scale(pixels.height()));
    let area = (0, 0, pixels.width(), pixels.height());
    Some(shrink(&pixels, area, width, height))
}

fn square(source: &Pixels, side: u32) -> Pixels {
    let edge = source.width().min(source.height());
    let left = (source.width() - edge) / 2;
    let top = (source.height() - edge) / 2;
    let side = side.min(edge);
    shrink(source, (left, top, edge, edge), side, side)
}

fn shrink(source: &Pixels, area: (u32, u32, u32, u32), width: u32, height: u32) -> Pixels {
    let (left, top, area_width, area_height) = area;
    let stride = source.width() as usize;
    let pixels = source.as_slice();
    let mut target = Pixels::new(width, height);
    let bounds = |place: u32, count: u32, size: u32, offset: u32| {
        let from = place * size / count;
        let to = ((place + 1) * size / count).max(from + 1);
        ((offset + from) as usize, (offset + to) as usize)
    };
    let columns: Vec<_> = (0..width)
        .map(|x| bounds(x, width, area_width, left))
        .collect();
    for (y, row) in target
        .make_mut_slice()
        .chunks_exact_mut(width as usize)
        .enumerate()
    {
        let (up, down) = bounds(y as u32, height, area_height, top);
        for (pixel, (from, to)) in row.iter_mut().zip(&columns) {
            let mut sum = [0_u32; 3];
            for line in up..down {
                for source in &pixels[line * stride + from..line * stride + to] {
                    sum[0] += u32::from(source.r);
                    sum[1] += u32::from(source.g);
                    sum[2] += u32::from(source.b);
                }
            }
            let count = ((down - up) * (to - from)) as u32;
            *pixel = Rgb8Pixel::new(
                (sum[0] / count) as u8,
                (sum[1] / count) as u8,
                (sum[2] / count) as u8,
            );
        }
    }
    target
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_crops_the_centre_and_averages() {
        let mut source = Pixels::new(8, 4);
        for (place, pixel) in source.make_mut_slice().iter_mut().enumerate() {
            let inside = (2..6).contains(&(place % 8));
            *pixel = if inside {
                Rgb8Pixel::new(if place % 2 == 0 { 100 } else { 200 }, 0, 0)
            } else {
                Rgb8Pixel::new(0, 255, 0)
            };
        }
        let small = square(&source, 2);
        assert_eq!((small.width(), small.height()), (2, 2));
        assert!(
            small
                .as_slice()
                .iter()
                .all(|p| (p.r, p.g, p.b) == (150, 0, 0))
        );
    }

    #[test]
    fn transparent_images_are_accepted() {
        const PNG: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0x38, 0x91, 0x62, 0xf4, 0x1f, 0x00, 0x05, 0xb4, 0x02, 0x5e, 0x1f, 0x3a,
            0xfb, 0xcb, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        let pixels = opaque(PNG).unwrap();
        let pixel = pixels.as_slice()[0];
        assert_eq!((pixel.r, pixel.g, pixel.b), (200, 100, 50));
    }

    #[test]
    fn square_never_enlarges() {
        let small = square(&Pixels::new(3, 5), 400);
        assert_eq!((small.width(), small.height()), (3, 3));
    }
}
