# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Port remaining C++ API surface: `MAX_DECIMAL_PLACES`, `MIN_NONZERO_DIGITS`,
  `to_decimal_integral`, `to_decimal_using_switch`,
  `CsdError::invalid_csd_format`, and `logging::log_message`.
- CLI option-style interface (`-c/--to_csd`, `-f/--to_csdnnz`,
  `-d/--to_decimal`, `-p/--place`, `-z/--nnz`, `-h/--help`, `-v/--version`)
  matching the C++ standalone tool, including multiple conversions per run.

### Fixed

- `to_csdnnz_i` (and its `i64`/`i128` variants) now uses the same bit loop as
  the C++ implementation, producing canonical CSD such as `+00-00` instead of
  `+0-+00`.
- `to_decimal_i` now ignores the fractional part (as the C++ version does)
  instead of panicking on the decimal point.
- `to_decimal` now parses permissively like the C++ version, accepting
  non-canonical digit runs and empty input.
