//! Test 45 part a (shapes and maps contract, fixed rule 9): the decimal reader behind every imported
//! coordinate and command-line number is exact in 1e-7 units, rounds half to even past the seventh
//! digit, shifts exponents exactly within plus or minus 30, applies no range check and rejects
//! values outside `i64`.

use world::import::parse_decimal_e7;

#[test]
fn geo_decimals_parse_exactly() {
    let exact = [
        ("0", 0),
        ("-0", 0),
        ("-0.0", 0),
        ("1", 10_000_000),
        ("12.3456789", 123_456_789),
        ("-12.3456789", -123_456_789),
        ("51.5072178", 515_072_178),
        // Past seven digits, half to even on the decimal digits.
        ("0.12345675", 1_234_568),
        ("0.12345665", 1_234_566),
        ("0.123456650000000001", 1_234_567),
        ("-0.12345675", -1_234_568),
        ("-0.12345665", -1_234_566),
        ("0.00000005", 0),
        ("0.00000015", 2),
        ("0.00000004999999", 0),
        ("1.0000000500000000000000001", 10_000_001),
        // Exponents shift the point exactly, both ways.
        ("1.5e2", 1_500_000_000),
        ("-3E-4", -3_000),
        ("1e+3", 10_000_000_000),
        ("25E-1", 25_000_000),
        ("1.5e-7", 2),
        ("2.5e-7", 2),
        ("5e-8", 0),
        ("1e-30", 0),
        ("0e30", 0),
        ("1e011", 1_000_000_000_000_000_000),
        // No range check: past 90 and 180 degrees, and planar meters in the millions.
        ("181.5", 1_815_000_000),
        ("-95", -950_000_000),
        ("6543210.25", 65_432_102_500_000),
        // The ends of i64.
        ("922337203685.4775807", i64::MAX),
        ("-922337203685.4775808", i64::MIN),
    ];
    for (text, value) in exact {
        assert_eq!(parse_decimal_e7(text), Ok(value), "{text}");
    }
    let refused = [
        "922337203685.4775808",
        "-922337203685.4775809",
        "1e30",
        "1e31",
        "1e-31",
        "1e100",
        "99999999999999999999999",
        "",
        "-",
        "abc",
        "1.",
        ".5",
        "1e",
        "1e+",
        "--1",
        "1.2.3",
        "0x10",
        "1 ",
    ];
    for text in refused {
        assert!(parse_decimal_e7(text).is_err(), "{text}");
    }
}
