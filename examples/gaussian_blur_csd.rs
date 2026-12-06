//! CSD multiplier demo: a separable 7-tap Gaussian blur filter.
//!
//! This is the Rust port of `csdigit/examples/gaussian_blur_csd.py` and
//! `csd-cpp/examples/gaussian_blur_csd.cpp`.
//!
//! The blur kernel is a 7-tap Gaussian with `sigma = 2` and an integer scale of
//! `1024`. The exact kernel is `[72, 134, 195, 222, 195, 134, 72]`; its
//! coefficients sum to 1024. A separable 2D blur applies this 1D kernel
//! horizontally and vertically, so the 1D adder cost is paid twice.
//!
//! For an 8-bit image, the worst-case pre-round output error of a CSD
//! approximation is
//!
//! ```text
//! 255 * max(P, N) / 1024,
//! ```
//!
//! where `P` and `N` are the sums of the positive and negative coefficient
//! errors over the full kernel. The demo searches, within a +/-32 coefficient
//! window around the exact kernel, for the minimum total NNZ under two error
//! targets:
//!
//! * `0.5` LSB: 18 NNZ, worst-case error 0.498 LSB;
//! * `1.0` LSB: 16 NNZ, worst-case error 0.996 LSB.
//!
//! Run with:
//!
//! ```bash
//! cargo run --example gaussian_blur_csd -- [output-directory]
//! ```
//!
//! It writes `gaussian_blur_1d.v` and `gaussian_blur_1d_tb.v` into the output
//! directory (the current directory by default) and simulates them with Icarus
//! Verilog when available.

mod common;

use std::error::Error;
use std::fmt::Write as FmtWrite;
use std::io::Write as IoWrite;
use std::path::{Path, PathBuf};

use csd::csd_multiplier::CsdMultiplierError;
use csd::{generate_csd_multiplier, to_csd_i};

const SCALE: i32 = 1024;
const INPUT_WIDTH: usize = 11;
const SEARCH_WINDOW: i32 = 32;
const EXACT_INDEPENDENT: [i32; 4] = [222, 195, 134, 72];

type Kernel4 = [i32; 4];
type Kernel7 = [i32; 7];
type Pixels = [i32; 7];

/// One symmetric CSD kernel approximation.
///
/// The independent coefficients are `(center, +-1, +-2, +-3)`; the full kernel
/// is `(a3, a2, a1, a0, a1, a2, a3)`.
#[derive(Clone, Debug)]
struct Approximation {
    independent: Kernel4,
    weights: Kernel4,
    positive_error: i32,
    negative_error: i32,
}

impl Approximation {
    /// Return the seven coefficients in image order.
    fn full_kernel(&self) -> Kernel7 {
        full_kernel(&self.independent)
    }

    /// Return the NNZ of the full seven-tap kernel.
    fn total_nnz(&self) -> u32 {
        self.weights[0] as u32
            + 2 * (self.weights[1] as u32 + self.weights[2] as u32 + self.weights[3] as u32)
    }

    /// Return the worst-case pre-round error in output LSBs.
    fn worst_error_lsb(&self) -> f64 {
        255.0 * f64::from(self.positive_error.max(self.negative_error)) / f64::from(SCALE)
    }

    /// Return the adders inside the four coefficient multipliers.
    fn coefficient_adders(&self) -> u32 {
        self.weights.iter().map(|&w| w as u32 - 1).sum()
    }

    /// Return the adders in the symmetric 1D pass.
    fn one_dimensional_adders(&self) -> u32 {
        3 + self.coefficient_adders() + 3 + 1
    }

    /// Return the arithmetic cells in the separable 2D filter.
    fn two_dimensional_adders(&self) -> u32 {
        2 * self.one_dimensional_adders()
    }
}

struct ErrorBound {
    positive: i32,
    negative: i32,
    lsb: f64,
}

/// Expand a symmetric independent kernel to seven taps.
fn full_kernel(independent: &Kernel4) -> Kernel7 {
    [
        independent[3],
        independent[2],
        independent[1],
        independent[0],
        independent[1],
        independent[2],
        independent[3],
    ]
}

/// Compute the exact worst-case convolution error.
fn worst_error_lsb(independent: &Kernel4) -> ErrorBound {
    let d0 = independent[0] - EXACT_INDEPENDENT[0];
    let d1 = independent[1] - EXACT_INDEPENDENT[1];
    let d2 = independent[2] - EXACT_INDEPENDENT[2];
    let d3 = independent[3] - EXACT_INDEPENDENT[3];
    let deltas = [d3, d2, d1, d0, d1, d2, d3];

    let positive: i32 = deltas.iter().filter(|&&d| d > 0).sum();
    let negative: i32 = deltas.iter().filter(|&&d| d < 0).map(|&d| -d).sum();
    ErrorBound {
        positive,
        negative,
        lsb: 255.0 * f64::from(positive.max(negative)) / f64::from(SCALE),
    }
}

/// Return the exact, sum-normalized integer Gaussian kernel.
fn exact_approximation() -> Approximation {
    let weights: Kernel4 =
        std::array::from_fn(|i| common::count_nnz(&to_csd_i(EXACT_INDEPENDENT[i])) as i32);
    Approximation {
        independent: EXACT_INDEPENDENT,
        weights,
        positive_error: 0,
        negative_error: 0,
    }
}

fn better(candidate: &Approximation, current: &Approximation) -> bool {
    (
        candidate.total_nnz(),
        candidate.worst_error_lsb(),
        candidate.independent.as_slice(),
    ) < (
        current.total_nnz(),
        current.worst_error_lsb(),
        current.independent.as_slice(),
    )
}

/// Find the minimum-NNZ kernel under a worst-case error target.
fn search(target_lsb: f64) -> Option<Approximation> {
    let mut best: Option<Approximation> = None;

    for a0 in EXACT_INDEPENDENT[0] - SEARCH_WINDOW..=EXACT_INDEPENDENT[0] + SEARCH_WINDOW {
        for a1 in EXACT_INDEPENDENT[1] - SEARCH_WINDOW..=EXACT_INDEPENDENT[1] + SEARCH_WINDOW {
            for a2 in EXACT_INDEPENDENT[2] - SEARCH_WINDOW..=EXACT_INDEPENDENT[2] + SEARCH_WINDOW {
                let remainder = SCALE - a0 - 2 * a1 - 2 * a2;
                if remainder % 2 != 0 {
                    continue;
                }
                let a3 = remainder / 2;
                if a3 <= 0 || (a3 - EXACT_INDEPENDENT[3]).abs() > SEARCH_WINDOW {
                    continue;
                }

                let independent = [a0, a1, a2, a3];
                let err = worst_error_lsb(&independent);
                if err.lsb >= target_lsb {
                    continue;
                }

                let weights: Kernel4 =
                    std::array::from_fn(|i| common::count_nnz(&to_csd_i(independent[i])) as i32);
                let candidate = Approximation {
                    independent,
                    weights,
                    positive_error: err.positive,
                    negative_error: err.negative,
                };

                let is_better = match &best {
                    None => true,
                    Some(current) => better(&candidate, current),
                };
                if is_better {
                    best = Some(candidate);
                }
            }
        }
    }

    best
}

/// Generate and rename one CSD multiplier module.
fn multiplier_module(coefficient: i32) -> Result<String, CsdMultiplierError> {
    let csd = to_csd_i(coefficient);
    let module = generate_csd_multiplier(&csd, INPUT_WIDTH, csd.len() - 1)?;
    Ok(module.replacen(
        "module csd_multiplier",
        &format!("module csd_mult_{coefficient}"),
        1,
    ))
}

/// Build the symmetric 1D Gaussian filter and its multiplier modules.
fn build_verilog(approx: &Approximation) -> Result<String, CsdMultiplierError> {
    let a0 = approx.independent[0];
    let a1 = approx.independent[1];
    let a2 = approx.independent[2];
    let a3 = approx.independent[3];

    let width_of = |coefficient: i32| INPUT_WIDTH + to_csd_i(coefficient).len() - 1;

    let mut multipliers = String::new();
    for coefficient in [a3, a2, a1, a0] {
        if !multipliers.is_empty() {
            multipliers.push('\n');
        }
        multipliers.push_str(&multiplier_module(coefficient)?);
    }

    let top = format!(
        "
module gaussian_blur_1d (
    input  [7:0] x0, x1, x2, x3, x4, x5, x6,
    output [7:0] y
);
    wire signed [10:0] s3 = x0 + x6;
    wire signed [10:0] s2 = x1 + x5;
    wire signed [10:0] s1 = x2 + x4;
    wire signed [10:0] s0 = x3;

    wire signed [{}:0] p3_raw;
    wire signed [{}:0] p2_raw;
    wire signed [{}:0] p1_raw;
    wire signed [{}:0] p0_raw;

    csd_mult_{a3} m3 (.x(s3), .result(p3_raw));
    csd_mult_{a2} m2 (.x(s2), .result(p2_raw));
    csd_mult_{a1} m1 (.x(s1), .result(p1_raw));
    csd_mult_{a0} m0 (.x(s0), .result(p0_raw));

    wire signed [18:0] p3 = p3_raw;
    wire signed [18:0] p2 = p2_raw;
    wire signed [18:0] p1 = p1_raw;
    wire signed [18:0] p0 = p0_raw;
    wire signed [18:0] total = p3 + p2 + p1 + p0;
    wire signed [18:0] rounded = (total + 19'sd512) >>> 10;

    assign y = rounded[7:0];
endmodule
",
        width_of(a3) - 1,
        width_of(a2) - 1,
        width_of(a1) - 1,
        width_of(a0) - 1,
    );

    Ok(format!("{multipliers}{top}"))
}

/// Evaluate the integer convolution and round to the nearest output.
fn expected_value(kernel: &Kernel7, pixels: &Pixels) -> i32 {
    let sum: i32 = kernel.iter().zip(pixels).map(|(k, p)| *k * *p).sum();
    (sum + SCALE / 2) >> 10
}

/// Minimal CPython-compatible MT19937 (seed 42) for stable vectors.
///
/// `random.Random(42).randrange(256)` uses `getrandbits(9)` with rejection
/// sampling. Reproducing that exactly keeps the generated testbench
/// byte-identical to the Python and C++ demos.
struct PyRandom {
    mt: [u32; 624],
    mti: usize,
}

impl PyRandom {
    fn new(seed: u32) -> Self {
        let mut rng = Self {
            mt: [0u32; 624],
            mti: 624,
        };
        rng.init_by_array(&[seed]);
        rng
    }

    fn init_genrand(&mut self, seed: u32) {
        self.mt[0] = seed;
        for i in 1..624 {
            self.mt[i] = 1_812_433_253u32
                .wrapping_mul(self.mt[i - 1] ^ (self.mt[i - 1] >> 30))
                .wrapping_add(i as u32);
        }
        self.mti = 624;
    }

    fn init_by_array(&mut self, key: &[u32]) {
        self.init_genrand(19_650_218);

        let mut i = 1usize;
        let mut j = 0usize;
        let mut k = 624usize.max(key.len());
        while k != 0 {
            self.mt[i] = (self.mt[i]
                ^ (self.mt[i - 1] ^ (self.mt[i - 1] >> 30)).wrapping_mul(1_664_525))
            .wrapping_add(key[j])
            .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= 624 {
                self.mt[0] = self.mt[623];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
            k -= 1;
        }

        k = 623;
        while k != 0 {
            self.mt[i] = (self.mt[i]
                ^ (self.mt[i - 1] ^ (self.mt[i - 1] >> 30)).wrapping_mul(1_566_083_941))
            .wrapping_sub(i as u32);
            i += 1;
            if i >= 624 {
                self.mt[0] = self.mt[623];
                i = 1;
            }
            k -= 1;
        }

        self.mt[0] = 0x8000_0000;
    }

    fn next_u32(&mut self) -> u32 {
        const MATRIX_A: u32 = 0x9908_b0df;
        const UPPER_MASK: u32 = 0x8000_0000;
        const LOWER_MASK: u32 = 0x7fff_ffff;
        const M: usize = 397;

        if self.mti >= 624 {
            for kk in 0..(624 - M) {
                let y = (self.mt[kk] & UPPER_MASK) | (self.mt[kk + 1] & LOWER_MASK);
                self.mt[kk] = self.mt[kk + M] ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 };
            }
            for kk in (624 - M)..623 {
                let y = (self.mt[kk] & UPPER_MASK) | (self.mt[kk + 1] & LOWER_MASK);
                self.mt[kk] =
                    self.mt[kk - (624 - M)] ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 };
            }
            let y = (self.mt[623] & UPPER_MASK) | (self.mt[0] & LOWER_MASK);
            self.mt[623] = self.mt[M - 1] ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 };
            self.mti = 0;
        }

        let mut y = self.mt[self.mti];
        self.mti += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    /// Equivalent to Python's `random.randrange(256)`.
    fn randrange_256(&mut self) -> i32 {
        loop {
            let r = self.next_u32() >> 23; // getrandbits(9)
            if r < 256 {
                return r as i32;
            }
        }
    }
}

/// Return edge cases and deterministic random 8-bit vectors.
fn test_vectors() -> Vec<Pixels> {
    let mut vectors = vec![
        [0, 0, 0, 0, 0, 0, 0],
        [255, 255, 255, 255, 255, 255, 255],
        [128, 128, 128, 128, 128, 128, 128],
        [0, 255, 0, 255, 0, 255, 0],
        [255, 0, 255, 0, 255, 0, 255],
        [0, 0, 0, 255, 0, 0, 0],
        [0, 0, 255, 0, 255, 0, 0],
        [255, 0, 0, 0, 0, 0, 255],
    ];

    let mut rng = PyRandom::new(42);
    for _ in 0..24 {
        let mut pixels = [0i32; 7];
        for pixel in &mut pixels {
            *pixel = rng.randrange_256();
        }
        vectors.push(pixels);
    }

    vectors
}

/// Build a self-checking testbench for the 1D filter.
fn build_testbench(approx: &Approximation) -> String {
    let kernel = approx.full_kernel();
    let vectors = test_vectors();

    let mut checks = String::new();
    for pixels in &vectors {
        writeln!(
            checks,
            "        check(8'd{}, 8'd{}, 8'd{}, 8'd{}, 8'd{}, 8'd{}, 8'd{}, 8'd{});",
            pixels[0],
            pixels[1],
            pixels[2],
            pixels[3],
            pixels[4],
            pixels[5],
            pixels[6],
            expected_value(&kernel, pixels)
        )
        .unwrap();
    }

    format!(
        "
module tb;
    reg  [7:0] x0, x1, x2, x3, x4, x5, x6;
    wire [7:0] y;

    gaussian_blur_1d dut (
        .x0(x0), .x1(x1), .x2(x2), .x3(x3),
        .x4(x4), .x5(x5), .x6(x6), .y(y)
    );

    task check;
        input [7:0] v0, v1, v2, v3, v4, v5, v6;
        input [7:0] expected;
        begin
            x0 = v0; x1 = v1; x2 = v2; x3 = v3;
            x4 = v4; x5 = v5; x6 = v6;
            #1;
            if (y !== expected) begin
                $display(\"MISMATCH x=%0d,%0d,%0d,%0d,%0d,%0d,%0d y=%0d expected=%0d\",
                         v0, v1, v2, v3, v4, v5, v6, y, expected);
                $fatal(1, \"Gaussian blur RTL mismatch\");
            end
        end
    endtask

    initial begin
{checks}        $display(\"PASS: all {} vectors match the CSD kernel\");
        $finish;
    end
endmodule
",
        vectors.len()
    )
}

/// Format an array like a Python tuple, e.g. `(222, 195, 134, 72)`.
fn format_tuple(values: &[i32]) -> String {
    let inner = values
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    format!("({inner})")
}

fn print_analysis(exact: &Approximation, one_lsb: &Approximation, half_lsb: &Approximation) {
    let exact_kernel = full_kernel(&EXACT_INDEPENDENT);
    let exact_weights: Kernel7 =
        std::array::from_fn(|i| common::count_nnz(&to_csd_i(exact_kernel[i])) as i32);
    let kernel_sum: i32 = exact_kernel.iter().sum();

    println!("7-tap Gaussian blur: sigma=2.0, scale=1024, 8-bit pixels");
    println!("search window: +/-{SEARCH_WINDOW} coefficients around the exact kernel");
    println!(
        "exact kernel: {}  (sum={kernel_sum})",
        format_tuple(&exact_kernel)
    );
    println!("exact full CSD weights: {}", format_tuple(&exact_weights));
    println!();
    println!(
        "target    coefficients (center first)  weights        NNZ  pre-round err  adders 1D/2D  direct 1D/2D"
    );
    println!(
        "---------+------------------------------+--------------+----+------------+-----------+-------------"
    );

    for (label, approx) in [
        ("exact", exact),
        ("<=1 LSB", one_lsb),
        ("<0.5 LSB", half_lsb),
    ] {
        println!(
            "{:<8} | {:<28} | {:<12} | {:>2} | {:>10.6} | {:>3}/{:<3} | {:>3}/{:<3}",
            label,
            format_tuple(&approx.independent),
            format_tuple(&approx.weights),
            approx.total_nnz(),
            approx.worst_error_lsb(),
            approx.one_dimensional_adders(),
            approx.two_dimensional_adders(),
            approx.total_nnz(),
            2 * approx.total_nnz()
        );
    }

    println!();
    println!(
        "The direct column is the non-symmetric form: coefficient adders + 6 product adds + 1 round."
    );
    println!("The 2D counts exclude line-buffer registers.");

    let half_kernel = half_lsb.full_kernel();
    let observed = test_vectors()
        .iter()
        .map(|pixels| {
            (expected_value(&half_kernel, pixels) - expected_value(&exact_kernel, pixels)).abs()
        })
        .max()
        .unwrap_or(0);
    println!("observed rounded difference vs exact Gaussian on test vectors: {observed} LSB");
    println!(
        "The 0.498 LSB bound is pre-round; near a boundary the rounded result can differ by 1."
    );
    println!();
    println!(
        "chosen RTL: target <0.5 LSB, coefficients {}, NNZ={}, error={:.6} LSB",
        format_tuple(&half_lsb.independent),
        half_lsb.total_nnz(),
        half_lsb.worst_error_lsb()
    );
}

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    let exact = exact_approximation();
    let one_lsb = search(1.0).ok_or("the <=1 LSB kernel search failed")?;
    let half_lsb = search(0.5).ok_or("the <0.5 LSB kernel search failed")?;
    print_analysis(&exact, &one_lsb, &half_lsb);

    std::fs::create_dir_all(&out_dir)?;
    let dut = out_dir.join("gaussian_blur_1d.v");
    let testbench = out_dir.join("gaussian_blur_1d_tb.v");
    common::write_file(&dut, &build_verilog(&half_lsb)?)?;
    common::write_file(&testbench, &build_testbench(&half_lsb))?;
    println!("wrote {} and {}", file_name(&dut), file_name(&testbench));
    std::io::stdout().flush()?;

    std::process::exit(if common::simulate(&dut, &testbench, true) {
        0
    } else {
        1
    });
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
