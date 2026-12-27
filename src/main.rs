#![feature(portable_simd)]

// External crates
use raylib::prelude::*;
use rayon::prelude::*;
use plotters::prelude::*;
use plotters::style::Color;

// STD library
use std::time::Instant;
use std::path::Path;
use std::cell::UnsafeCell;
use std::simd::{Simd, f32x4, u8x4};
use std::simd::cmp::SimdPartialOrd;
use std::simd::num::SimdFloat;

// Internal modules
mod bench;
mod point2d;
mod point3d;
mod triangle;
mod screen;
mod transform;
mod texture;
mod geometry;
mod obj;
mod rectangle;
mod camera;
mod clip;

// Internal imports
use crate::clip::clip_near;
use crate::rectangle::compute_subdivisions;
use crate::screen::ScreenSpace;
use crate::geometry::{draw_rectangles, vertex_to_view, view_to_screen, inv_triangle_area, point_in_triangle_simd, subdivide};
use crate::triangle::Triangle3D;
use crate::point2d::{Point2D, Point2Dx4};
use crate::point3d::{Point3D, Point3Dx4, dot3_simd};
use crate::camera::Camera;


fn shade_quad(r: f32x4, g: f32x4, b: f32x4, a: f32x4, normal: Point3Dx4, light: Point3D) -> (u8x4, u8x4, u8x4, u8x4) {
        let normalized_normal = point3d::normalize_simd(normal); //unit vector
        let normalized_light = point3d::normalize_simd(Point3Dx4 { x: Simd::splat(light.x), y: Simd::splat(light.y), z: Simd::splat(light.z) });
        let intensity = (dot3_simd(normalized_normal, normalized_light) + f32x4::splat(1.0)) * f32x4::splat(0.5);

        // scale and clamp to 0..255
        let r_shaded = (r * intensity).cast::<u8>();
        let g_shaded = (g * intensity).cast::<u8>();
        let b_shaded = (b * intensity).cast::<u8>();
        let a_shaded = a.cast::<u8>();
        //println!("{r_shaded:?},{g_shaded:?},{b_shaded:?},{a_shaded:?}");
        (r_shaded, g_shaded, b_shaded, a_shaded)
}

fn main() {
    let cores = num_cpus::get();
    println!("Number of logical CPU cores: {}", cores);
    
    // Build thread pool based on number of cores
    rayon::ThreadPoolBuilder::new()
        .num_threads(cores)
        .build_global()
        .unwrap();

    // Define Render resolution
    let width = 1920;
    let height = 1080;
    let resolution = Point2D { x: width as f32, y: height as f32 };

    // Compute depth to subdivide screen for given cores
    let depth = compute_subdivisions(cores);
    // Additional depth so threads can steal work if there are regions onscreen with less geometry
    let rects = subdivide(width, height,depth+1);
    println!("Rectangle dimensions for threads: {:?}", rects);

    for rect in &rects {
        // Groups of 4 pixels must not straddle tiles, otherwise two threads would touch the same pixels
        if (rect.width() % 4) != 0 {
            println!("Rectangle dimensions invalid!");
            panic!();
        }
    }

    // Create multiple 'sub-screenspaces' for each thread to work and join later
    let mut rect_buffers: Vec<ScreenSpace> = rects
        .iter()
        .map(|rect| {
            ScreenSpace {
                rect: *rect,
                width: rect.width(),
                height: rect.height(),
                rgba: UnsafeCell::new(vec![0; (rect.width() * rect.height() * 4) as usize]),
                depth: UnsafeCell::new(vec![f32::INFINITY; (rect.width() * rect.height()) as usize]),
            }
        })
        .collect();
    
    // Visualize screenSpace split
    draw_rectangles(&rects, width, height, "rectangles.png");
    println!("Saved rectangles.png");
    
    // Load .obj file and texture file
    let (positions, texcoords, normals, faces) = obj::parse_obj("socrates.obj").expect(".obj file parsing failed");
    let triangles = obj::fan_triangulate_faces(&faces, &positions, &texcoords, &normals);
    let obj_texture = texture::Texture::load("socrates.png").expect("texture image file parsing failed");

    // Create main screenspace
    let mut screen = screen::ScreenSpace::new(width, height);
    let image = raylib::prelude::Image::gen_image_color(width as i32, height as i32,raylib::prelude::Color::BLACK);

    // Create raylib handle
    let (mut r1, thread) = raylib::init()
        .size(width as i32, height as i32)
        .title("Rusterizer")
        .resizable()
        .build();
    // Scripted, input-free benchmark mode (see bench.rs)
    let bench = bench::BenchConfig::from_env();
    let mut bench_log = bench::BenchLog::default();
    let mut texture = r1.load_texture_from_image(&thread, &image).expect("raylib texture loading failed");
    
    // Initial conditions for objects
    let mut transformation = transform::Transform { yaw: 0.0, pitch: 0.0, posistion: point3d::Point3D { x: 0.0, y: 0.0, z: 0.0 } };
    let mut new_yaw: f32 = 90.0_f32.to_radians();
    let new_pitch: f32 = 180.0_f32.to_radians();
    let mut new_posistion = point3d::Point3D { x: 0.0, y: 55.0, z: 300.0 };
    
    // Initial conditions for camera
    let mut cam: Camera = Camera { fov: 30.0_f32.to_radians(), camera_speed: 1.0, mouse_sensitivity: 0.002, transform: transform::Transform { yaw: 0.0, pitch: 0.0, posistion: point3d::Point3D { x: 0.0, y: 0.0, z: 0.0 }} };

    // Vectors to store timing metrics
    let mut transform_times: Vec<f64> = Vec::new();
    let mut triangle_times: Vec<f64> = Vec::new();
    let mut merge_times: Vec<f64> = Vec::new();
    let mut frame_times: Vec<f64> = Vec::new();

    while !r1.window_should_close() {
        if r1.is_key_pressed(raylib::consts::KeyboardKey::KEY_ESCAPE) {
            break;
        }

        let frame_start = std::time::Instant::now();

        match &bench {
            Some(b) => b.update_camera(&mut cam, frame_times.len()),
            None => cam.camera_update(&r1),
        }
                    
        // Clear buffers each frame
/* 
        for thread_buf in &mut rect_buffers {
            thread_buf.clear(0,0,0,255);
        }
*/
       
        screen.clear(0, 0, 0, 255);
        
        //new_yaw += 0.01;
        let lighting_direction = transformation.transform_direction(Point3D { x: -1.0, y: 0.0, z: 0.0 });
        
        let world_height = (cam.fov * 0.5).tan() * 2.0;
        let scaled_inv_world_height = resolution.y / world_height;

        transformation.update_transform(new_yaw, new_pitch, new_posistion);
        
        let screenspacetriangles: Vec<triangle::Triangle3D> = triangles.par_iter().flat_map_iter(|tri| { // parallel iterator instead of .iter()
            // position relative to camera
            let va = vertex_to_view(tri.a, &transformation, &cam);
            let vb = vertex_to_view(tri.b, &transformation, &cam);
            let vc = vertex_to_view(tri.c, &transformation, &cam);

            // clip triangles here, then compute all this for 0, 1, or 2 triangles
            clip_near([va, vb, vc], tri).map(|tri| {

                let sa = view_to_screen(tri.a, resolution, scaled_inv_world_height);
                let sb = view_to_screen(tri.b, resolution, scaled_inv_world_height);
                let sc = view_to_screen(tri.c, resolution, scaled_inv_world_height);

                let min_x = sa.x.min(sb.x).min(sc.x);
                let min_y = sa.y.min(sb.y).min(sc.y);
                let max_x = sa.x.max(sb.x).max(sc.x);
                let max_y = sa.y.max(sb.y).max(sc.y);

                let block_start_x = (min_x.floor() as u32).clamp(0, screen.width - 1);
                let block_start_y = (min_y.floor() as u32).clamp(0, screen.height - 1);
                let block_end_x = (max_x.ceil() as u32).clamp(0, screen.width - 1);
                let block_end_y = (max_y.ceil() as u32).clamp(0, screen.height - 1);

                Triangle3D {
                    a: sa,
                    b: sb,
                    c: sc,
                    ta: tri.ta,
                    tb: tri.tb,
                    tc: tri.tc,
                    na: tri.na,
                    nb: tri.nb,
                    nc: tri.nc,
                    bb_start_x: block_start_x,
                    bb_start_y: block_start_y,
                    bb_end_x: block_end_x,
                    bb_end_y: block_end_y,
                }
            })
        }).collect();
        
        let transform_time = frame_start.elapsed();
        let triangle_start = Instant::now();
        
        // Look into alternatives that let us use unsafe buffer access accross threeads since we can guarantee no collisions
        rect_buffers.par_iter_mut().for_each(|rect_s| {
            for tri in screenspacetriangles.iter() {
                let (area, inv_area) = inv_triangle_area(
                    Point2D { x: tri.a.x, y: tri.a.y }, 
                    Point2D { x: tri.b.x, y: tri.b.y }, 
                    Point2D { x: tri.c.x, y: tri.c.y }, 
                );
                // Back-facing (or degenerate) triangles are never visible, skip them before touching any pixels
                if !(area > 0.0) {continue};
                // Use pre-computed bounding boxes + bounds of current thread rectangle
                // Evaluate 4 pixels in a row at a time. x starts on a multiple of 4, as do the tiles, so a group never leaves its tile
                for y in tri.bb_start_y.max(rect_s.rect.min_y)..tri.bb_end_y.min(rect_s.rect.max_y) {
                    for x in ((tri.bb_start_x.max(rect_s.rect.min_x) & !3)..tri.bb_end_x.min(rect_s.rect.max_x)).step_by(4) {
                        let p = Point2Dx4 {
                            x: f32x4::from_array([x as f32 + 0.5, x as f32 + 1.5, x as f32 + 2.5, x as f32 + 3.5]),
                            y: f32x4::splat(y as f32 + 0.5),
                        };
                        let mut weights: Point3Dx4 = Point3Dx4 { x: f32x4::splat(0.0), y: f32x4::splat(0.0), z: f32x4::splat(0.0) };
                        
                        let quad = point_in_triangle_simd(
                            Point2Dx4 { x: f32x4::splat(tri.a.x), y: f32x4::splat(tri.a.y) }, 
                            Point2Dx4 { x: f32x4::splat(tri.b.x), y: f32x4::splat(tri.b.y) },
                            Point2Dx4 { x: f32x4::splat(tri.c.x), y: f32x4::splat(tri.c.y) },
                            p, 
                            f32x4::splat(area),
                            f32x4::splat(inv_area),
                            &mut weights);
                        // No pixel is inside the triangle, skip the depth divide and buffer read
                        if !quad.any() {continue};

                        let depths: Point3Dx4 = Point3Dx4 { x: f32x4::splat(tri.a.z), y: f32x4::splat(tri.b.z), z: f32x4::splat(tri.c.z) };
                        let depth: f32x4 = f32x4::splat(1.0) / dot3_simd(depths, weights);
                        let buf_depths = screen.get_depth_row4(x, y);
                        let pass_mask = quad & depth.simd_le(buf_depths);
                        if !pass_mask.any() {continue};
                        
                        let texture_coord: Point2Dx4 = Point2Dx4 { 
                            x: dot3_simd(Point3Dx4 { x: f32x4::splat(tri.ta.x) * depths.x, y: f32x4::splat(tri.tb.x) * depths.y, z: f32x4::splat(tri.tc.x) * depths.z }, weights), 
                            y: dot3_simd(Point3Dx4 { x: f32x4::splat(tri.ta.y) * depths.x, y: f32x4::splat(tri.tb.y) * depths.y, z: f32x4::splat(tri.tc.y) * depths.z }, weights),
                        } * depth;

                        let normal: Point3Dx4 = Point3Dx4 { 
                            x: dot3_simd(Point3Dx4 { x: f32x4::splat(tri.na.x) * depths.x, y: f32x4::splat(tri.nb.x) * depths.y, z: f32x4::splat(tri.nc.x) * depths.z }, weights), 
                            y: dot3_simd(Point3Dx4 { x: f32x4::splat(tri.na.y) * depths.x, y: f32x4::splat(tri.nb.y) * depths.y, z: f32x4::splat(tri.nc.y) * depths.z }, weights),
                            z: dot3_simd(Point3Dx4 { x: f32x4::splat(tri.na.z) * depths.x, y: f32x4::splat(tri.nb.z) * depths.y, z: f32x4::splat(tri.nc.z) * depths.z }, weights),
                        } * depth;

                        screen.unsafe_set_depth_row4(x, y, depth, pass_mask);

                        let (r,g,b,a) = obj_texture.sample_quad_test(texture_coord.x, texture_coord.y);
                        let (r,g,b,a) = shade_quad(r, g, b, a, normal, lighting_direction);
                        screen.unsafe_set_pixel_row4(x, y, r, g, b, a, pass_mask);

                    }
                }
            }
        });
        let triangle_time = triangle_start.elapsed();

        // Put it in a window!
        let _ = texture.update_texture(unsafe {&*screen.rgba.get()});
        let window_width = r1.get_screen_width();
        let window_height = r1.get_screen_height();
        let frame_time = frame_start.elapsed();

        // Collect timing data
        transform_times.push(transform_time.as_micros() as f64);
        triangle_times.push(triangle_time.as_micros() as f64);
        frame_times.push(frame_time.as_micros() as f64);
        if let Some(b) = &bench {
            let us = |d: std::time::Duration| d.as_nanos() as f64 / 1000.0;
            bench_log.record(b, frame_times.len() - 1, us(transform_time), us(triangle_time), us(frame_time), screenspacetriangles.len());
            if frame_times.len() >= b.total_frames() {
                break;
            }
        }

        let mut d = r1.begin_drawing(&thread);
        d.clear_background(raylib::prelude::Color::BLACK);
        d.draw_texture_pro(
            &texture,
            raylib::prelude::Rectangle { x: 0.0, y: 0.0, width: resolution.x, height: resolution.y},
            raylib::prelude::Rectangle { x: 0.0, y: 0.0, width: window_width as f32, height: window_height as f32 },
            raylib::prelude::Vector2 { x: 0.0, y: 0.0 },
            0.0,
            raylib::prelude::Color::WHITE
        );
        // Perf stats
        let fps = d.get_fps();
        d.draw_text(&format!("FPS: {}\nTransform time: {:.2?}\nTriangle time: {:.2?}\nFrame time: {:.2?}", fps, transform_time, triangle_time, frame_time), 10, 10, 20, raylib::prelude::Color::LIME);
    }
    if let Some(b) = &bench {
        bench_log.write_csv(&b.out).expect("failed to write benchmark CSV");
        return;
    }
    use std::env;
    let current_dir = env::current_dir().unwrap();
    plot_all_metrics(&transform_times, &triangle_times, &merge_times, &frame_times, &current_dir.join("performance_metrics.png")).unwrap();
}

fn plot_all_metrics(
    transform_times: &Vec<f64>,
    triangle_times: &Vec<f64>,
    merge_times: &Vec<f64>,
    frame_times: &Vec<f64>,
    filename: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    if transform_times.is_empty() {
        return Err("No data to plot".into());
    }

    let max_time = [transform_times, triangle_times, merge_times, frame_times]
        .iter()
        .flat_map(|v| v.iter())
        .fold(0.0f64, |acc, &x| acc.max(x));

    let root = BitMapBackend::new(filename.to_str().unwrap(), (1200, 800)).into_drawing_area();
    root.fill(&WHITE)?;

    let mut chart = ChartBuilder::on(&root)
        .caption("Performance Metrics Over Time", ("sans-serif", 30))
        .margin(50)
        .x_label_area_size(40)
        .y_label_area_size(60)
        .build_cartesian_2d(0..(transform_times.len() as i32), 0.0..max_time)?;

    chart
        .configure_mesh()
        .x_desc("Frame")
        .y_desc("Time (μs)")
        .draw()?;

    let series_data = [
        (transform_times, &BLUE, "Transform"),
        (triangle_times, &RED, "Triangle"),
        (merge_times, &GREEN, "Merge"),
        (frame_times, &MAGENTA, "Frame"),
    ];

    for (times, color, label) in series_data {
        chart
            .draw_series(LineSeries::new(
                times.iter().enumerate().map(|(i, &v)| (i as i32, v)),
                color,
            ))?
            .label(label)
            .legend(move |(x, y)| PathElement::new(vec![(x, y), (x + 10, y)], color));
    }

    chart
        .configure_series_labels()
        .background_style(&RGBAColor(255, 255, 255, 0.8))
        .border_style(&BLACK)
        .draw()?;

    println!("Successfully saved {}", filename.display());
    Ok(())
}