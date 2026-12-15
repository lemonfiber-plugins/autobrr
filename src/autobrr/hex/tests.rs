use super::*;

#[test]
fn each_byte_is_two_lowercase_digits() {
    assert_eq!(hex(&[0, 15, 171, 255]), "000fabff");
    assert_eq!(hex(&[]), "");
}
