// Deterministic benchmark mode. Full documentation: bench/README.md
//
// Enabled by setting RUSTERIZER_BENCH_FRAMES=<n>. Instead of reading mouse/keyboard input, the camera
// follows a scripted path driven only by the frame index, so two builds render exactly the same frames.
// Per-frame timings are written as CSV to RUSTERIZER_BENCH_OUT (default: bench.csv) and the program exits.
//
// Path (after WARMUP_FRAMES at the start pose, which are recorded but labelled "warmup"):
//   "orbit": the first half circles the model at a distance where no triangle reaches the near plane,
//            so this measures ordinary rendering with the whole model in view.
//   "fly":   the second half dollies the camera straight through the model, so the near plane cuts
//            through geometry and clipping actually produces new triangles.

use std::fs::File;
use std::io::{BufWriter, Write};

use crate::camera::Camera;
use crate::point3d::Point3D;

pub const WARMUP_FRAMES: usize = 120;

// Rough centre of socrates.obj in world space, given the object transform set up in main.rs.
const TARGET: Point3D = Point3D { x: 0.0, y: -7.0, z: 300.0 };
const ORBIT_RADIUS: f32 = 300.0;
const FLY_START_Z: f32 = 120.0;
const FLY_END_Z: f32 = 480.0;

/// Settings read from the environment. Only exists when benchmark mode is on.
pub struct BenchConfig {
    pub frames: usize, // measured frames, not counting warmup
    pub out: String,   // CSV path
}

/// Timings kept in memory while running, one entry per frame, so disk writes never land inside a measured frame.
#[derive(Default)]
pub struct BenchLog {
    segment: Vec<&'static str>,
    transform_us: Vec<f64>,
    triangle_us: Vec<f64>,
    frame_us: Vec<f64>,
    tris: Vec<usize>,
}

impl BenchConfig {
    /// Returns None (normal interactive mode) if RUSTERIZER_BENCH_FRAMES is unset or not a number.
    pub fn from_env() -> Option<Self> {
        let frames = std::env::var("RUSTERIZER_BENCH_FRAMES").ok()?.parse().ok()?;
        let out = std::env::var("RUSTERIZER_BENCH_OUT").unwrap_or_else(|_| "bench.csv".to_string());
        println!("Benchmark mode: {} frames (+{} warmup) -> {}", frames, WARMUP_FRAMES, out);
        Some(BenchConfig { frames, out })
    }

    pub fn total_frames(&self) -> usize {
        WARMUP_FRAMES + self.frames
    }

    fn segment(&self, frame: usize) -> &'static str {
        if frame < WARMUP_FRAMES {
            "warmup"
        } else if frame - WARMUP_FRAMES < self.frames / 2 {
            "orbit"
        } else {
            "fly"
        }
    }

    /// Place the camera for this frame. Depends only on `frame`, never on input or wall-clock time.
    pub fn update_camera(&self, cam: &mut Camera, frame: usize) {
        let half = (self.frames / 2).max(1);
        let (pos, look_at) = match self.segment(frame) {
            "warmup" => (Point3D { x: 0.0, y: 0.0, z: 0.0 }, TARGET),
            "orbit" => {
                let t = (frame - WARMUP_FRAMES) as f32 / half as f32;
                let angle = t * std::f32::consts::TAU;
                let pos = Point3D {
                    x: TARGET.x - ORBIT_RADIUS * angle.sin(),
                    y: TARGET.y - 60.0 * (2.0 * angle).sin(), // bob up and down a little
                    z: TARGET.z - ORBIT_RADIUS * angle.cos(),
                };
                (pos, TARGET)
            }
            _ => {
                let t = (frame - WARMUP_FRAMES - half) as f32 / (self.frames - half).max(1) as f32;
                let z = FLY_START_Z + (FLY_END_Z - FLY_START_Z) * t;
                let pos = Point3D { x: 4.0, y: TARGET.y - 20.0, z };
                (pos, Point3D { x: pos.x, y: pos.y, z: pos.z + 1.0 })
            }
        };

        // Camera forward is (-sin(yaw)cos(pitch), sin(pitch), cos(yaw)cos(pitch)); see Transform::get_basis_vectors.
        let (dx, dy, dz) = (look_at.x - pos.x, look_at.y - pos.y, look_at.z - pos.z);
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        cam.transform.posistion = pos;
        cam.transform.yaw = (-dx).atan2(dz);
        cam.transform.pitch = (dy / len).asin();
    }
}

impl BenchLog {
    pub fn record(&mut self, cfg: &BenchConfig, frame: usize, transform_us: f64, triangle_us: f64, frame_us: f64, tris: usize) {
        self.segment.push(cfg.segment(frame));
        self.transform_us.push(transform_us);
        self.triangle_us.push(triangle_us);
        self.frame_us.push(frame_us);
        self.tris.push(tris);
    }

    pub fn write_csv(&self, path: &str) -> std::io::Result<()> {
        let mut w = BufWriter::new(File::create(path)?);
        writeln!(w, "frame,segment,transform_us,triangle_us,frame_us,tris")?;
        for i in 0..self.segment.len() {
            writeln!(
                w,
                "{},{},{},{},{},{}",
                i, self.segment[i], self.transform_us[i], self.triangle_us[i], self.frame_us[i], self.tris[i]
            )?;
        }
        w.flush()?;
        println!("Wrote {} frames to {}", self.segment.len(), path);
        Ok(())
    }
}
