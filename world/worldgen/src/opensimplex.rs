// worldgen::opensimplex - the one noise of FastNoiseLite that the river network reads: 2D OpenSimplex2S with no fractal and no domain
// warp (GetNoise(x, y) after SetNoiseType(OpenSimplex2S) and SetFrequency), ported from the JavaScript file vendored in ZombieGame
// (public/vendor/terrain/fastnoise-lite/FastNoiseLite.js). The same operations in the same order, so the values agree to the last bit.
// Source: https://github.com/Auburn/FastNoiseLite, version 1.1.1; modified.
//
// FastNoiseLite, MIT License
//
// Copyright(c) 2023 Jordan Peck (jordan.me2@gmail.com)
// Copyright(c) 2023 Contributors
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

const PRIME_X: i32 = 501125321;
const PRIME_Y: i32 = 1136930381;
const SQRT3: f64 = 1.7320508075688772935274463415059;

// _Gradients2D of FastNoiseLite, printed by node from the original module.
const GRADIENTS: [f64; 256] = [
    0.130526192220052, 0.99144486137381, 0.38268343236509, 0.923879532511287, 0.608761429008721, 0.793353340291235, 0.793353340291235, 0.608761429008721,
    0.923879532511287, 0.38268343236509, 0.99144486137381, 0.130526192220051, 0.99144486137381, -0.130526192220051, 0.923879532511287, -0.38268343236509,
    0.793353340291235, -0.60876142900872, 0.608761429008721, -0.793353340291235, 0.38268343236509, -0.923879532511287, 0.130526192220052, -0.99144486137381,
    -0.130526192220052, -0.99144486137381, -0.38268343236509, -0.923879532511287, -0.608761429008721, -0.793353340291235, -0.793353340291235, -0.608761429008721,
    -0.923879532511287, -0.38268343236509, -0.99144486137381, -0.130526192220052, -0.99144486137381, 0.130526192220051, -0.923879532511287, 0.38268343236509,
    -0.793353340291235, 0.608761429008721, -0.608761429008721, 0.793353340291235, -0.38268343236509, 0.923879532511287, -0.130526192220052, 0.99144486137381,
    0.130526192220052, 0.99144486137381, 0.38268343236509, 0.923879532511287, 0.608761429008721, 0.793353340291235, 0.793353340291235, 0.608761429008721,
    0.923879532511287, 0.38268343236509, 0.99144486137381, 0.130526192220051, 0.99144486137381, -0.130526192220051, 0.923879532511287, -0.38268343236509,
    0.793353340291235, -0.60876142900872, 0.608761429008721, -0.793353340291235, 0.38268343236509, -0.923879532511287, 0.130526192220052, -0.99144486137381,
    -0.130526192220052, -0.99144486137381, -0.38268343236509, -0.923879532511287, -0.608761429008721, -0.793353340291235, -0.793353340291235, -0.608761429008721,
    -0.923879532511287, -0.38268343236509, -0.99144486137381, -0.130526192220052, -0.99144486137381, 0.130526192220051, -0.923879532511287, 0.38268343236509,
    -0.793353340291235, 0.608761429008721, -0.608761429008721, 0.793353340291235, -0.38268343236509, 0.923879532511287, -0.130526192220052, 0.99144486137381,
    0.130526192220052, 0.99144486137381, 0.38268343236509, 0.923879532511287, 0.608761429008721, 0.793353340291235, 0.793353340291235, 0.608761429008721,
    0.923879532511287, 0.38268343236509, 0.99144486137381, 0.130526192220051, 0.99144486137381, -0.130526192220051, 0.923879532511287, -0.38268343236509,
    0.793353340291235, -0.60876142900872, 0.608761429008721, -0.793353340291235, 0.38268343236509, -0.923879532511287, 0.130526192220052, -0.99144486137381,
    -0.130526192220052, -0.99144486137381, -0.38268343236509, -0.923879532511287, -0.608761429008721, -0.793353340291235, -0.793353340291235, -0.608761429008721,
    -0.923879532511287, -0.38268343236509, -0.99144486137381, -0.130526192220052, -0.99144486137381, 0.130526192220051, -0.923879532511287, 0.38268343236509,
    -0.793353340291235, 0.608761429008721, -0.608761429008721, 0.793353340291235, -0.38268343236509, 0.923879532511287, -0.130526192220052, 0.99144486137381,
    0.130526192220052, 0.99144486137381, 0.38268343236509, 0.923879532511287, 0.608761429008721, 0.793353340291235, 0.793353340291235, 0.608761429008721,
    0.923879532511287, 0.38268343236509, 0.99144486137381, 0.130526192220051, 0.99144486137381, -0.130526192220051, 0.923879532511287, -0.38268343236509,
    0.793353340291235, -0.60876142900872, 0.608761429008721, -0.793353340291235, 0.38268343236509, -0.923879532511287, 0.130526192220052, -0.99144486137381,
    -0.130526192220052, -0.99144486137381, -0.38268343236509, -0.923879532511287, -0.608761429008721, -0.793353340291235, -0.793353340291235, -0.608761429008721,
    -0.923879532511287, -0.38268343236509, -0.99144486137381, -0.130526192220052, -0.99144486137381, 0.130526192220051, -0.923879532511287, 0.38268343236509,
    -0.793353340291235, 0.608761429008721, -0.608761429008721, 0.793353340291235, -0.38268343236509, 0.923879532511287, -0.130526192220052, 0.99144486137381,
    0.130526192220052, 0.99144486137381, 0.38268343236509, 0.923879532511287, 0.608761429008721, 0.793353340291235, 0.793353340291235, 0.608761429008721,
    0.923879532511287, 0.38268343236509, 0.99144486137381, 0.130526192220051, 0.99144486137381, -0.130526192220051, 0.923879532511287, -0.38268343236509,
    0.793353340291235, -0.60876142900872, 0.608761429008721, -0.793353340291235, 0.38268343236509, -0.923879532511287, 0.130526192220052, -0.99144486137381,
    -0.130526192220052, -0.99144486137381, -0.38268343236509, -0.923879532511287, -0.608761429008721, -0.793353340291235, -0.793353340291235, -0.608761429008721,
    -0.923879532511287, -0.38268343236509, -0.99144486137381, -0.130526192220052, -0.99144486137381, 0.130526192220051, -0.923879532511287, 0.38268343236509,
    -0.793353340291235, 0.608761429008721, -0.608761429008721, 0.793353340291235, -0.38268343236509, 0.923879532511287, -0.130526192220052, 0.99144486137381,
    0.38268343236509, 0.923879532511287, 0.923879532511287, 0.38268343236509, 0.923879532511287, -0.38268343236509, 0.38268343236509, -0.923879532511287,
    -0.38268343236509, -0.923879532511287, -0.923879532511287, -0.38268343236509, -0.923879532511287, 0.38268343236509, -0.38268343236509, 0.923879532511287,
];

#[derive(Clone, Copy)]
pub struct Simplex {
    pub seed: i32,
    pub frequency: f64,
}

// The hash and gradient of one lattice corner (_GradCoordR2).
fn grad(seed: i32, x_primed: i32, y_primed: i32, xd: f64, yd: f64) -> f64 {
    let mut hash = (seed ^ x_primed ^ y_primed).wrapping_mul(0x27d4eb2d);
    hash ^= hash >> 15;
    hash &= 127 << 1;
    xd * GRADIENTS[hash as usize] + yd * GRADIENTS[(hash | 1) as usize]
}

impl Simplex {
    pub fn new(seed: i32, frequency: f64) -> Simplex {
        Simplex { seed: seed, frequency: frequency }
    }

    // GetNoise(x, y): frequency, then the skew of TransformNoiseCoordinate, then _SingleOpenSimplex2SR2.
    pub fn noise(&self, x_in: f64, y_in: f64) -> f64 {
        let mut x = x_in * self.frequency;
        let mut y = y_in * self.frequency;
        let f2 = 0.5 * (SQRT3 - 1.0);
        let skew = (x + y) * f2;
        x += skew;
        y += skew;
        let seed = self.seed;
        let g2 = (3.0 - SQRT3) / 6.0;
        let fi = x.floor();
        let fj = y.floor();
        let xi = x - fi;
        let yi = y - fj;
        let i = ((fi as i64) as i32).wrapping_mul(PRIME_X);
        let j = ((fj as i64) as i32).wrapping_mul(PRIME_Y);
        let i1 = i.wrapping_add(PRIME_X);
        let j1 = j.wrapping_add(PRIME_Y);
        let t = (xi + yi) * g2;
        let x0 = xi - t;
        let y0 = yi - t;
        let a0 = 2.0 / 3.0 - x0 * x0 - y0 * y0;
        let mut value = a0 * a0 * (a0 * a0) * grad(seed, i, j, x0, y0);
        let a1 = 2.0 * (1.0 - 2.0 * g2) * (1.0 / g2 - 2.0) * t + (-2.0 * (1.0 - 2.0 * g2) * (1.0 - 2.0 * g2) + a0);
        let x1 = x0 - (1.0 - 2.0 * g2);
        let y1 = y0 - (1.0 - 2.0 * g2);
        value += a1 * a1 * (a1 * a1) * grad(seed, i1, j1, x1, y1);
        let xmyi = xi - yi;
        if t > g2 {
            if xi + xmyi > 1.0 {
                let x2 = x0 + (3.0 * g2 - 2.0);
                let y2 = y0 + (3.0 * g2 - 1.0);
                let a2 = 2.0 / 3.0 - x2 * x2 - y2 * y2;
                if a2 > 0.0 {
                    value += a2 * a2 * (a2 * a2) * grad(seed, i.wrapping_add(PRIME_X.wrapping_shl(1)), j.wrapping_add(PRIME_Y), x2, y2);
                }
            } else {
                let x2 = x0 + g2;
                let y2 = y0 + (g2 - 1.0);
                let a2 = 2.0 / 3.0 - x2 * x2 - y2 * y2;
                if a2 > 0.0 {
                    value += a2 * a2 * (a2 * a2) * grad(seed, i, j.wrapping_add(PRIME_Y), x2, y2);
                }
            }
            if yi - xmyi > 1.0 {
                let x3 = x0 + (3.0 * g2 - 1.0);
                let y3 = y0 + (3.0 * g2 - 2.0);
                let a3 = 2.0 / 3.0 - x3 * x3 - y3 * y3;
                if a3 > 0.0 {
                    value += a3 * a3 * (a3 * a3) * grad(seed, i.wrapping_add(PRIME_X), j.wrapping_add(PRIME_Y.wrapping_shl(1)), x3, y3);
                }
            } else {
                let x3 = x0 + (g2 - 1.0);
                let y3 = y0 + g2;
                let a3 = 2.0 / 3.0 - x3 * x3 - y3 * y3;
                if a3 > 0.0 {
                    value += a3 * a3 * (a3 * a3) * grad(seed, i.wrapping_add(PRIME_X), j, x3, y3);
                }
            }
        } else {
            if xi + xmyi < 0.0 {
                let x2 = x0 + (1.0 - g2);
                let y2 = y0 - g2;
                let a2 = 2.0 / 3.0 - x2 * x2 - y2 * y2;
                if a2 > 0.0 {
                    value += a2 * a2 * (a2 * a2) * grad(seed, i.wrapping_sub(PRIME_X), j, x2, y2);
                }
            } else {
                let x2 = x0 + (g2 - 1.0);
                let y2 = y0 + g2;
                let a2 = 2.0 / 3.0 - x2 * x2 - y2 * y2;
                if a2 > 0.0 {
                    value += a2 * a2 * (a2 * a2) * grad(seed, i.wrapping_add(PRIME_X), j, x2, y2);
                }
            }
            if yi < xmyi {
                let x2 = x0 - g2;
                let y2 = y0 - (g2 - 1.0);
                let a2 = 2.0 / 3.0 - x2 * x2 - y2 * y2;
                if a2 > 0.0 {
                    value += a2 * a2 * (a2 * a2) * grad(seed, i, j.wrapping_sub(PRIME_Y), x2, y2);
                }
            } else {
                let x2 = x0 + g2;
                let y2 = y0 + (g2 - 1.0);
                let a2 = 2.0 / 3.0 - x2 * x2 - y2 * y2;
                if a2 > 0.0 {
                    value += a2 * a2 * (a2 * a2) * grad(seed, i, j.wrapping_add(PRIME_Y), x2, y2);
                }
            }
        }
        value * 18.24196194486065
    }
}
