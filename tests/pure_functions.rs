//! Sanity tests for the pure, file-independent building blocks
//! (`bytes`, `dates`, `eco`). These do not require a real `.si4`/`.si5`
//! database on disk, unlike round-tripping [`chess_scid_rw::Si4Database`]/
//! [`chess_scid_rw::Si5Database`], which needs real (or purpose-built) fixture
//! files — see the crate `README.md` roadmap.

use chess_scid_rw::bytes::{BeReader, BeWriter};
use chess_scid_rw::dates;
use chess_scid_rw::eco;

#[test]
fn be_reader_reads_big_endian_integers() {
    let data = [0x01, 0x02, 0x00, 0x03, 0x04, 0x00, 0x00, 0x00, 0x05];
    let mut r = BeReader::new(&data);
    assert_eq!(r.read_u16().unwrap(), 0x0102);
    assert_eq!(r.read_u24().unwrap(), 0x000304);
    assert_eq!(r.read_u32().unwrap(), 0x0000_0005);
    assert_eq!(r.remaining(), 0);
}

#[test]
fn be_reader_reports_eof_rather_than_panicking() {
    let data = [0x00u8];
    let mut r = BeReader::new(&data);
    assert!(r.read_u16().is_err());
}

#[test]
fn be_reader_fixed_cstr_truncates_at_nul() {
    let data = b"AB\0\0\0";
    let mut r = BeReader::new(data);
    assert_eq!(r.read_fixed_cstr(5).unwrap(), "AB");
}

#[test]
fn be_reader_terminated_cstr_consumes_the_nul_byte() {
    let data = b"hello\0world";
    let mut r = BeReader::new(data);
    assert_eq!(r.read_terminated_cstr().unwrap(), "hello");
    // The following bytes ("world", no trailing NUL) must still be there,
    // and reading past them without a NUL byte must fail rather than
    // silently returning a truncated string.
    assert!(r.read_terminated_cstr().is_err());
}

#[test]
fn be_writer_writes_big_endian_integers() {
    let mut w = BeWriter::with_capacity(9);
    w.write_u16(0x0102);
    w.write_u24(0x000304);
    w.write_u32(0x0000_0005);
    assert_eq!(w.into_bytes(), [0x01, 0x02, 0x00, 0x03, 0x04, 0x00, 0x00, 0x00, 0x05]);
}

#[test]
fn be_writer_u24_masks_values_wider_than_24_bits() {
    let mut w = BeWriter::with_capacity(3);
    w.write_u24(0xFF_00_11_22); // only the low 24 bits (0x001122) must survive
    assert_eq!(w.into_bytes(), [0x00, 0x11, 0x22]);
}

#[test]
fn be_writer_then_be_reader_round_trips_big_endian_integers() {
    let mut w = BeWriter::with_capacity(9);
    w.write_u16(0xABCD);
    w.write_u24(0x123456);
    w.write_u32(0x789A_BCDE);
    let bytes = w.into_bytes();

    let mut r = BeReader::new(&bytes);
    assert_eq!(r.read_u16().unwrap(), 0xABCD);
    assert_eq!(r.read_u24().unwrap(), 0x123456);
    assert_eq!(r.read_u32().unwrap(), 0x789A_BCDE);
}

#[test]
fn be_writer_fixed_cstr_pads_short_strings_with_zeros() {
    let mut w = BeWriter::with_capacity(5);
    w.write_fixed_cstr("AB", 5);
    let bytes = w.into_bytes();
    assert_eq!(bytes, b"AB\0\0\0");

    let mut r = BeReader::new(&bytes);
    assert_eq!(r.read_fixed_cstr(5).unwrap(), "AB");
}

#[test]
fn be_writer_fixed_cstr_truncates_strings_too_long_to_fit() {
    let mut w = BeWriter::with_capacity(4);
    w.write_fixed_cstr("hello world", 4); // only 3 bytes + 1 nul terminator fit
    let bytes = w.into_bytes();
    assert_eq!(bytes.len(), 4);

    let mut r = BeReader::new(&bytes);
    assert_eq!(r.read_fixed_cstr(4).unwrap(), "hel");
}

#[test]
fn be_writer_zeros_writes_the_requested_count() {
    let mut w = BeWriter::with_capacity(3);
    w.write_zeros(3);
    assert_eq!(w.into_bytes(), [0, 0, 0]);
}

#[test]
fn date_zero_is_fully_unknown() {
    assert_eq!(dates::date_to_pgn(0), "????.??.??");
}

#[test]
fn date_round_trips_through_make_and_accessors() {
    let raw = dates::make(2024, 7, 12);
    assert_eq!(dates::get_year(raw), 2024);
    assert_eq!(dates::get_month(raw), 7);
    assert_eq!(dates::get_day(raw), 12);
    assert_eq!(dates::date_to_pgn(raw), "2024.07.12");
}

#[test]
fn date_partial_unknown_fields_use_question_marks() {
    let raw = dates::make(2024, 0, 0); // year known, month/day unknown
    assert_eq!(dates::date_to_pgn(raw), "2024.??.??");
}

#[test]
fn eco_none_is_code_zero() {
    assert_eq!(eco::eco_to_string(0), None);
}

#[test]
fn eco_first_two_codes_are_a00_and_a01() {
    // See `docs/scid-si4-specification.md` / `src/eco.rs`: code 1 = "A00",
    // code 132 = "A01" (each base code spans 131 raw values: the base
    // code itself plus 130 SCID sub-code extensions).
    assert_eq!(eco::eco_to_string(1).as_deref(), Some("A00"));
    assert_eq!(eco::eco_to_string(132).as_deref(), Some("A01"));
}

#[test]
fn eco_from_string_round_trips_through_eco_to_string() {
    for code in ["A00", "A01", "B90", "C10", "E99"] {
        let raw = eco::eco_from_string(code).unwrap();
        assert_eq!(eco::eco_to_string(raw).as_deref(), Some(code), "code d'origine : {code}");
    }
}

#[test]
fn eco_from_string_matches_the_known_raw_codes() {
    assert_eq!(eco::eco_from_string("A00"), Some(1));
    assert_eq!(eco::eco_from_string("A01"), Some(132));
}

#[test]
fn eco_from_string_rejects_malformed_input() {
    for bad in ["", "A0", "A000", "F00", "a00", "B9x", "B9 "] {
        assert_eq!(eco::eco_from_string(bad), None, "entrée : {bad:?}");
    }
}
