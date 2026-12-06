use render::sprites::{SPRITE_FRAMES, SPRITE_SIZE, SpriteKind, generate_sprite_layers};

const N: usize = SPRITE_SIZE as usize;

fn px(layer: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = (y * N + x) * 4;
    [layer[i], layer[i + 1], layer[i + 2], layer[i + 3]]
}

#[test]
fn layers_have_a_filled_centre_and_a_clear_corner() {
    let layers = generate_sprite_layers();
    assert_eq!(layers.len(), 2 * SPRITE_FRAMES as usize);
    for layer in &layers {
        assert_eq!(layer.len(), N * N * 4);
        assert_eq!(px(layer, N / 2, N / 2)[3], 255);
        assert_eq!(px(layer, 0, 0)[3], 0);
        assert!(layer.chunks(4).all(|p| p[3] == 0 || p[3] == 255));
    }
}

#[test]
fn kinds_differ_and_enemy_frames_animate() {
    let layers = generate_sprite_layers();
    let enemy0 = &layers[SpriteKind::Enemy as usize * SPRITE_FRAMES as usize];
    let enemy1 = &layers[SpriteKind::Enemy as usize * SPRITE_FRAMES as usize + 1];
    let player0 = &layers[SpriteKind::Player as usize * SPRITE_FRAMES as usize];
    assert_ne!(px(enemy0, N / 2, N / 2), px(player0, N / 2, N / 2));
    assert_ne!(enemy0[..], enemy1[..]);
}

#[test]
fn player_frames_animate() {
    let layers = generate_sprite_layers();
    let base = SpriteKind::Player as usize * SPRITE_FRAMES as usize;
    assert_ne!(layers[base][..], layers[base + 1][..]);
}
