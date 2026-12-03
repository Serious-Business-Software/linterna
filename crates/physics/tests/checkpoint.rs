use fixed::Fx;
use physics::{
    BackendId, PhysicsConfig, PhysicsError, decode_checkpoint, encode_checkpoint, hash_checkpoint,
};

#[test]
fn checkpoint_is_little_endian_and_hashes_identity_config_tick_and_state() {
    let id = BackendId::new("fixture", 1, 1);
    let config = PhysicsConfig::default();
    let tick = 0x0102_0304_0506_0708;
    let bytes = encode_checkpoint(&id, &config, tick, &[7, 0]).unwrap();
    assert_eq!(
        &bytes[bytes.len() - 14..],
        &[8, 7, 6, 5, 4, 3, 2, 1, 2, 0, 0, 0, 7, 0]
    );
    let frame = decode_checkpoint(&id, &config, &bytes).unwrap();
    assert_eq!(frame.tick, tick);
    assert_eq!(frame.state, &[7, 0]);
    let hash = hash_checkpoint(&bytes);
    for changed in [
        encode_checkpoint(&BackendId::new("other", 1, 1), &config, tick, &[7, 0]).unwrap(),
        encode_checkpoint(&id, &config, tick + 1, &[7, 0]).unwrap(),
        encode_checkpoint(&id, &config, tick, &[7]).unwrap(),
    ] {
        assert_ne!(hash, hash_checkpoint(&changed));
    }
    let mut other_config = config.clone();
    other_config.gravity.x = Fx(1);
    assert_ne!(
        hash,
        hash_checkpoint(&encode_checkpoint(&id, &other_config, tick, &[7, 0]).unwrap())
    );
    assert_eq!(
        decode_checkpoint(&id, &other_config, &bytes).unwrap_err(),
        PhysicsError::IncompatibleCheckpoint
    );
    assert_eq!(
        decode_checkpoint(&BackendId::new("fixture", 1, 2), &config, &bytes).unwrap_err(),
        PhysicsError::IncompatibleCheckpoint
    );
    for len in 0..bytes.len() {
        assert!(decode_checkpoint(&id, &config, &bytes[..len]).is_err());
    }
    let mut malformed = bytes.clone();
    malformed.push(0);
    assert_eq!(
        decode_checkpoint(&id, &config, &malformed).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    malformed = bytes;
    malformed[4] ^= 1;
    assert!(decode_checkpoint(&id, &config, &malformed).is_err());
}
