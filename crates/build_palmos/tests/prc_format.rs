use build_palmos::prc::{MAX_RESOURCE_BYTES, PrcDatabase, PrcResource};

#[test]
fn roundtrip_prc_header_and_resources_deterministically() {
    let mut db = PrcDatabase::new("PalmCoin", *b"appl", *b"LNT0").expect("valid prc header");
    db.version = 1;
    db.add_resource(*b"tver", 1, b"1.0.0\0".to_vec())
        .expect("add tver");
    db.add_resource(*b"code", 0, vec![0x00, 0x00, 0x00, 0x20])
        .expect("add code 0");
    db.add_resource(*b"code", 1, vec![0x4E, 0x75])
        .expect("add code 1");

    let bytes_a = db.to_bytes().expect("encode first");
    let bytes_b = db.to_bytes().expect("encode second");
    assert_eq!(bytes_a, bytes_b, "PRC encoding must be deterministic");

    // 78-byte header + 3 * 10-byte entries + 2-byte pad + payloads (6 + 4 + 2 = 12).
    assert_eq!(bytes_a.len(), 78 + 30 + 2 + 12);
    assert_eq!(&bytes_a[0..9], b"PalmCoin\0");
    assert_eq!(u16::from_be_bytes([bytes_a[32], bytes_a[33]]), 0x0001);
    assert_eq!(&bytes_a[60..64], b"appl");
    assert_eq!(&bytes_a[64..68], b"LNT0");
    assert_eq!(u16::from_be_bytes([bytes_a[76], bytes_a[77]]), 3);

    let parsed = PrcDatabase::parse(&bytes_a).expect("parse encoded PRC");
    assert_eq!(parsed.name, "PalmCoin");
    assert_eq!(parsed.db_type, *b"appl");
    assert_eq!(parsed.creator, *b"LNT0");
    assert_eq!(parsed.version, 1);
    assert_eq!(parsed.resources.len(), 3);
    assert_eq!(
        parsed.find(*b"code", 1).map(|r| r.data.as_slice()),
        Some([0x4E, 0x75].as_slice())
    );
}

#[test]
fn rejects_oversized_resource_and_duplicate_id() {
    let mut db = PrcDatabase::new("BigApp", *b"appl", *b"BIG1").expect("valid header");
    let err = db
        .add_resource(*b"code", 1, vec![0u8; MAX_RESOURCE_BYTES + 1])
        .expect_err("resource over 65,500 bytes must fail");
    assert!(err.to_string().contains("65500"));

    db.add_resource(*b"code", 1, vec![0x4E, 0x75])
        .expect("valid code 1");
    let dup = db
        .add_resource(*b"code", 1, vec![0x4E, 0x71])
        .expect_err("duplicate (kind, id) must fail");
    assert!(dup.to_string().contains("duplicate"));
}

#[test]
fn rejects_corrupt_or_non_resource_prc_bytes() {
    assert!(PrcDatabase::parse(&[0u8; 40]).is_err());

    let mut db = PrcDatabase::new("Check", *b"appl", *b"CHK1").expect("valid");
    db.add_resource(*b"code", 1, vec![0x4E, 0x75]).expect("add");
    let mut bytes = db.to_bytes().expect("encode");

    // Clear dmHdrAttrResDB bit (0x0001).
    bytes[32] = 0;
    bytes[33] = 0;
    assert!(PrcDatabase::parse(&bytes).is_err());

    // Restore bit and corrupt offset past EOF.
    bytes[33] = 1;
    let bad_off = (bytes.len() as u32 + 100).to_be_bytes();
    bytes[78 + 6..78 + 10].copy_from_slice(&bad_off);
    assert!(PrcDatabase::parse(&bytes).is_err());
}

#[test]
fn rejects_empty_or_overlong_database_name() {
    assert!(PrcDatabase::new("", *b"appl", *b"TST1").is_err());
    assert!(PrcDatabase::new(&"A".repeat(32), *b"appl", *b"TST1").is_err());
    let ok = PrcDatabase::new(&"A".repeat(31), *b"appl", *b"TST1").expect("31 chars fits");
    assert_eq!(ok.resources, Vec::<PrcResource>::new());
}
