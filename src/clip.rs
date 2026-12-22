// Module for clipping near geometry and preventing div/0 in projecting triangles into screenspace

use crate::point2d::Point2D;
use crate::point3d::Point3D;
use crate::triangle::Triangle3D;

const NEAR: f32 = 0.1; // Value use to determine the z-depth that is too close

// This function only applies to interpolate a set of point a -> b such that it crosses the near-z plane otherwise it is nonsense
// a and b are corner indices (0, 1, 2) into p, uv and n
fn lerp_clipped_vert(p: [Point3D; 3], uv: [Point2D; 3], n: [Point3D; 3], a: usize, b: usize) -> (Point3D, Point2D, Point3D) {
    let f = (NEAR - p[a].z) / (p[b].z - p[a].z);
    (p[a] + (p[b] - p[a]) * f, uv[a] + (uv[b] - uv[a]) * f, n[a] + (n[b] - n[a]) * f)
}

// Check all vectors a->b b->c c->a for clipping the NEAR-z plane. If the vector crosses the NEAR-z, we replace a point with another on the z-plane.
// This results in either 0, 3, or 4 points being left in front of the NEAR-z plane.
// The fixed sized arrays are then re-packed into individual triangles: 0 points -> 0 triangles, 3 -> 1, 4 -> 2
// p is the triangle's corners relative to the camera, tri supplies the uvs and normals
pub fn clip_near(p: [Point3D; 3], tri: &Triangle3D) -> impl Iterator<Item = Triangle3D> {
    // p is the point of interest, uv is the texture coordinate, n is the normal vector
    let uv = [tri.ta, tri.tb, tri.tc];
    let n = [tri.na, tri.nb, tri.nc];

    // filler values; only out[..len] is meaningful
    let mut out_p = [p[0]; 4];
    let mut out_uv = [tri.ta; 4];
    let mut out_n = [tri.na; 4];
    let mut len = 0;

    for i in 0..3 {
        let (start, end) = (i, (i + 1) % 3);
        let (start_in, end_in) = (p[start].z >= NEAR, p[end].z >= NEAR);
        if start_in { // if the point is good we keep it, we don't care about end_in since it will be covered on the next iteration
            (out_p[len], out_uv[len], out_n[len]) = (p[start], uv[start], n[start]);
            len += 1;
        }
        // Given two points a and b of geometry, we determine the point where it crosses the near-z plane and linearly interpolate the point of intersection
        if start_in != end_in { // only when one end of the vector is crossing the near-z plane we run lerp_clipped_vert
            (out_p[len], out_uv[len], out_n[len]) = lerp_clipped_vert(p, uv, n, start, end);
            len += 1;
        }
    }

    let triangles = match len {
        // fully behind the camera
        0 => [None, None],

        // three points, one triangle
        3 => [
            Some(Triangle3D {
                a: out_p[0], b: out_p[1], c: out_p[2],
                ta: out_uv[0], tb: out_uv[1], tc: out_uv[2],
                na: out_n[0], nb: out_n[1], nc: out_n[2],
                ..*tri
            }),
            None,
        ],

        // four points, split into two triangles
        _ => [
            Some(Triangle3D {
                a: out_p[0], b: out_p[1], c: out_p[2],
                ta: out_uv[0], tb: out_uv[1], tc: out_uv[2],
                na: out_n[0], nb: out_n[1], nc: out_n[2],
                ..*tri
            }),
            Some(Triangle3D {
                a: out_p[0], b: out_p[2], c: out_p[3],
                ta: out_uv[0], tb: out_uv[2], tc: out_uv[3],
                na: out_n[0], nb: out_n[2], nc: out_n[3],
                ..*tri
            }),
        ],
    };

    triangles.into_iter().flatten() // skips the Nones
}