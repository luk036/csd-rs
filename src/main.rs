//! Canonical Signed Digit (CSD) CLI binary.
//!
//! Handles conversion between decimal numbers and CSD representation via command-line interface.
//! CSD uses: '+' for +1, '-' for -1, '0' for 0
//!
//! Original author: Harnesser
//! License: GPL2
use csd::csd::{to_csd, to_csdnnz, to_decimal};

/// CLI result type alias.
pub type CliResult = Result<String, String>;

/// Handle the to_csd command
pub fn handle_to_csd(args: &[String]) -> CliResult {
    if args.len() < 3 {
        return Err("Error: to_csd requires a value".to_string());
    }
    let value: f64 = args[2]
        .parse()
        .map_err(|e| format!("Error parsing value: {}", e))?;
    let places: i32 = if args.len() > 3 {
        args[3].parse().unwrap_or(4)
    } else {
        4
    };
    Ok(to_csd(value, places))
}

/// Handle the to_csdnnz command
pub fn handle_to_csdnnz(args: &[String]) -> CliResult {
    if args.len() < 3 {
        return Err("Error: to_csdnnz requires a value".to_string());
    }
    let value: f64 = args[2]
        .parse()
        .map_err(|e| format!("Error parsing value: {}", e))?;
    let nnz: u32 = if args.len() > 3 {
        args[3].parse().unwrap_or(4)
    } else {
        4
    };
    Ok(to_csdnnz(value, nnz))
}

/// Handle the to_decimal command
pub fn handle_to_decimal(args: &[String]) -> CliResult {
    if args.len() < 3 {
        return Err("Error: to_decimal requires a CSD string".to_string());
    }
    Ok(to_decimal(&args[2]).to_string())
}

/// Usage/help text for the CLI.
fn help_text() -> String {
    "Usage: csd-rs <command> [args]\n       csd-rs [options]\n\nCommands:\n  to_csd <value> [places]    - Convert decimal to CSD\n  to_csdnnz <value> [nnz]    - Convert decimal to CSD with limited non-zeros\n  to_decimal <csd_string>    - Convert CSD to decimal\n\nOptions:\n  -c, --to_csd <value>       - Convert decimal to CSD\n  -f, --to_csdnnz <value>    - Convert decimal to CSD with limited non-zeros\n  -d, --to_decimal <csd>     - Convert CSD to decimal\n  -p, --place <n>            - Number of decimal places (default: 4)\n  -z, --nnz <n>              - Maximum number of non-zero digits (default: 4)\n  -h, --help                 - Show this help\n  -v, --version              - Print the current version number\n\nExamples:\n  csd-rs to_csd 28.5 2\n  csd-rs -c 28.5 -p 2\n  csd-rs -f 28.5 -z 4\n  csd-rs -d '+00-00.+'"
        .to_string()
}

/// Version banner matching the C++ CLI's `-v` output.
fn version_text() -> String {
    format!("csd-rs, version {}", env!("CARGO_PKG_VERSION"))
}

/// Retrieve the value for a command-line flag.
///
/// Supports both `--flag value` and `--flag=value` forms.
fn flag_value<'a>(
    args: &'a [String],
    index: &mut usize,
    flag: &str,
    inline: Option<&'a str>,
) -> Result<&'a str, String> {
    if let Some(value) = inline {
        return Ok(value);
    }
    *index += 1;
    args.get(*index)
        .map(String::as_str)
        .ok_or_else(|| format!("Error: {} requires a value", flag))
}

/// Handle the option-style interface (`-c`, `-f`, `-d`, `-p`, `-z`).
///
/// Mirrors the C++ standalone tool: any combination of conversions may be
/// requested in a single invocation, and the results are printed one per line
/// in the order `to_csd`, `to_csdnnz`, `to_decimal`.
pub fn handle_flags(args: &[String]) -> CliResult {
    let mut places: i32 = 4;
    let mut nnz: u32 = 4;
    let mut to_csd_value: Option<f64> = None;
    let mut to_csdnnz_value: Option<f64> = None;
    let mut decimal_value: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let (flag, inline) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (arg, None),
        };

        match flag {
            "-c" | "--to_csd" => {
                let value = flag_value(args, &mut i, flag, inline)?;
                to_csd_value = Some(
                    value
                        .parse()
                        .map_err(|e| format!("Error parsing value: {}", e))?,
                );
            }
            "-f" | "--to_csdnnz" => {
                let value = flag_value(args, &mut i, flag, inline)?;
                to_csdnnz_value = Some(
                    value
                        .parse()
                        .map_err(|e| format!("Error parsing value: {}", e))?,
                );
            }
            "-d" | "--to_decimal" => {
                let value = flag_value(args, &mut i, flag, inline)?;
                decimal_value = Some(value.to_string());
            }
            "-p" | "--place" => {
                let value = flag_value(args, &mut i, flag, inline)?;
                places = value
                    .parse()
                    .map_err(|e| format!("Error parsing value: {}", e))?;
            }
            "-z" | "--nnz" => {
                let value = flag_value(args, &mut i, flag, inline)?;
                nnz = value
                    .parse()
                    .map_err(|e| format!("Error parsing value: {}", e))?;
            }
            "-h" | "--help" => return Ok(help_text()),
            "-v" | "--version" => return Ok(version_text()),
            _ => return Err(format!("Unknown option: {}", flag)),
        }

        i += 1;
    }

    let mut output = Vec::new();
    if let Some(value) = to_csd_value {
        output.push(to_csd(value, places));
    }
    if let Some(value) = to_csdnnz_value {
        output.push(to_csdnnz(value, nnz));
    }
    if let Some(value) = decimal_value {
        output.push(to_decimal(&value).to_string());
    }

    Ok(output.join("\n"))
}

/// Run the CLI application with the given arguments
pub fn run_cli(args: &[String]) -> Result<String, String> {
    if args.len() < 2 {
        return Ok(help_text());
    }

    match args[1].as_str() {
        "to_csd" => handle_to_csd(args),
        "to_csdnnz" => handle_to_csdnnz(args),
        "to_decimal" => handle_to_decimal(args),
        "-h" | "--help" => Ok(help_text()),
        "-v" | "--version" => Ok(version_text()),
        flag if flag.starts_with('-') => handle_flags(&args[1..]),
        _ => Err(format!("Unknown command: {}", args[1])),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    match run_cli(&args) {
        Ok(output) => println!("{}", output),
        Err(error) => eprintln!("{}", error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_handle_to_csd_basic() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csd".to_string(),
            "28.5".to_string(),
            "2".to_string(),
        ];
        let result = handle_to_csd(&args);
        assert!(result.is_ok());
        assert!(result.unwrap().contains("+00-00"));
    }

    #[test]
    fn test_handle_to_csd_default_places() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csd".to_string(),
            "28.5".to_string(),
        ];
        let result = handle_to_csd(&args);
        assert!(result.is_ok());
        assert!(result.unwrap().contains("+00-00"));
    }

    #[test]
    fn test_handle_to_csd_zero() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csd".to_string(),
            "0".to_string(),
            "2".to_string(),
        ];
        let result = handle_to_csd(&args);
        assert!(result.is_ok());
        assert!(result.unwrap().contains("0."));
    }

    #[test]
    fn test_handle_to_csd_negative() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csd".to_string(),
            "-28.5".to_string(),
            "2".to_string(),
        ];
        let result = handle_to_csd(&args);
        assert!(result.is_ok());
        assert!(result.unwrap().starts_with('-'));
    }

    #[test]
    fn test_handle_to_csd_invalid_value() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csd".to_string(),
            "invalid".to_string(),
        ];
        let result = handle_to_csd(&args);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Error parsing value"));
    }

    #[test]
    fn test_handle_to_csd_missing_value() {
        let args = vec!["csd-rs".to_string(), "to_csd".to_string()];
        let result = handle_to_csd(&args);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("to_csd requires a value"));
    }

    #[test]
    fn test_handle_to_csdnnz_basic() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csdnnz".to_string(),
            "28.5".to_string(),
            "4".to_string(),
        ];
        let result = handle_to_csdnnz(&args);
        assert!(result.is_ok());
        assert!(result.unwrap().contains("+00-00"));
    }

    #[test]
    fn test_handle_to_csdnnz_default_nnz() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csdnnz".to_string(),
            "28.5".to_string(),
        ];
        let result = handle_to_csdnnz(&args);
        assert!(result.is_ok());
        // Python/C++ CLI default nnz is 4.
        assert_eq!(result.unwrap(), "+00-00.+");
    }

    #[test]
    fn test_handle_to_csdnnz_zero() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csdnnz".to_string(),
            "0".to_string(),
            "4".to_string(),
        ];
        let result = handle_to_csdnnz(&args);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "0");
    }

    #[test]
    fn test_handle_to_csdnnz_invalid_value() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csdnnz".to_string(),
            "invalid".to_string(),
        ];
        let result = handle_to_csdnnz(&args);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Error parsing value"));
    }

    #[test]
    fn test_handle_to_csdnnz_missing_value() {
        let args = vec!["csd-rs".to_string(), "to_csdnnz".to_string()];
        let result = handle_to_csdnnz(&args);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("to_csdnnz requires a value"));
    }

    #[test]
    fn test_handle_to_decimal_basic() {
        let args = vec![
            "csd-rs".to_string(),
            "to_decimal".to_string(),
            "+00-00.+".to_string(),
        ];
        let result = handle_to_decimal(&args);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "28.5");
    }

    #[test]
    fn test_handle_to_decimal_integer() {
        let args = vec![
            "csd-rs".to_string(),
            "to_decimal".to_string(),
            "+00-00".to_string(),
        ];
        let result = handle_to_decimal(&args);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "28");
    }

    #[test]
    fn test_handle_to_decimal_zero() {
        let args = vec![
            "csd-rs".to_string(),
            "to_decimal".to_string(),
            "0".to_string(),
        ];
        let result = handle_to_decimal(&args);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "0");
    }

    #[test]
    fn test_handle_to_decimal_negative() {
        let args = vec![
            "csd-rs".to_string(),
            "to_decimal".to_string(),
            "-00+00".to_string(),
        ];
        let result = handle_to_decimal(&args);
        assert!(result.is_ok());
        assert!(result.unwrap().starts_with('-'));
    }

    #[test]
    fn test_handle_to_decimal_missing_csd() {
        let args = vec!["csd-rs".to_string(), "to_decimal".to_string()];
        let result = handle_to_decimal(&args);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .contains("to_decimal requires a CSD string"));
    }

    #[test]
    fn test_run_cli_help() {
        let args = vec!["csd-rs".to_string()];
        let result = run_cli(&args);
        assert!(result.is_ok());
        assert!(result.unwrap().contains("Usage: csd-rs"));
    }

    #[test]
    fn test_run_cli_unknown_command() {
        let args = vec!["csd-rs".to_string(), "unknown".to_string()];
        let result = run_cli(&args);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Unknown command"));
    }

    #[test]
    fn test_run_cli_to_csd() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csd".to_string(),
            "28.5".to_string(),
            "2".to_string(),
        ];
        let result = run_cli(&args);
        assert!(result.is_ok());
        assert!(result.unwrap().contains("+00-00"));
    }

    #[test]
    fn test_run_cli_to_csdnnz() {
        let args = vec![
            "csd-rs".to_string(),
            "to_csdnnz".to_string(),
            "28.5".to_string(),
            "4".to_string(),
        ];
        let result = run_cli(&args);
        assert!(result.is_ok());
        assert!(result.unwrap().contains("+00-00"));
    }

    #[test]
    fn test_run_cli_to_decimal() {
        let args = vec![
            "csd-rs".to_string(),
            "to_decimal".to_string(),
            "+00-00.+".to_string(),
        ];
        let result = run_cli(&args);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "28.5");
    }

    #[test]
    fn test_run_cli_roundtrip() {
        let args1 = vec![
            "csd-rs".to_string(),
            "to_csd".to_string(),
            "42.5".to_string(),
            "4".to_string(),
        ];
        let csd = run_cli(&args1).unwrap();
        let args2 = vec![
            "csd-rs".to_string(),
            "to_decimal".to_string(),
            csd.trim().to_string(),
        ];
        let decimal: f64 = run_cli(&args2).unwrap().parse().unwrap();
        assert!((decimal - 42.5).abs() < 0.1);
    }

    #[test]
    fn test_help_flag() {
        for flag in ["-h", "--help"] {
            let args = vec!["csd-rs".to_string(), flag.to_string()];
            let result = run_cli(&args).unwrap();
            assert!(result.contains("Usage: csd-rs"));
            assert!(result.contains("--to_csd"));
        }
    }

    #[test]
    fn test_version_flag() {
        for flag in ["-v", "--version"] {
            let args = vec!["csd-rs".to_string(), flag.to_string()];
            let result = run_cli(&args).unwrap();
            assert!(result.contains("csd-rs, version"));
            assert!(result.contains(env!("CARGO_PKG_VERSION")));
        }
    }

    #[test]
    fn test_flags_to_csd() {
        let args = vec![
            "csd-rs".to_string(),
            "-c".to_string(),
            "28.5".to_string(),
            "-p".to_string(),
            "2".to_string(),
        ];
        assert_eq!(run_cli(&args).unwrap(), "+00-00.+0");
    }

    #[test]
    fn test_flags_to_csd_long_and_inline() {
        let args = vec![
            "csd-rs".to_string(),
            "--to_csd=28.5".to_string(),
            "--place=2".to_string(),
        ];
        assert_eq!(run_cli(&args).unwrap(), "+00-00.+0");
    }

    #[test]
    fn test_flags_to_csdnnz() {
        let args = vec![
            "csd-rs".to_string(),
            "-f".to_string(),
            "28.5".to_string(),
            "-z".to_string(),
            "4".to_string(),
        ];
        assert_eq!(run_cli(&args).unwrap(), "+00-00.+");
    }

    #[test]
    fn test_flags_to_decimal() {
        let args = vec![
            "csd-rs".to_string(),
            "-d".to_string(),
            "+00-00.+".to_string(),
        ];
        assert_eq!(run_cli(&args).unwrap(), "28.5");
    }

    #[test]
    fn test_flags_multiple_operations() {
        let args = vec![
            "csd-rs".to_string(),
            "-c".to_string(),
            "28.5".to_string(),
            "-p".to_string(),
            "2".to_string(),
            "-f".to_string(),
            "28.5".to_string(),
            "-z".to_string(),
            "4".to_string(),
            "-d".to_string(),
            "+00-00.+".to_string(),
        ];
        let result = run_cli(&args).unwrap();
        let lines: Vec<&str> = result.lines().collect();
        assert_eq!(lines, vec!["+00-00.+0", "+00-00.+", "28.5"]);
    }

    #[test]
    fn test_flags_negative_value() {
        let args = vec![
            "csd-rs".to_string(),
            "-c".to_string(),
            "-28.5".to_string(),
            "-p".to_string(),
            "2".to_string(),
        ];
        assert_eq!(run_cli(&args).unwrap(), "-00+00.-0");
    }

    #[test]
    fn test_flags_unknown_option() {
        let args = vec!["csd-rs".to_string(), "--nope".to_string()];
        let err = run_cli(&args).unwrap_err();
        assert!(err.contains("Unknown option"));
    }

    #[test]
    fn test_flags_missing_value() {
        let args = vec!["csd-rs".to_string(), "-c".to_string()];
        let err = run_cli(&args).unwrap_err();
        assert!(err.contains("-c requires a value"));
    }

    #[test]
    fn test_flags_invalid_number() {
        let args = vec![
            "csd-rs".to_string(),
            "-c".to_string(),
            "invalid".to_string(),
        ];
        let err = run_cli(&args).unwrap_err();
        assert!(err.contains("Error parsing value"));
    }
}
