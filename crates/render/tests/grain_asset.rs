use render::granular::Cloud;
#[test]
fn exact_packed_sites_and_checked_lengths() {
    let cloud = Cloud {
        parcels: vec![[[0.; 4]; 3]; 2],
        sites: vec![[[1., 2., 3., f32::from_bits(1)], [0., 1., 0., 0.]]],
    };
    let mut bytes = cloud.pack().unwrap();
    let copy = Cloud::unpack(&bytes).unwrap();
    assert_eq!(copy.sites[0][0][3].to_bits(), 1);
    assert_eq!(copy.parcels, cloud.parcels);
    bytes.pop();
    assert!(Cloud::unpack(&bytes).is_err());
    bytes[8..12].fill(255);
    assert!(Cloud::unpack(&bytes).is_err());
}
