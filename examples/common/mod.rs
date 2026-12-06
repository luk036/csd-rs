//! Small helpers shared by the CSD example programs.
//!
//! The examples mirror the Python demos in `csdigit/examples` and the C++
//! ports in `csd-cpp/examples`: they print an analysis, emit synthesizable
//! Verilog, and optionally simulate it with Icarus Verilog when
//! `iverilog`/`vvp` are on the `PATH`.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Count the non-zero digits of a CSD string.
pub fn count_nnz(csd: &str) -> u32 {
    csd.bytes().filter(|c| matches!(c, b'+' | b'-')).count() as u32
}

/// Write a text file, returning any I/O error to the caller.
pub fn write_file(path: &Path, contents: &str) -> std::io::Result<()> {
    fs::write(path, contents)
}

/// Check whether an executable is available on the `PATH`.
fn tool_available(name: &str) -> bool {
    matches!(
        Command::new(name).arg("-V").output(),
        Ok(output) if output.status.success()
    )
}

/// Compile and run a testbench with Icarus Verilog when available.
///
/// * `dut` - path to the generated design
/// * `testbench` - path to the generated testbench
/// * `use_top` - pass `-s tb` so Icarus picks the `tb` module
///
/// Returns `true` when the simulation passed or could not be run.
pub fn simulate(dut: &Path, testbench: &Path, use_top: bool) -> bool {
    if !tool_available("iverilog") || !tool_available("vvp") {
        println!("iverilog/vvp not found - generated Verilog was not simulated.");
        return true;
    }

    let tmp = std::env::temp_dir().join("csd_example_sim");
    if let Err(err) = fs::create_dir_all(&tmp) {
        println!("cannot create temporary directory: {err}");
        return false;
    }
    let binary = tmp.join("sim.out");

    let mut compile = Command::new("iverilog");
    compile.arg("-g2012");
    if use_top {
        compile.args(["-s", "tb"]);
    }
    let compiled = matches!(
        compile
            .arg("-o")
            .arg(&binary)
            .arg(dut)
            .arg(testbench)
            .status(),
        Ok(status) if status.success()
    );

    let passed = if compiled {
        matches!(
            Command::new("vvp").arg(&binary).status(),
            Ok(status) if status.success()
        )
    } else {
        false
    };

    let _ = fs::remove_dir_all(&tmp);
    passed
}
