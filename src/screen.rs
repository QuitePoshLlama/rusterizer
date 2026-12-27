use bytemuck::cast_slice_mut;
use std::fs::File;
use std::io::{Write, BufWriter};
use anyhow::Result;
use std::cell::UnsafeCell;
use std::simd::{Mask, f32x4, u8x4, u32x4};
use std::simd::num::SimdUint;

use crate::rectangle::Rect;
pub struct ScreenSpace {
    pub rect: Rect,
    pub width: u32,
    pub height: u32,
    pub rgba: UnsafeCell<Vec<u8>>,
    pub depth: UnsafeCell<Vec<f32>>,
}

unsafe impl Send for ScreenSpace {}
unsafe impl Sync for ScreenSpace {}

impl ScreenSpace {
    pub fn new(width: u32, height: u32) -> Self {
        let size = (width * height) as usize;
        Self {
            rect: Rect { min_x: 0, min_y: 0, max_x: 0, max_y: 0 },
            width,
            height,
            rgba: UnsafeCell::new(vec![0; size * 4]),
            depth: UnsafeCell::new(vec![f32::INFINITY; size]),
        }
    }

    #[inline]
    pub fn unsafe_set_pixel(&self, x: u32, y: u32, r: u8, g: u8, b: u8, a: u8) {
        if x >= self.width || y >= self.height { return; }
        let i = ((y * self.width + x) * 4) as usize;
        unsafe {
            let rgba = &mut *self.rgba.get();
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = a;
        }
    }

    #[inline]
    pub fn unsafe_set_depth(&self, x: u32, y: u32, value: f32) {
        if x >= self.width || y >= self.height { return; }
        let i = (y * self.width + x) as usize;
        unsafe {
            (&mut *self.depth.get())[i] = value;
        }
    }

    #[inline]
    pub fn get_depth(&self, x: u32, y: u32) -> f32 {
        if x >= self.width || y >= self.height {
            return f32::INFINITY;
        }
        let i = (y * self.width + x) as usize;
        unsafe {
            (&*self.depth.get())[i]
        }
    }

    // These work on the 4 pixels (x, y)..(x+3, y), which are contiguous in memory and must lie inside the caller's tile.
    // Only pixels set in mask are changed.
    #[inline]
    pub fn unsafe_set_pixel_row4(&self, x: u32, y: u32, r: u8x4, g: u8x4, b: u8x4, a: u8x4, mask: Mask<i32, 4>) {
        let i = (y * self.width + x) as usize;
        let pixels: &mut [u32] = cast_slice_mut(unsafe { &mut *self.rgba.get() });
        let pixels = &mut pixels[i..i + 4];
        // Pack into one RGBA u32 per pixel (little endian, same as clear)
        let color: u32x4 = r.cast::<u32>()
            | (g.cast::<u32>() << u32x4::splat(8))
            | (b.cast::<u32>() << u32x4::splat(16))
            | (a.cast::<u32>() << u32x4::splat(24));
        mask.select(color, u32x4::from_slice(pixels)).copy_to_slice(pixels);
    }

    #[inline]
    pub fn unsafe_set_depth_row4(&self, x: u32, y: u32, depth: f32x4, mask: Mask<i32, 4>) {
        let i = (y * self.width + x) as usize;
        let depths = unsafe { &mut (&mut *self.depth.get())[i..i + 4] };
        mask.select(depth, f32x4::from_slice(depths)).copy_to_slice(depths);
    }

    #[inline]
    pub fn get_depth_row4(&self, x: u32, y: u32) -> f32x4 {
        let i = (y * self.width + x) as usize;
        f32x4::from_slice(unsafe { &(&*self.depth.get())[i..i + 4] })
    }

    pub fn clear(&self, r: u8, g: u8, b: u8, a: u8) {
        let color = u32::from_le_bytes([r, g, b, a]);
        let rgba = unsafe { &mut *self.rgba.get() };
        let buf_as_u32: &mut [u32] = cast_slice_mut(rgba);
        buf_as_u32.fill(color);

        let depth = unsafe { &mut *self.depth.get() };
        depth.fill(f32::INFINITY);
    }

    pub fn write_bmp(&self, path: &str) -> Result<()> {
        let width = self.width;
        let height = self.height;
        let rgba = unsafe { &*self.rgba.get() };
        let row_stride = (3 * width + 3) & !3;
        let pixel_array_size = row_stride * height;
        let file_size = 54 + pixel_array_size;

        let mut file = BufWriter::new(File::create(path)?);
        file.write_all(b"BM")?;
        file.write_all(&(file_size as u32).to_le_bytes())?;
        file.write_all(&[0u8; 4])?;
        file.write_all(&54u32.to_le_bytes())?;
        file.write_all(&[40u8, 0, 0, 0])?;
        file.write_all(&(width as i32).to_le_bytes())?;
        file.write_all(&(height as i32).to_le_bytes())?;
        file.write_all(&[1, 0])?;
        file.write_all(&[24, 0])?;
        file.write_all(&[0u8; 4])?;
        file.write_all(&(pixel_array_size as u32).to_le_bytes())?;
        file.write_all(&[0u8; 4])?;
        file.write_all(&[0u8; 4])?;
        file.write_all(&[0u8; 4])?;
        file.write_all(&[0u8; 4])?;

        let padding = vec![0u8; (row_stride - width * 3) as usize];
        for y in (0..height).rev() {
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                let r = rgba[i];
                let g = rgba[i + 1];
                let b = rgba[i + 2];
                file.write_all(&[b, g, r])?;
            }
            file.write_all(&padding)?;
        }
        Ok(())
    }
}
