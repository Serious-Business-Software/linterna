# Showing what a dig would change, before it happens

2026-12-29. A small addition to the ground that players dig (`2026-12-28-sdf-shapes-design.md`).

## What a game maker gets

```rust
fn draw_3d(state: &DigState, out: &mut DrawList3d) {
    // ...
    if let Ok(preview) = state.ground.preview(&state.drill()) {
        out.push_field_preview(preview, Color::Rgba(Rgba::new(255, 170, 60, 110)));
    }
}
```

`Field3::preview(&self, edit: &FieldEdit3) -> Result<FieldPreview3, FieldError3>` takes the same edit that `edit` takes, and gives the surface of what it would change: for a carve the ground that would go, for a fill the ground that would come, for paint the ground that would be painted. `push_field_preview` draws it see-through, with the alpha of the colour.

## Why not simply draw the brush

A see-through ball at the drill is simple and says little. Half of it is in the air, where nothing happens, and the half that counts is hidden in the ground. A player who looks along their own drill has the eye inside it and sees nothing. What the player asks is "what goes away if I press now", and the field can answer that exactly, with the same samples and the same rounding as the edit. So the preview is the outside of the change, not of the brush.

## How it is found

Each sample `was` near the brush is read, and `now` is what `edit` would write, from the same function. The change is a solid of its own:

- carve: in the ground before and not after, `max(was, -now)`
- fill: not before and after, `max(now, -was)`
- paint: in the ground and in the shape, `max(was, shape)`, and its absolute value where the ground is made of the paint already

These are the ordinary rules for cutting one shape from another. Where the edit changes nothing, `now` is `was`, and `max(was, -was)` is never below zero, so nothing shows. The samples go into a field without a formula, and the function that already makes the triangles of a field makes these too. Where the ground is uncut above the change, the samples are the same as the ground's, so the preview lies exactly on it. In the cells along the rim one point stands for both surfaces and would lie between them, under the ground, so there it is lifted onto the ground.

Every chunk near the brush is written, not only those that change, or a surface that ends at the side of a chunk would lie wrong. The block below a chunk on each axis is asked too, since it has the sides between them.

The field is not changed: `preview` takes `&self`, and nothing it gives back is kept in a state. The errors are those of `edit` for a bad brush. Only `Full` is not found out, since it depends on how many chunks are dug already. `ground.clone().edit(&brush)` says it, and a clone is cheap. A game that wants a red preview for a refused dig asks that.

## How it is drawn

As debug lines are: a list of its own beside the items (in `DrawList3d::EMPTY` and `is_empty` too), so no `match` on `DrawItem3d` changes, no light, no shadow, no fog, and nothing in the depth, normal, id and wireframe passes. The corners go to the graphics card every frame, 16 bytes each. A drill 2.5 metres wide in cells of a quarter metre has about 1,500 triangles, 72 KB. A list keeps at most 131,072 triangles, and a preview past that is left out whole.

Two passes over the same corners:

1. The sides that face away, without asking the depth, at half the alpha. They are the walls of the hole that would be, seen through the ground.
2. The sides that face the eye, where nothing is in front of them. They are the ground that would go, or the lump that would come. They are pulled a 64th nearer, four times as much as debug lines, so that the ground they lie on does not show through.

The colour is a little darker on sides that point down, so that a shape can be read.

It is not smoothed between ticks. The ground is not either, and the preview belongs to the ground.

## Steps

1. `Field3::preview`, with tests: the volume inside the preview is what `edit` reports as added less what it reports as taken, within a tenth and for brushes whose sides do not lie on the grid, its points lie on the ground before or after, the field's hash stays, bad brushes give the errors of `edit`.
2. The list, the corners and the two passes, with a picture test.
3. The `dig` sample shows it always, since its state does not know the button and should not have to, and docs. While the drill works there is little left to change, so it fades by itself.

## Limits

- Sides of one preview that lie behind one another add up, so a ring looks stronger where it overlaps.
- The far sides show through everything, also through a wall or a creature nearer than the ground.
- A fill also gives ground that it overlaps its own material, two cells deep at most. The preview shows only what is new.
- A change that moves the surface by less than a cell without reaching a sample is not shown.
- An eye inside a fill sees only its far sides.
- It is no simpler for a far brush.
