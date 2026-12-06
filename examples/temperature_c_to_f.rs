//! CSD multiplier demo: Celsius to Fahrenheit for an air-conditioner display.
//!
//! This is the Rust port of `csdigit/examples/temperature_c_to_f.py` and
//! `csd-cpp/examples/temperature_c_to_f.cpp`.
//!
//! The display shows integer degrees Fahrenheit:
//!
//! ```text
//! F = round(9/5 * C + 32)
//! ```
//!
//! A CSD constant multiplier computes `a * x` from `x <<< p` terms, where the
//! constant `a` has only `nnz` non-zero digits (`nnz - 1` adders). Since
//! `9/5 = 1.8` is not a dyadic rational, the demo searches for a fixed-point
//! approximation `a / 2**k` and then emits
//!
//! ```text
//! F = (a * C + 32 * 2**k + 2**(k-1)) >> k
//! ```
//!
//! using [`csd::generate_csd_multiplier`] for `a * C`. The final add folds the
//! `+32` offset and the rounding term into one constant.
//!
//! Run with:
//!
//! ```bash
//! cargo run --example temperature_c_to_f -- [output-directory]
//! ```
//!
//! It prints the nnz sweep, writes `temperature_c_to_f.v` and
//! `temperature_c_to_f_tb.v` into the output directory (the current directory
//! by default), and simulates the testbench with Icarus Verilog when
//! `iverilog`/`vvp` are available.

mod common;

use std::collections::BTreeMap;
use std::error::Error;
use std::io::Write;
use std::path::{Path, PathBuf};

use csd::csd_multiplier::CsdMultiplierError;
use csd::{generate_csd_multiplier, to_csd_i};

const C_MIN: i32 = -9;
const C_MAX: i32 = 30;
const MAX_NNZ: u32 = 6;
const K_MAX: i32 = 12;
const SEARCH_WINDOW: i32 = 64;
const INPUT_WIDTH: i32 = 8;
const READINGS: i32 = C_MAX - C_MIN + 1;

/// One candidate fixed-point approximation of 9/5.
#[derive(Clone, Debug)]
struct Approximation {
    budget: u32,
    coefficient: i32,
    scale: i32,
    csd: String,
    max_error: f64,
    mismatches: u32,
}

struct SearchResult {
    exact: BTreeMap<u32, Approximation>,
    best_effort: BTreeMap<u32, Approximation>,
}

/// Return the correctly rounded Fahrenheit reading.
fn ideal_display(celsius: i32) -> i32 {
    (18 * celsius + 325) / 10
}

/// Floor division by a power of two (matches Python's `>>`).
fn asr(numerator: i32, scale: i32) -> i32 {
    let divisor = 1i32 << scale;
    if numerator >= 0 {
        numerator / divisor
    } else {
        -((-numerator + divisor - 1) / divisor)
    }
}

/// Evaluate the fixed-point datapath built by the generated Verilog.
fn hardware_display(celsius: i32, coefficient: i32, scale: i32) -> i32 {
    let offset = 32 * (1i32 << scale) + if scale != 0 { 1 << (scale - 1) } else { 0 };
    asr(coefficient * celsius + offset, scale)
}

/// Measure an approximation against the ideal display.
fn evaluate(coefficient: i32, scale: i32) -> (f64, u32) {
    let ratio = f64::from(coefficient) / f64::from(1i32 << scale);
    let mut max_error = 0.0_f64;
    let mut mismatches = 0u32;

    for celsius in C_MIN..=C_MAX {
        max_error = max_error.max((ratio * f64::from(celsius) - 1.8 * f64::from(celsius)).abs());
        if hardware_display(celsius, coefficient, scale) != ideal_display(celsius) {
            mismatches += 1;
        }
    }

    (max_error, mismatches)
}

/// Sweep scale and coefficient for every nnz budget.
fn search() -> SearchResult {
    let mut result = SearchResult {
        exact: BTreeMap::new(),
        best_effort: BTreeMap::new(),
    };

    for budget in 1..=MAX_NNZ {
        let mut exact_candidate: Option<Approximation> = None;
        let mut effort_candidate: Option<Approximation> = None;

        for scale in 0..=K_MAX {
            let target = 1.8 * f64::from(1i32 << scale);
            let rounded = target.round() as i32;
            let low = 1.max(rounded - SEARCH_WINDOW);
            let high = rounded + SEARCH_WINDOW;

            for coefficient in low..=high {
                let csd = to_csd_i(coefficient);
                if common::count_nnz(&csd) > budget {
                    continue;
                }

                let (max_error, mismatches) = evaluate(coefficient, scale);
                let candidate = Approximation {
                    budget,
                    coefficient,
                    scale,
                    csd,
                    max_error,
                    mismatches,
                };

                let better_exact = mismatches == 0
                    && match &exact_candidate {
                        None => true,
                        Some(current) => {
                            (max_error, scale, coefficient)
                                < (current.max_error, current.scale, current.coefficient)
                        }
                    };
                if better_exact {
                    exact_candidate = Some(candidate.clone());
                }

                let better_effort = match &effort_candidate {
                    None => true,
                    Some(current) => {
                        (mismatches, max_error, scale, coefficient)
                            < (
                                current.mismatches,
                                current.max_error,
                                current.scale,
                                current.coefficient,
                            )
                    }
                };
                if better_effort {
                    effort_candidate = Some(candidate);
                }
            }
        }

        if let Some(candidate) = exact_candidate {
            result.exact.insert(budget, candidate);
        }
        if let Some(candidate) = effort_candidate {
            result.best_effort.insert(budget, candidate);
        }
    }

    result
}

/// Build the multiplier plus the temperature converter top module.
fn build_verilog(approx: &Approximation) -> Result<String, CsdMultiplierError> {
    let max_power = approx.csd.len() - 1;
    let multiplier = generate_csd_multiplier(&approx.csd, INPUT_WIDTH as usize, max_power)?;
    let product_width = INPUT_WIDTH as usize + max_power;
    let offset = 32 * (1i32 << approx.scale)
        + if approx.scale != 0 {
            1 << (approx.scale - 1)
        } else {
            0
        };

    let top = format!(
        "
module temperature_c_to_f (
    input  signed [{}:0] celsius,
    output signed [7:0] fahrenheit
);

    wire signed [{}:0] product;
    csd_multiplier mul (.x(celsius), .result(product));

    // 32 * 2**k (the +32 offset) plus 2**(k-1) (round to nearest)
    localparam signed [15:0] OFFSET = 16'sd{};
    wire signed [15:0] rounded = product + OFFSET;

    assign fahrenheit = rounded >>> {};
endmodule
",
        INPUT_WIDTH - 1,
        product_width - 1,
        offset,
        approx.scale
    );

    Ok(format!("{multiplier}{top}"))
}

/// Build a self-checking testbench for the whole Celsius range.
fn build_testbench() -> String {
    format!(
        "
module tb;
    reg signed [{}:0] celsius;
    wire signed [7:0] fahrenheit;
    integer i;
    integer expected;
    integer errors;

    temperature_c_to_f dut (.celsius(celsius), .fahrenheit(fahrenheit));

    initial begin
        errors = 0;
        for (i = {}; i <= {}; i = i + 1) begin
            celsius = i;
            #1;
            expected = (18 * i + 325) / 10;
            if (fahrenheit !== expected) begin
                errors = errors + 1;
                $display(\"MISMATCH c=%0d f=%0d expected=%0d\", celsius, fahrenheit, expected);
            end
        end
        if (errors == 0)
            $display(\"PASS: all {} readings match round(9/5*C+32)\");
        else
            $fatal(1, \"FAIL: %0d mismatches\", errors);
        $finish;
    end
endmodule
",
        INPUT_WIDTH - 1,
        C_MIN,
        C_MAX,
        READINGS
    )
}

fn print_analysis(result: &SearchResult, chosen: &Approximation) -> Result<(), Box<dyn Error>> {
    println!("Celsius -> Fahrenheit with a CSD constant multiplier");
    println!("input range: {C_MIN} .. {C_MAX} degC,  output: integer degF");
    println!();
    println!("nnz budget | coefficient | scale | CSD          | max |error| | wrong readings");
    println!("-----------+-------------+-------+--------------+-------------+---------------");

    for budget in 1..=MAX_NNZ {
        let exact = result.exact.get(&budget);
        let candidate = exact
            .or_else(|| result.best_effort.get(&budget))
            .ok_or_else(|| format!("no candidate for nnz budget {budget}"))?;
        let label = if exact.is_some() {
            "exact"
        } else {
            "best effort"
        };
        println!(
            "{:>10} | {:>11} | {:>5} | {:<12} | {:>11.6} | {:>2}/40  {}",
            budget,
            candidate.coefficient,
            candidate.scale,
            candidate.csd,
            candidate.max_error,
            candidate.mismatches,
            label
        );
    }

    println!();
    println!(
        "minimum nnz for exact 1 degF display: {} (a={}, k={})",
        chosen.budget, chosen.coefficient, chosen.scale
    );
    println!(
        "  a/2**k = {}/{} = {:.8} (9/5 = 1.8)",
        chosen.coefficient,
        1i32 << chosen.scale,
        f64::from(chosen.coefficient) / f64::from(1i32 << chosen.scale)
    );
    println!(
        "  CSD {}: {} non-zero digits -> {} adders",
        chosen.csd,
        chosen.budget,
        chosen.budget - 1
    );
    let offset = 32 * (1i32 << chosen.scale)
        + if chosen.scale != 0 {
            1 << (chosen.scale - 1)
        } else {
            0
        };
    println!(
        "  datapath: F = ({}*C + {}) >>> {}",
        chosen.coefficient, offset, chosen.scale
    );
    println!(
        "  total adders: {} (multiply) + 1 (offset/rounding) = {}",
        chosen.budget - 1,
        chosen.budget
    );
    println!();

    if chosen.budget > 3 {
        let three = result
            .best_effort
            .get(&3)
            .ok_or("no best-effort candidate for 3 nnz")?;
        println!(
            "for comparison, 3 nnz ({}, {}/{}) misses {}/40 readings by 1 degF",
            three.csd,
            three.coefficient,
            1i32 << three.scale,
            three.mismatches
        );
        println!();
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    let result = search();
    let chosen = result
        .exact
        .values()
        .next()
        .ok_or("the exact-display search found no candidate")?;
    print_analysis(&result, chosen)?;

    std::fs::create_dir_all(&out_dir)?;
    let dut = out_dir.join("temperature_c_to_f.v");
    let testbench = out_dir.join("temperature_c_to_f_tb.v");
    common::write_file(&dut, &build_verilog(chosen)?)?;
    common::write_file(&testbench, &build_testbench())?;
    println!("wrote {} and {}", file_name(&dut), file_name(&testbench));
    std::io::stdout().flush()?;

    std::process::exit(if common::simulate(&dut, &testbench, false) {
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
