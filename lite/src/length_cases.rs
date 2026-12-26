use super::{parse, V2};
#[test]
fn valid_lengths_keep_full_v1_and_hybrid_behavior() {
    for length in [0u64, 1, 3, 4, 5, 8, 32769, u64::MAX] {
        let per = if length > 32768 { u64::MAX } else { 4 };
        let n = 20 * length.div_ceil(per) as usize;
        for tag in ["", "12:meta versioni2e"] {
            let info = format!(
                "d6:lengthi{length}e{tag}4:name1:x12:piece lengthi{per}e6:pieces{n}:{}7:privatei1ee",
                "z".repeat(n)
            );
            let result = parse(format!("d4:info{info}e").as_bytes()).unwrap();
            assert!(result.1);
        }
    }
    assert_eq!(parse(b"d4:infod12:meta versioni2eee"), Err(V2));
}

#[test]
fn file_padding_and_extension_fields_are_accepted() {
    let raw = b"d4:infod5:filesld6:lengthi3e4:pathl1:aeed4:attr1:p6:lengthi1e4:pathl4:.padeed6:lengthi1e4:pathl1:beee4:name1:x12:piece lengthi4e6:pieces40:1234567890123456789012345678901234567890ee";
    assert!(parse(raw).is_ok());
    for i in 0..raw.len() {
        assert!(parse(&raw[..i]).is_err());
    }
}
