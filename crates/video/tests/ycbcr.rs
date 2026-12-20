//! The integer BT.601 YCbCr to RGBA8 conversion: unit vectors at the range extremes and the clip's goldens.

use video::{ChromaFormat, ClipBytes, PlaneFrame, VideoDecoder, VideoError, rgba, sha256};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");
const FRAMES: u32 = 48;

/// RGBA SHA-256 of each display frame of `intro.ogv`, recorded from this decoder (VP-10): the ffmpeg
/// validation hashes in the README cover the Y planes, these cover the conversion.
const GOLDENS: [&str; 48] = [
    "5b9ac8edf85ff97074273a8d17b93f0094d81ef165298f117b0a3614d1e07e55",
    "d70f8b96c976f490cdf21f528452bc47e952a0b7ab2e7404f8052bd7371ef5d5",
    "c21858784eefed57a417f4e30e0acd0900ecf00c605f4b5174567bec9e64d587",
    "f28041eac71da3300a2d54a9da9cdbbe5e6f35e2b7bf4446f3c146be94f13915",
    "4a8a855c22b307998a0aa7d659d48788bae08648278d5a9f8ec251451d3ab850",
    "9e87736080e25a8361806b6d2ba3a94e86e01c13c2a929b4e678a8c4d29d2f71",
    "e4422b83c9648ad1df2f2204389113346f13f83db296f054bce663dd3d3f6ad2",
    "20c8cddda6e3fa074e71ac4ff1274c7c3bdf43c51c39ba1edb3fa305267a763f",
    "694c9812c6d11e01b1100ef68d019f5ed7238fb3c8fa553d67cfbe9a27203f04",
    "97c9d927b671714bbdae1bd9e48eb385c7ec625d347f5b3559622f61bc47aa0c",
    "7fec199481934e6fa218c0eff4e6bb0f73b2afb01f2d048fa95be3ca580b8f74",
    "78adb524ec2bdb642db36b24cc9823c5b7279815bd01d17c46a41bffbaa72e08",
    "479d38109b9edb80317885973c1699e432127e4782c61aba458c504a6f90e7a6",
    "1c0b4d77166d39943382496f2a02687e5d434ea6d62cd796f7522ca6a5c8b8b3",
    "50151f494076d1d904ac64c36f0069541da63cc7c7d05340de8149b8d591230a",
    "ef6f79982fc4bb4aa9102e8726593dc35d63080e18aa226474fdfb9b454e670c",
    "486d5397498f1d8c6fff17604ee6174e2666f21429bf322ef37be2c1eee0a160",
    "dda51a7960800dd04f88e60e05edbefd74be48d592e1dbb43355df784917ea60",
    "8c6f856c45306fe39fcb30ebb81b9d19580aef036e3524fd06529af4b5afb2ef",
    "a23301e3e15849b1d9a758ce3f51b44210458a12b4d46964acf6950156780366",
    "57fd7e88f42bf47f7a853f5410c349bd54ed4f1527a2de5a9ec3708ae19a32bf",
    "7a8fac586fba56201a101e7255af36cddfb85c26727dee4b1602cc864d29f542",
    "37ff4bfcae9511142a1c96e3e32fc9efb92c32527700b5c127be4dbf892dfca1",
    "17531e228e0666d26a0dc7b8605597f4c70c0e88abb0157c2c4ec16109a5568e",
    "b300eac3fda86c79cf8765fa53e4bcef70386846fb6955bf3a4faef5797568e6",
    "63127317945593a65529696b1d421eab6adbff97cbb13b5262a9a06bf0692755",
    "3a78cb84fa76c417252fde6a29a9270eb2d790c4eeb86b7425307ee7104f50ee",
    "0735feee60d3a679df5ebe8b90d37959a6f2890d622be0be9c2b99cb7cff710f",
    "3deeec07e27b4ef20d2065df4a165d56f094b019b14103c33dd46c36c2841c58",
    "325d965b6480733fc98333da3b9f35cf95f694de69a67272ee93ed9874bf727a",
    "164c5d42ff97f75b00f562cba2933cb7e5cc15c79b9f3785fffc40c01b83ca9b",
    "98ae3bda5735da5dad79bb9682218291361bf05e21e49284d753de8c423bf58a",
    "98604e6a04b6e3c3c1cbd9bfc14ea0cd4a0e675700c713b190418747a088368b",
    "d5f9cadc3942d2ab4d04771abfe59656859d142b0639dad664207eeff1988405",
    "cba0f1bd6f8454481b7b427697d5608e9d43aa245767a8d71e0d6f7f72dceb8c",
    "d0af4703a0be50c47f41668abe447a31a3932f9407c2f97de0c1a76427c006b1",
    "4d1bc35e5eb076bead97b1f7f2a0047efadb79b19367173e42f6a71017f62c1c",
    "5768ed999fe79929aef494402f6b94ce23dd8e420858ee12f0968464e5c02a10",
    "e7fc7644140cd2b72c1d60e6d6e1c022bd5ce02face5d7afd8ee15d247295bc5",
    "09a3897ee70625503423cf511b48b779ea3678f65c79a441a3a0b2409c35d85a",
    "5a4656264adb7ae9472d64b657a1346cd9859a3a7a7b531d19cc34b9e2e2e242",
    "b069d009ef7cc7cc49b4088edfb3f93b9fc670994491880ba19b8a6edfb8da0c",
    "5949e2f43d488bb5c447f8f444727b38d0dddbe7f29187bfa6b079a20c79567f",
    "b821533ae7567afad92dd7323613e94865ca8bbf862b05855d018206f1f56b01",
    "fe2906c43ef69bd8f566efba8a4d0e226a8cdd57515177bfa9085354231de1c9",
    "f574e14d6733130826894f9a8739ce5e1142a74b08320a4525d9681b1c002991",
    "f56f8cbb40dc369ac4286dfb00acd5a655ee8071dca3d079717f492b5e94fb8d",
    "0f0b6a1902a8e1e922a8dbdea27a359a59a785568925aa9b2c543c8de795b5b7",
];

/// Clip bytes held in memory.
#[derive(Debug)]
struct Bytes(Vec<u8>);

impl ClipBytes for Bytes {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        let start = offset as usize;
        if start >= self.0.len() {
            return Ok(0);
        }
        let n = out.len().min(self.0.len() - start);
        out[..n].copy_from_slice(&self.0[start..start + n]);
        Ok(n)
    }
}

fn open() -> VideoDecoder {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    VideoDecoder::open(Box::new(Bytes(clip))).unwrap()
}

fn frame(y: Vec<u8>, u: Vec<u8>, v: Vec<u8>, chroma: ChromaFormat) -> PlaneFrame {
    PlaneFrame {
        y,
        u,
        v,
        width: 2,
        height: 2,
        chroma,
    }
}

fn rgba_of(planes: &PlaneFrame) -> Vec<u8> {
    let mut out = Vec::new();
    rgba(planes, &mut out);
    out
}

#[test]
fn unit_vectors_hit_the_range_extremes_in_every_subsampling() {
    // 4:2:0 over a 2x2 block has one chroma sample, replicated to all four luma samples: luma 16 is black,
    // luma 235 is white, the Cb maximum is the blue corner and the Cr maximum the red corner.
    let grey = frame(
        vec![16, 235, 16, 235],
        vec![128],
        vec![128],
        ChromaFormat::C420,
    );
    assert_eq!(
        rgba_of(&grey),
        vec![
            0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255
        ]
    );
    let blue = frame(
        vec![16, 235, 16, 235],
        vec![240],
        vec![128],
        ChromaFormat::C420,
    );
    assert_eq!(
        rgba_of(&blue),
        vec![
            0, 0, 226, 255, 255, 211, 255, 255, 0, 0, 226, 255, 255, 211, 255, 255
        ],
        "Cb 240 over black and white"
    );
    let red = frame(
        vec![16, 235, 16, 235],
        vec![128],
        vec![240],
        ChromaFormat::C420,
    );
    assert_eq!(
        rgba_of(&red),
        vec![
            179, 0, 0, 255, 255, 164, 255, 255, 179, 0, 0, 255, 255, 164, 255, 255
        ],
        "Cr 240 over black and white"
    );
}

#[test]
fn chroma_is_replicated_per_row_and_used_directly_for_444() {
    // 4:2:2: chroma is full height, half width: two rows of one chroma sample each.
    let c422 = frame(
        vec![16, 16, 235, 235],
        vec![240, 128],
        vec![128, 16],
        ChromaFormat::C422,
    );
    assert_eq!(
        rgba_of(&c422),
        vec![
            0, 0, 226, 255, 0, 0, 226, 255, 76, 255, 255, 255, 76, 255, 255, 255
        ]
    );
    // 4:4:4: one chroma sample per pixel, no replication.
    let c444 = frame(
        vec![16, 235, 126, 90],
        vec![240, 128, 240, 128],
        vec![128, 16, 128, 16],
        ChromaFormat::C444,
    );
    assert_eq!(
        rgba_of(&c444),
        vec![
            0, 0, 226, 255, 76, 255, 255, 255, 128, 84, 255, 255, 0, 177, 86, 255
        ]
    );
    // 4:2:0 over a 2x2 block with a single chroma sample: all four pixels share it.
    let block = frame(
        vec![16, 235, 126, 90],
        vec![240],
        vec![128],
        ChromaFormat::C420,
    );
    assert_eq!(
        rgba_of(&block),
        vec![
            0, 0, 226, 255, 255, 211, 255, 255, 128, 84, 255, 255, 86, 42, 255, 255
        ]
    );
}

#[test]
fn the_clip_frames_match_the_recorded_rgba_goldens() {
    let mut decoder = open();
    let mut out = Vec::new();
    let mut capacity = 0;
    for frame in 0..FRAMES {
        decoder.frame(frame, &mut out).unwrap();
        assert_eq!(decoder.current_frame(), Some(frame));
        assert_eq!(out.len(), 320 * 180 * 4);
        assert!(
            out.chunks(4).all(|px| px[3] == 255),
            "alpha 255 on frame {frame}"
        );
        assert_eq!(sha256(&out), GOLDENS[frame as usize], "frame {frame}");
        if frame == 0 {
            capacity = out.capacity();
        }
        assert_eq!(out.capacity(), capacity, "the RGBA buffer is reused");
    }
    assert_ne!(GOLDENS[16], GOLDENS[17], "the counter moves between frames");
}

#[test]
fn a_frame_past_the_end_clamps_to_the_last() {
    let mut decoder = open();
    let mut last = Vec::new();
    decoder.frame(47, &mut last).unwrap();
    assert_eq!(sha256(&last), GOLDENS[47]);
    let mut past = Vec::new();
    decoder.frame(FRAMES, &mut past).unwrap();
    assert_eq!(past, last);
    decoder.frame(1000, &mut past).unwrap();
    assert_eq!(past, last);
    assert_eq!(decoder.current_frame(), Some(47));
    decoder.frame(0, &mut past).unwrap();
    assert_eq!(sha256(&past), GOLDENS[0], "a direct frame seeks back to 0");
}
