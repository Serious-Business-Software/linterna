use crate::accessor::ParsedGlb;
use crate::schema::{GlbJsonRoot, GlbNode};
use crate::wire::{Asset3dError, parse_glb_chunks};
use fixed::{Ieee754Error, ieee754_u32_to_fx};

fn validate_meshes(parsed: &ParsedGlb<'_>) -> Result<(), Asset3dError> {
    for prim in parsed.root.meshes.iter().flat_map(|m| &m.primitives) {
        if prim.mode != 4 {
            continue;
        }
        let &pos = prim
            .attributes
            .get("POSITION")
            .ok_or(Asset3dError::InvalidAccessor("missing POSITION"))?;
        let pos_acc = parsed.accessor(pos)?;
        if pos_acc.kind != "VEC3" || pos_acc.component_type != 5126 || pos_acc.buffer_view.is_none()
        {
            return Err(Asset3dError::InvalidAccessor(
                "POSITION must be VEC3 FLOAT with bufferView",
            ));
        }
        let vc = pos_acc.count;
        for &a in prim
            .attributes
            .values()
            .chain(prim.targets.iter().flat_map(|t| t.values()))
        {
            if parsed.accessor(a)?.count != vc {
                return Err(Asset3dError::InvalidAccessor("attribute count mismatch"));
            }
        }
        for w in parsed.read_f32_words(pos)? {
            if matches!(
                ieee754_u32_to_fx(w),
                Err(Ieee754Error::Nan | Ieee754Error::Infinite)
            ) {
                return Err(Asset3dError::NonFiniteVertex);
            }
        }
        if let Some(idx_acc) = prim.indices {
            let idxs = parsed.read_indices(idx_acc)?;
            if idxs.is_empty() || !idxs.len().is_multiple_of(3) {
                return Err(Asset3dError::InvalidTriangleCount);
            }
            if idxs.into_iter().any(|i| i >= vc) {
                return Err(Asset3dError::IndexOutOfBounds);
            }
        } else if vc == 0 || !vc.is_multiple_of(3) {
            return Err(Asset3dError::InvalidTriangleCount);
        }
    }
    Ok(())
}

/// Marks what hangs on a node: 1 while it is on the way down, 2 when all below it is done.
fn find_cycle(nodes: &[GlbNode], root: usize, state: &mut [u8]) -> Result<(), Asset3dError> {
    state[root] = 1;
    let mut way = vec![(root, nodes[root].children.iter())];
    while let Some((node, children)) = way.last_mut() {
        let Some(&child) = children.next() else {
            state[*node] = 2;
            way.pop();
            continue;
        };
        let child = child as usize;
        match state[child] {
            1 => return Err(Asset3dError::NodeCycle),
            0 => {
                state[child] = 1;
                way.push((child, nodes[child].children.iter()));
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_nodes(root: &GlbJsonRoot) -> Result<(), Asset3dError> {
    let n = root.nodes.len();
    if root
        .scenes
        .iter()
        .any(|s| s.nodes.iter().any(|&i| i as usize >= n))
    {
        return Err(Asset3dError::IndexOutOfBounds);
    }
    for node in &root.nodes {
        if node.children.iter().any(|&i| i as usize >= n)
            || node.mesh.is_some_and(|m| m as usize >= root.meshes.len())
            || node
                .skin
                .is_some_and(|s| s as usize >= root.skins.len() || u16::try_from(s).is_err())
        {
            return Err(Asset3dError::IndexOutOfBounds);
        }
        if let Some(rot) = &node.rotation {
            let mut sq = 0i128;
            for c in rot {
                let v = i128::from(c.to_q30()?);
                sq += v * v;
            }
            let one = 1i128 << 60;
            if (sq - one).abs() > one / 100 {
                return Err(Asset3dError::NonUnitQuaternion);
            }
        }
    }
    let mut state = vec![0u8; n];
    for i in 0..n {
        if state[i] == 0 {
            find_cycle(&root.nodes, i, &mut state)?;
        }
    }
    Ok(())
}

pub fn parse_and_validate_glb(bytes: &[u8]) -> Result<ParsedGlb<'_>, Asset3dError> {
    let parsed = ParsedGlb::from_chunks(parse_glb_chunks(bytes)?)?;
    validate_meshes(&parsed)?;
    validate_nodes(&parsed.root)?;
    Ok(parsed)
}
