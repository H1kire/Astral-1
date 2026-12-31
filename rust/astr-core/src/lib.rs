#[cfg(target_arch = "wasm32")]
use js_sys::{Float32Array, Object, Reflect, Uint32Array};
use wasm_bindgen::prelude::*;

pub const ASTR_ABI_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug)]
pub struct EffectSettings {
    pub starfield_enabled: bool,
    pub starfield_density: f32,
    pub starfield_brightness: f32,
    pub exposure: f32,
}

impl Default for EffectSettings {
    fn default() -> Self {
        Self { starfield_enabled: true, starfield_density: 1.0, starfield_brightness: 0.8, exposure: 1.0 }
    }
}

impl EffectSettings {
    pub fn normalized(mut self) -> Self {
        self.starfield_density = finite_clamp(self.starfield_density, 0.0, 4.0, 1.0);
        self.starfield_brightness = finite_clamp(self.starfield_brightness, 0.0, 3.0, 0.8);
        self.exposure = finite_clamp(self.exposure, 0.05, 8.0, 1.0);
        self
    }
}

fn finite_clamp(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() { value.clamp(min, max) } else { fallback }
}

fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add((z as u32).wrapping_mul(2_147_483_647))
        .wrapping_add(seed);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) as f64 / u32::MAX as f64) as f32
}

fn smooth(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }

fn noise3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let iz = z.floor() as i32;
    let fx = smooth(x - ix as f32);
    let fy = smooth(y - iy as f32);
    let fz = smooth(z - iz as f32);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let a = lerp(hash3(ix, iy, iz, seed), hash3(ix + 1, iy, iz, seed), fx);
    let b = lerp(hash3(ix, iy + 1, iz, seed), hash3(ix + 1, iy + 1, iz, seed), fx);
    let c = lerp(hash3(ix, iy, iz + 1, seed), hash3(ix + 1, iy, iz + 1, seed), fx);
    let d = lerp(hash3(ix, iy + 1, iz + 1, seed), hash3(ix + 1, iy + 1, iz + 1, seed), fx);
    lerp(lerp(a, b, fy), lerp(c, d, fy), fz) * 2.0 - 1.0
}

fn fbm(x: f32, y: f32, z: f32, seed: u32, octaves: usize) -> f32 {
    let mut sum = 0.0;
    let mut amplitude = 0.5;
    let mut norm = 0.0;
    let mut frequency = 1.0;
    for octave in 0..octaves {
        sum += noise3(x * frequency, y * frequency, z * frequency, seed.wrapping_add(octave as u32 * 1013)) * amplitude;
        norm += amplitude;
        amplitude *= 0.5;
        frequency *= 2.03;
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

fn crater_field(direction: [f32; 3], seed: u32, family: u8) -> f32 {
    let count: u32 = if family == 1 { 56 } else if family == 0 { 32 } else { 14 };
    let mut value = 0.0_f32;
    for index in 0..count {
        let s = seed.wrapping_add(index.wrapping_mul(0x9e37_79b9));
        let z = hash3(index as i32, 17, 3, s) * 2.0 - 1.0;
        let angle = hash3(index as i32, 29, 7, s) * std::f32::consts::TAU;
        let radial = (1.0 - z * z).max(0.0).sqrt();
        let center = [radial * angle.cos(), z, radial * angle.sin()];
        let dot = (direction[0] * center[0] + direction[1] * center[1] + direction[2] * center[2]).clamp(-1.0, 1.0);
        let angular_distance = (2.0 * (1.0 - dot)).max(0.0).sqrt();
        let radius = 0.025 + hash3(index as i32, 41, 11, s) * 0.095;
        let q = angular_distance / radius;
        if q < 1.25 {
            let depth = 0.00045 + hash3(index as i32, 53, 13, s) * 0.0011;
            if q < 1.0 {
                let bowl = 1.0 - q * q;
                value -= depth * bowl * bowl;
            } else {
                let rim = (-(q - 1.04).powi(2) / 0.006).exp();
                value += depth * 0.22 * rim;
            }
        }
    }
    value
}

fn terrain_base_height(direction: [f32; 3], seed: u32, family: u8) -> f32 {
    if family >= 3 { return 0.0; }
    let broad = fbm(direction[0] * 3.0, direction[1] * 3.0, direction[2] * 3.0, seed, 4);
    let detail = fbm(direction[0] * 17.0, direction[1] * 17.0, direction[2] * 17.0, seed.wrapping_add(71), 3);
    let ridge_noise = fbm(direction[0] * 8.0, direction[1] * 8.0, direction[2] * 8.0, seed.wrapping_add(149), 3);
    let ridges = 1.0 - ridge_noise.abs();
    let amplitude = match family { 1 => 0.0032, 2 => 0.0008, _ => 0.0022 };
    amplitude * (broad * 0.55 + detail * 0.18 + (ridges - 0.5) * 0.10)
}

fn terrain_height(direction: [f32; 3], seed: u32, family: u8) -> f32 {
    if family >= 3 { return 0.0; }
    terrain_base_height(direction, seed, family) + crater_field(direction, seed.wrapping_add(0x51ed), family)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn terrain_normal(direction: [f32; 3], seed: u32, family: u8) -> [f32; 3] {
    if family >= 3 { return direction; }
    // Estimate the tangent-space height gradient in Rust so relief affects
    // lighting as well as the silhouette, without a JS-side normal pass.
    let reference = if direction[1].abs() < 0.85 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let tangent_u = normalize(cross(reference, direction));
    let tangent_v = normalize(cross(direction, tangent_u));
    let epsilon = 0.003;
    let sample = |tangent: [f32; 3], sign: f32| {
        let offset = [
            direction[0] + tangent[0] * epsilon * sign,
            direction[1] + tangent[1] * epsilon * sign,
            direction[2] + tangent[2] * epsilon * sign,
        ];
        terrain_base_height(normalize(offset), seed, family)
    };
    let gradient_u = (sample(tangent_u, 1.0) - sample(tangent_u, -1.0)) / (2.0 * epsilon);
    let gradient_v = (sample(tangent_v, 1.0) - sample(tangent_v, -1.0)) / (2.0 * epsilon);
    normalize([
        direction[0] - tangent_u[0] * gradient_u - tangent_v[0] * gradient_v,
        direction[1] - tangent_u[1] * gradient_u - tangent_v[1] * gradient_v,
        direction[2] - tangent_u[2] * gradient_u - tangent_v[2] * gradient_v,
    ])
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    [v[0] / length, v[1] / length, v[2] / length]
}

fn generate_buffers(level: u8, seed: u32, family: u8) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<u32>) {
    // Cube-sphere topology avoids the severe polar stretching of a UV sphere.
    // A single uniform level per body has crack-free edges between its six faces.
    let resolution = [8_u32, 16, 32, 64, 128][level.min(4) as usize];
    let vertices_per_face = (resolution + 1) * (resolution + 1);
    let mut positions = Vec::with_capacity((vertices_per_face * 18) as usize);
    let mut normals = Vec::with_capacity((vertices_per_face * 18) as usize);
    let mut uvs = Vec::with_capacity((vertices_per_face * 12) as usize);
    let mut indices = Vec::with_capacity((resolution * resolution * 36) as usize);
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    for (face_index, (normal, axis_u, axis_v)) in faces.iter().enumerate() {
        let base = (face_index as u32) * vertices_per_face;
        for y in 0..=resolution {
            let v = y as f32 / resolution as f32 * 2.0 - 1.0;
            for x in 0..=resolution {
                let u = x as f32 / resolution as f32 * 2.0 - 1.0;
                let cube = [
                    normal[0] + axis_u[0] * u + axis_v[0] * v,
                    normal[1] + axis_u[1] * u + axis_v[1] * v,
                    normal[2] + axis_u[2] * u + axis_v[2] * v,
                ];
                let direction = normalize(cube);
                let height = terrain_height(direction, seed, family);
                let radius = 1.0 + height;
                let px = direction[0] * radius;
                let py = direction[1] * radius;
                let pz = direction[2] * radius;
                positions.extend_from_slice(&[px, py, pz]);
                let surface_normal = terrain_normal(direction, seed, family);
                normals.extend_from_slice(&surface_normal);
                let longitude = pz.atan2(px) / std::f32::consts::TAU + 0.5;
                let latitude = py.clamp(-1.0, 1.0).asin() / std::f32::consts::PI + 0.5;
                uvs.extend_from_slice(&[longitude, latitude]);
            }
        }
        for y in 0..resolution {
            for x in 0..resolution {
                let a = base + y * (resolution + 1) + x;
                let b = a + 1;
                let c = a + resolution + 1;
                let d = c + 1;
                indices.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }
    }
    // Unwrap every triangle independently. A cube-sphere face can cross the
    // longitude discontinuity at different U values near the poles, so per-quad
    // thresholding is insufficient. Duplicate only vertices whose wrapped U changes.
    for triangle in indices.chunks_exact_mut(3) {
        let original = [
            uvs[triangle[0] as usize * 2],
            uvs[triangle[1] as usize * 2],
            uvs[triangle[2] as usize * 2],
        ];
        let mut best = original;
        let mut best_span = f32::INFINITY;
        for anchor in 0..3 {
            let candidate = original.map(|u| u + (original[anchor] - u).round());
            let min_u = candidate.iter().copied().fold(f32::INFINITY, f32::min);
            let max_u = candidate.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            if max_u - min_u < best_span {
                best_span = max_u - min_u;
                best = candidate;
            }
        }
        for corner in 0..3 {
            if (best[corner] - original[corner]).abs() > 1e-6 {
                let source = triangle[corner] as usize;
                let p = [positions[source * 3], positions[source * 3 + 1], positions[source * 3 + 2]];
                let n = [normals[source * 3], normals[source * 3 + 1], normals[source * 3 + 2]];
                let v = uvs[source * 2 + 1];
                let duplicate = (positions.len() / 3) as u32;
                positions.extend_from_slice(&p);
                normals.extend_from_slice(&n);
                uvs.extend_from_slice(&[best[corner], v]);
                triangle[corner] = duplicate;
            }
        }
    }
    (positions, normals, uvs, indices)
}


fn generate_tile_buffers(face_index: u8, level: u8, tile_x: u8, tile_y: u8, tiles_per_face: u8, seed: u32, family: u8) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<u32>) {
    let resolution = [8_u32, 16, 32, 64, 128][level.min(4) as usize];
    let tiles = (tiles_per_face as u32).clamp(1, 16);
    let tx = (tile_x as u32).min(tiles - 1);
    let ty = (tile_y as u32).min(tiles - 1);
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let (normal, axis_u, axis_v) = faces[face_index.min(5) as usize];
    let vertex_count = (resolution + 1) * (resolution + 1);
    let mut positions = Vec::with_capacity((vertex_count * 3) as usize);
    let mut normals = Vec::with_capacity((vertex_count * 3) as usize);
    let mut uvs = Vec::with_capacity((vertex_count * 2) as usize);
    let mut indices = Vec::with_capacity((resolution * resolution * 6) as usize);
    for y in 0..=resolution {
        let v = ((ty as f32 + y as f32 / resolution as f32) / tiles as f32) * 2.0 - 1.0;
        for x in 0..=resolution {
            let u = ((tx as f32 + x as f32 / resolution as f32) / tiles as f32) * 2.0 - 1.0;
            let direction = normalize([
                normal[0] + axis_u[0] * u + axis_v[0] * v,
                normal[1] + axis_u[1] * u + axis_v[1] * v,
                normal[2] + axis_u[2] * u + axis_v[2] * v,
            ]);
            let radius = 1.0 + terrain_height(direction, seed, family);
            positions.extend_from_slice(&[direction[0] * radius, direction[1] * radius, direction[2] * radius]);
            normals.extend_from_slice(&terrain_normal(direction, seed, family));
            let longitude = direction[2].atan2(direction[0]) / std::f32::consts::TAU + 0.5;
            let latitude = direction[1].clamp(-1.0, 1.0).asin() / std::f32::consts::PI + 0.5;
            uvs.extend_from_slice(&[longitude, latitude]);
        }
    }
    for y in 0..resolution {
        for x in 0..resolution {
            let a = y * (resolution + 1) + x;
            let b = a + 1;
            let c = a + resolution + 1;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }

    // Add inward skirts around each tile edge. Adjacent tiles may use different
    // LOD resolutions; the skirts cover the resulting T-junction cracks.
    let mut edges: Vec<Vec<u32>> = Vec::with_capacity(4);
    edges.push((0..=resolution).map(|x| x).collect());
    edges.push((0..=resolution).map(|y| y * (resolution + 1) + resolution).collect());
    edges.push((0..=resolution).map(|x| resolution * (resolution + 1) + (resolution - x)).collect());
    edges.push((0..=resolution).map(|y| (resolution - y) * (resolution + 1)).collect());
    for edge in edges {
        let mut lower = Vec::with_capacity(edge.len());
        for source_index in edge {
            let source = source_index as usize;
            let p = [positions[source * 3], positions[source * 3 + 1], positions[source * 3 + 2]];
            let n = [normals[source * 3], normals[source * 3 + 1], normals[source * 3 + 2]];
            let uv = [uvs[source * 2], uvs[source * 2 + 1]];
            let lower_index = (positions.len() / 3) as u32;
            let length = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-6);
            let skirt_radius = (length - 0.006).max(0.9);
            positions.extend_from_slice(&[p[0] / length * skirt_radius, p[1] / length * skirt_radius, p[2] / length * skirt_radius]);
            normals.extend_from_slice(&n);
            uvs.extend_from_slice(&uv);
            lower.push(lower_index);
        }
        // Double-sided tile materials make the skirt winding robust on all faces.
        // The two triangles form a narrow wall below the terrain edge.
        // Store edge indices in order by reconstructing the source sequence.
        let edge_len = lower.len();
        for i in 0..edge_len.saturating_sub(1) {
            let top_a = match i {
                _ => {
                    let lower_index = lower[i] as usize;
                    // The original edge vertex immediately precedes its skirt copy.
                    // Its coordinates are matched by the copied UV and position.
                    (0..positions.len() / 3).find(|candidate| {
                        *candidate < lower_index
                            && uvs[*candidate * 2] == uvs[lower_index * 2]
                            && uvs[*candidate * 2 + 1] == uvs[lower_index * 2 + 1]
                    }).unwrap_or(0) as u32
                }
            };
            let top_b = {
                let lower_index = lower[i + 1] as usize;
                (0..positions.len() / 3).find(|candidate| {
                    *candidate < lower_index
                        && uvs[*candidate * 2] == uvs[lower_index * 2]
                        && uvs[*candidate * 2 + 1] == uvs[lower_index * 2 + 1]
                }).unwrap_or(0) as u32
            };
            indices.extend_from_slice(&[top_a, top_b, lower[i], top_b, lower[i + 1], lower[i]]);
        }
    }

    // Keep each triangle on one side of the equirectangular longitude seam.
    for triangle in indices.chunks_exact_mut(3) {
        let original = [uvs[triangle[0] as usize * 2], uvs[triangle[1] as usize * 2], uvs[triangle[2] as usize * 2]];
        let mut best = original;
        let mut best_span = f32::INFINITY;
        for anchor in 0..3 {
            let candidate = original.map(|u| u + (original[anchor] - u).round());
            let min_u = candidate.iter().copied().fold(f32::INFINITY, f32::min);
            let max_u = candidate.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            if max_u - min_u < best_span { best_span = max_u - min_u; best = candidate; }
        }
        for corner in 0..3 {
            if (best[corner] - original[corner]).abs() > 1e-6 {
                let source = triangle[corner] as usize;
                let duplicate = (positions.len() / 3) as u32;
                let p = [positions[source * 3], positions[source * 3 + 1], positions[source * 3 + 2]];
                let n = [normals[source * 3], normals[source * 3 + 1], normals[source * 3 + 2]];
                let v = uvs[source * 2 + 1];
                positions.extend_from_slice(&p);
                normals.extend_from_slice(&n);
                uvs.extend_from_slice(&[best[corner], v]);
                triangle[corner] = duplicate;
            }
        }
    }
    (positions, normals, uvs, indices)
}

#[cfg(target_arch = "wasm32")]
fn set_property(object: &Object, key: &str, value: &JsValue) {
    let _ = Reflect::set(object, &JsValue::from_str(key), value);
}

#[wasm_bindgen]
pub fn abi_version() -> u32 { ASTR_ABI_VERSION }

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn generate_lod_mesh(level: u8, seed: u32, family: u8) -> JsValue {
    let (positions, normals, uvs, indices) = generate_buffers(level, seed, family.min(4));
    let object = Object::new();
    let position_array = Float32Array::from(positions.as_slice());
    let normal_array = Float32Array::from(normals.as_slice());
    let index_array = Uint32Array::from(indices.as_slice());
    set_property(&object, "positions", position_array.as_ref());
    let uv_array = Float32Array::from(uvs.as_slice());
    set_property(&object, "normals", normal_array.as_ref());
    set_property(&object, "uvs", uv_array.as_ref());
    set_property(&object, "indices", index_array.as_ref());
    object.into()
}


#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn generate_lod_tile(face: u8, level: u8, tile_x: u8, tile_y: u8, tiles_per_face: u8, seed: u32, family: u8) -> JsValue {
    let (positions, normals, uvs, indices) = generate_tile_buffers(face, level, tile_x, tile_y, tiles_per_face, seed, family.min(4));
    let object = Object::new();
    let position_array = Float32Array::from(positions.as_slice());
    let normal_array = Float32Array::from(normals.as_slice());
    let uv_array = Float32Array::from(uvs.as_slice());
    let index_array = Uint32Array::from(indices.as_slice());
    set_property(&object, "positions", position_array.as_ref());
    set_property(&object, "normals", normal_array.as_ref());
    set_property(&object, "uvs", uv_array.as_ref());
    set_property(&object, "indices", index_array.as_ref());
    object.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_clamped_and_non_finite_values_use_defaults() {
        let settings = EffectSettings { starfield_enabled: true, starfield_density: f32::INFINITY, starfield_brightness: 9.0, exposure: -1.0 }.normalized();
        assert_eq!(settings.starfield_density, 1.0);
        assert_eq!(settings.starfield_brightness, 3.0);
        assert_eq!(settings.exposure, 0.05);
    }

    #[test]
    fn lod_mesh_is_deterministic_and_has_valid_cube_sphere_topology() {
        let (positions_a, normals_a, uvs_a, indices_a) = generate_buffers(2, 12345, 1);
        let (positions_b, normals_b, uvs_b, indices_b) = generate_buffers(2, 12345, 1);
        assert_eq!(positions_a, positions_b);
        assert_eq!(normals_a, normals_b);
        assert_eq!(uvs_a, uvs_b);
        assert_eq!(indices_a, indices_b);
        assert_eq!(uvs_a.len(), positions_a.len() / 3 * 2);
        assert_eq!(positions_a.len() % 3, 0);
        assert_eq!(normals_a.len(), positions_a.len());
        assert!(indices_a.iter().all(|index| (*index as usize) < positions_a.len() / 3));
        assert!(positions_a.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn cube_sphere_uv_triangles_do_not_cross_the_texture_seam() {
        let (_, _, uvs, indices) = generate_buffers(2, 2026, 0);
        for triangle in indices.chunks_exact(3) {
            let values = [uvs[triangle[0] as usize * 2], uvs[triangle[1] as usize * 2], uvs[triangle[2] as usize * 2]];
            let min_u = values.iter().copied().fold(f32::INFINITY, f32::min);
            let max_u = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            assert!(max_u - min_u <= 0.50001, "UV seam crossed without vertex duplication: triangle={:?}, u={:?}", triangle, values);
        }
    }

    #[test]
    fn rocky_terrain_normals_encode_relief_gradients() {
        let (positions, normals, _, _) = generate_buffers(2, 31415, 0);
        let mut has_relief_normal = false;
        for (position, normal) in positions.chunks_exact(3).zip(normals.chunks_exact(3)) {
            let radius = (position[0] * position[0] + position[1] * position[1] + position[2] * position[2]).sqrt();
            let radial_dot = (position[0] * normal[0] + position[1] * normal[1] + position[2] * normal[2]) / radius;
            let normal_length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            assert!((normal_length - 1.0).abs() < 1e-4);
            if radial_dot < 0.99999 { has_relief_normal = true; }
        }
        assert!(has_relief_normal, "rocky terrain normals must follow relief gradients");
    }


    #[test]
    fn lod_tiles_cover_face_and_return_valid_geometry() {
        let mut total = 0usize;
        for tile_y in 0..2 {
            for tile_x in 0..2 {
                let (positions, normals, uvs, indices) = generate_tile_buffers(0, 1, tile_x, tile_y, 2, 77, 0);
                assert_eq!(positions.len(), normals.len());
                assert_eq!(positions.len() / 3 * 2, uvs.len());
                assert!(indices.iter().all(|index| (*index as usize) < positions.len() / 3));
                total += positions.len() / 3;
            }
        }
        assert!(total > 0);
        let (a, _, _, _) = generate_tile_buffers(0, 2, 0, 0, 2, 77, 0);
        let (b, _, _, _) = generate_tile_buffers(0, 2, 0, 0, 2, 0, 0);
        assert_ne!(a, b, "tile geometry must depend on its deterministic seed");
    }

    #[test]
    fn gas_giant_cloud_top_mesh_has_no_solid_terrain_displacement() {
        let (positions, _, _, _) = generate_buffers(1, 9876, 3);
        for vertex in positions.chunks_exact(3) {
            let radius = (vertex[0] * vertex[0] + vertex[1] * vertex[1] + vertex[2] * vertex[2]).sqrt();
            assert!((radius - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn terrain_levels_increase_vertex_density() {
        let low = generate_buffers(0, 42, 0).0.len();
        let high = generate_buffers(4, 42, 0).0.len();
        assert!(high > low * 100);
    }
}
