//! Test 53 (shapes and maps contract): a streamed trace over chains and stitched filled shapes,
//! with a cut and a moving focus, gives per-tick state hashes and a final checkpoint (length and
//! hash) equal to constants frozen here, so the Linux gate and the Mac check the same values.

mod shapes_streaming;

use physics::*;
use shapes_streaming::*;
use world::shapes::{Cutter, ShapeChange, ShapeFilter, ShapeId};

/// `(a << 32) | b` of the state hash after each tick, from tick 0.
const HASHES: [u64; 90] = [
    0x4410dd08736b4750,
    0xfdf3b2c27a1c93a6,
    0x91aaba51d00aa63d,
    0x57192f7b0071ec22,
    0xe72966343f9199d0,
    0x25a0f18c4ae5191d,
    0x2de144b4364ccb07,
    0xd09c03285d9c0574,
    0xdfe43a7c1eb0d09d,
    0x8dbd84f4b5c9a773,
    0x9ab27598d84b270a,
    0x1e61cd89cf65ef0a,
    0xa758c80b4e89df2d,
    0xa6e5ded56f68580a,
    0x73ba67f9319aace4,
    0xb5b9c152537ffb45,
    0xb7898dbd54adfeb7,
    0x260cb75ff6d1a814,
    0xcd3da179be62da77,
    0x766eb77119d6600f,
    0xf97b37c9e9988b20,
    0x972e86bfaae759bb,
    0x2335d8df1fa7ff78,
    0xd55e90ab31ca2bde,
    0x2cdb6dbda650dd22,
    0x9b323fe6f5eefd2a,
    0x5764cb9392bc7a5f,
    0xecbbc7a3d5bba762,
    0x137449c4382f1786,
    0x3f02f51afcd746b6,
    0x047e3ccb8a6eccda,
    0x88482ce629c3ad55,
    0xcaec2377b5f2839f,
    0x201f45ff9619616b,
    0x17d947baa943fb40,
    0x63d5fc217a1c9176,
    0xd0a907dcd5e3d75f,
    0x30cf6635e79bdef0,
    0x79d872e99785a534,
    0xe57238b10010fede,
    0xbaf67b5a6f05bf57,
    0x46baee703a5ba2bc,
    0x537ea611a341af71,
    0xa76e2dd9e00a83c2,
    0xe191a39c147b5da3,
    0x71f8623328995209,
    0xecf4d42a4309a0ea,
    0x1a902fddd3dfdf46,
    0x51cb5423b93340c2,
    0x3cbfefd483292f79,
    0x1976c5319a5818b4,
    0xe9b17870c803fedd,
    0x7ae9a8d8e4f7fcdf,
    0xb1b3fe075d26736c,
    0x7ff019679928903b,
    0x60257f8504d6f24a,
    0x1ccf7de5d85121f5,
    0x3d4b545681a97b7e,
    0x61a79c69000718e7,
    0xe78bb6baa19a3e41,
    0x3f6c0e39bc8c69e1,
    0x5425304cacae73e7,
    0xe3bbe08d0a9b6d31,
    0x825c2f80d59efcdb,
    0x75359e655f807796,
    0x0b8064f330c98bd2,
    0x3c1f4d0b199926b8,
    0x938346599b1a8b01,
    0x944b9465a5cefffd,
    0xc1dffa4e1b1f6483,
    0x895060e8b11e9f98,
    0x2be6f6b7a2056a43,
    0xb2ec9dd0f6b91e81,
    0xcc9d7686716a3ab3,
    0x4c4ab4a56497ec34,
    0xfc4d0aa531320d21,
    0x45282c6256bf611b,
    0x5531051ee542ca6c,
    0xe1dce0fa967d966b,
    0x5b4c900129105438,
    0xee55b8b429ebd4bd,
    0xe1f4490f229c39f0,
    0xeb7f9c9a060080dd,
    0xf8b4b239d909be27,
    0x29ecc5180b31d640,
    0xd8b3254a987c0afa,
    0xef2bada8978b789d,
    0x671090f6843e91fd,
    0xaca5258b2c608da6,
    0x39a50812b16e7e5c,
];
const CHECKPOINT_LEN: usize = 5259;
const CHECKPOINT_HASH: u64 = 0x39a50812b16e7e5c;

fn packed(hash: StateHash) -> u64 {
    (u64::from(hash.a) << 32) | u64::from(hash.b)
}

#[test]
fn shapes_and_streaming_frozen_hashes() {
    let mut world = Streamed::new(false);
    let mut setup: Vec<PhysicsCommand> = ball_at(1, -400, 240).into();
    setup.extend(crate_at(2, -380));
    let mut hashes = Vec::new();
    world.tick(&following(w(-400, 0)), &setup);
    hashes.push(packed(world.world.state_hash()));
    let unit = |v: i32| Fx::from_int(v);
    for tick in 1..90 {
        if tick == 30 {
            // A notch out of the slabs' underside ahead of the ball, across a stitched seam.
            let notch = Cutter::Convex(vec![
                Vec2Fx::new(unit(-5), unit(-3)),
                Vec2Fx::new(unit(5), unit(-3)),
                Vec2Fx::new(unit(5), unit(-1)),
                Vec2Fx::new(unit(-5), unit(-1)),
            ]);
            let changes = world
                .layer
                .cut(&notch, w(-160, 0), &ShapeFilter::ALL, 0)
                .unwrap();
            // The right slab loses its first vertex, so it is removed and its piece is new.
            let expected = [
                ShapeChange::Replaced(ShapeId(4)),
                ShapeChange::Removed(ShapeId(5)),
                ShapeChange::Added(ShapeId(15)),
            ];
            assert_eq!(changes, expected);
        }
        let focus = following(world.pose(1).position);
        world.tick(&focus, &[]);
        hashes.push(packed(world.world.state_hash()));
    }
    let bytes = world.world.checkpoint().bytes;
    let summary = (bytes.len(), packed(hash_checkpoint(&bytes)));
    assert_eq!(hashes, HASHES);
    assert_eq!(summary, (CHECKPOINT_LEN, CHECKPOINT_HASH));
}
