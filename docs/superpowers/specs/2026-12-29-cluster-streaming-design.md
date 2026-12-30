# Streaming for large 3D models

Status: one adversarial round, whose nine findings are worked in. A clustered model is loaded whole today: all its vertices and all its simpler clusters go to the graphics card at the first draw. This loads only the parts that the cameras need, in a fixed amount of graphics memory.

## What a game sees

- `"stream": true` on a model in `assets.json`. Nothing else has to change: the model is drawn with the same `DrawItem3d::Mesh`.
- `DrawList3d::set_streaming_memory(mebibytes)`, 64 unless set. It is for all streamed models together. What does not fit is drawn coarser, never left out.
- `Renderer3d::streaming()` says how many parts are loaded, wanted and missing, for tools and tests.

It works on every platform the 3D renderer works on, the browser too, because it needs only buffers, `write_buffer` and `draw_indexed` with whole buffers bound (no base vertex, no storage buffers, no threads).

## What "loading" means here

A pack is `&'static [u8]` inside the program. On a computer or a phone the system reads those bytes from disk when they are first touched, so a part that is never needed is never read. In a browser the whole program is downloaded first, so streaming saves graphics memory and the time to unpack there, not the download. The docs have to say this plainly. Loading over the network is not part of this.

## The pack

The packer turns the clusters of each part into pages just before it writes the pack, which then differs in this:

- `VERT` and `INDX` of each clustered part hold only its **root**: the clusters that nothing replaces, with only the vertices they use. The part's one version is the root. A reader that knows nothing of streaming (wireframe, `decode_l3d`, a see-through override) so draws or reads a whole, coarse mesh.
- `CLUS` is gone. A new chunk `PDIR` holds, for each part: the groups (error, page), the clusters (made by, used by, index count, box) with those of the root first and then page by page, and the pages (place in `PAGE`, stored length, vertex count, index count, CRC-32).
- A new chunk `PAGE` holds the pages, each deflated by itself: vertices in the part's own format, then `u16` indices into them.
- A page holds all the clusters that some groups replace. A group is never split, since either all or none of them are needed. Groups fill a page in order of a space-filling curve within each level, until 122,880 bytes of vertices or 16,383 indices. The largest group (8 clusters of 128 triangles, no shared vertex, 40 bytes each) fits exactly, and a larger one, which the packer never makes, is refused. Pages are numbered from the coarsest level down. The chunk may be as large as that of the textures, 1 GiB.

`L3dView::parse` checks the CRC of every chunk, which would read the whole file. For `PAGE` alone it does not, and each page is checked when it is loaded. `verify_full_sha256` still covers everything. `PDIR` is checked like `CLUS`: rising errors, no cycles, every group used and made, sums that match, boxes that are numbers, pages inside the chunk. The part's own box, by which it is culled as a whole, is that around all clusters, not around the root, which can lack a spur.

`stream` with `keep_edges` is refused. A streamed model with no part large enough for clusters is packed as before, with a warning.

## Choosing

`ClusterTree` decides for each group whether the clusters it was made from are drawn ("refined") or the simpler ones. Refined sets are closed upwards: when a group is refined, so is each group that uses what it made. Now a group may only be refined when it is **available**: its page is loaded, and every group that uses what it made is available too. Groups are walked from the largest error to the smallest to find that, then picked as before with `refined = available and (a maker is refined, or its error shows)`. When a maker is refined, it was available, so this group is too, so the set stays closed and exactly one version of each place is drawn. The root needs no page. So there is never a hole.

## Wanting

Before a frame is packed, the renderer walks the draws of streamed parts of all its cameras. For each group whose error shows (as `pick` decides it, whatever is loaded) it wants the group's page, with a priority: first whether any cluster of the group is in view, then the error in allowed pixels. Groups are walked by rising error, and each gets at least the priority of the groups that made what it replaces, which cannot be drawn without it. An error that is not a number counts as endless. For a page the highest of its groups counts, for several cameras or copies the highest of those.

The **chosen** pages are the first ones in that order, equal ones by part and page number, so the coarser first, that fit in the memory. This depends only on the draw list, the size of the picture and the quality.

## Loading and dropping

Memory is slots of 188,416 bytes: room for the vertices of a page, and for its indices as `u32` that count from the start of the slot's block. Slots come in blocks of 32, each a vertex and an index buffer, made when needed. The last one is smaller when the memory ends within it. The memory counts pages, not roots and textures.

- **In a running game**, up to 4 chosen pages that are missing are loaded in each frame, in order, before the frame is packed. Each goes to a free slot, or to that of the page not chosen that was used longest ago. What is drawn uses every loaded page.
- **In a capture** all chosen pages are loaded before the frame is packed, and only chosen pages count as loaded, whatever else is still there from before. So a capture depends on the draw list alone, not on what was drawn earlier. `Capturer` turns this on in the renderer, and pictures and diagnostic passes share the step that wants, chooses and loads. Rigid parts of models drawn with a skeleton go through it too.
- A page not chosen for 300 frames is dropped, and a block without pages gives its memory back. Frames without anything 3D count.

A page that is damaged stays chosen, so that captures do not depend on when it was found, but is not loaded again and is reported once as other damage is. The coarser version is drawn in its place.

The simulation never sees any of this. A rewound live game may show coarser parts for some frames, as after a jump of the camera, and its captures are the same.

## Drawing

Indices of a cut are numbers in the pack's order: the root's, a gap of 3, then a stretch of 16,386 for each page, so ranges never join across pages. When it draws, the renderer turns each range into a buffer and a place in it: the part's own buffers for the root, the block of the page's slot for others. The two places that draw cuts share one function for that. Shadows, detail views, culling and counting use the cut as today.

## Tests

- Pack: round trip, each kind of damage is refused, the triangles of root and pages are those of the clusters, a page fits always.
- Choice: random trees with random pages loaded draw each place once (the triangles of a closed mesh stay closed), nothing not loaded is picked, all loaded is equal to `pick`.
- Plan: chosen within the memory, order, least lately used, the limit for each frame, repeatable.
- Picture: all loaded equals the unstreamed model pixel for pixel; nothing loaded has no hole; a tiny memory has no hole; a capture after another view equals one from a fresh renderer; a live renderer reaches the capture's picture after some frames.

## Steps

1. The chunks in `assets3d`. 2. Cutting into pages and `assets.json`. 3. Choice and wants in `render_core`. 4. The plan. 5. Slots, loading and drawing. 6. Captures. 7. The memory setting. 8. Example, measurements and docs.

## Not covered

A streamed model with a see-through `material_override` shows its root, also close by. `inspect_3d` draws the inspected thing alone to see what hides it, and alone it may get more of the memory. Textures are loaded whole. Parts with bones, morphs or see-through materials are not streamed. The packer's limit of about 5.5 million triangles for a pack stays. `decode_l3d` of a streamed model gives the coarse mesh, so take colliders from the source, as `assets.json` does.
