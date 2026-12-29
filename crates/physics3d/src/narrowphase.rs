use crate::field_contacts::{field_contacts, first_contact};
use crate::field_sets::{MoreSets, is_ball, is_ground, sides};
use crate::types::*;
use crate::world::{ColliderRecord, ContactPoint3, FixedPhysics3d, Manifold3};
use fixed::{Fx, QuatFx, Vec3Fx};
use geom3d::{
    Contact3, Convex3, capsule_vs_sphere, contact_convex3, obb_vs_obb_sat, sphere_vs_obb,
    sphere_vs_sphere,
};
use std::collections::BTreeMap;

impl FixedPhysics3d {
    pub fn collect_manifolds(&mut self) -> Vec<Manifold3> {
        let pairs = self.broadphase_pairs();
        let sets = self.manifolds_for_pairs(&pairs);
        sets.into_iter().map(|(_, m)| m).collect()
    }

    /// All sets of contacts, each with its number. Those of one pair follow each other.
    pub(crate) fn manifolds_for_pairs(
        &mut self,
        pairs: &[(Collider3dId, Collider3dId)],
    ) -> Vec<(u8, Manifold3)> {
        let mut next_more = MoreSets::new();
        let mut next: BTreeMap<(Collider3dId, Collider3dId), Manifold3> = BTreeMap::new();
        let half = Fx::ratio(1, 2);
        for &(a, b) in pairs {
            let (ca, cb) = (&self.colliders[&a], &self.colliders[&b]);
            let (ba, bb) = (&self.bodies[&ca.def.body], &self.bodies[&cb.def.body]);
            if ba.sleeping && bb.sleeping && !ca.def.is_sensor && !cb.def.is_sensor {
                if let Some(m) = self.manifolds.get(&(a, b)) {
                    next.insert((a, b), m.clone());
                }
                continue;
            }
            let ground = is_ground(ca) || is_ground(cb);
            // Ground stands still, and an edit of it wakes the bodies beside it.
            if ground
                && (ba.sleeping || bb.sleeping)
                && !(ca.def.is_sensor || cb.def.is_sensor)
                && let Some(m) = self.manifolds.get(&(a, b))
            {
                next.insert((a, b), m.clone());
                let more = self.more_sets.range((a, b, 1)..=(a, b, u8::MAX));
                next_more.extend(more.map(|(key, m)| (*key, m.clone())));
                continue;
            }
            let (pa, ra) = self.collider_pose(&ba.pose, &ca.def);
            let (pb, rb) = self.collider_pose(&bb.pose, &cb.def);
            let raw = pair_contacts(ca, (pa, ra), cb, (pb, rb));
            if raw.is_empty() {
                continue;
            }
            let manifold = |raw: Vec<Contact3>, old: &dyn Fn(Vec3Fx) -> (Fx, [Fx; 2])| Manifold3 {
                a,
                b,
                body_a: ca.def.body,
                body_b: cb.def.body,
                normal: raw[0].normal,
                points: (raw.into_iter().take(4))
                    .map(|c| {
                        let point = c.point_a.add_sat(c.point_b).scale_sat(half);
                        let (normal_impulse, tangent_impulse) = old(point);
                        ContactPoint3 {
                            point,
                            depth: c.depth,
                            normal_impulse,
                            tangent_impulse,
                        }
                    })
                    .collect(),
                friction: ca.def.friction.min(cb.def.friction),
                restitution: ca.def.restitution.max(cb.def.restitution),
                is_sensor: ca.def.is_sensor || cb.def.is_sensor,
            };
            if ground {
                for (set, raw) in (0..).zip(sides(raw, is_ball(ca) || is_ball(cb))) {
                    let normal = raw[0].normal;
                    let m = manifold(raw, &|point| self.old_impulses((a, b), normal, point));
                    if set == 0 {
                        next.insert((a, b), m);
                    } else {
                        next_more.insert((a, b, set), m);
                    }
                }
                continue;
            }
            let prev = self.manifolds.get(&(a, b));
            let old = |point: Vec3Fx| {
                let near = |p: &&ContactPoint3| p.point.sub_sat(point).length_sq_raw() <= 1 << 24;
                let old = prev.and_then(|m| m.points.iter().find(near));
                old.map_or((Fx::ZERO, [Fx::ZERO; 2]), |p| {
                    (p.normal_impulse, p.tangent_impulse)
                })
            };
            next.insert((a, b), manifold(raw, &old));
        }
        (self.manifolds, self.more_sets) = (next, next_more);
        let keys = self.manifolds.keys();
        let all = keys.flat_map(|&(a, b)| self.sets_of(a, b));
        all.map(|(set, m)| (set, m.clone())).collect()
    }

    pub fn insert_two_overlapping_boxes_and_collect_manifolds(
        &mut self,
        offset: Vec3Fx,
    ) -> Vec<Manifold3> {
        let half = Fx::ratio(1, 2);
        let shape = ColliderShape3d::Convex(Convex3::Box3 {
            half_extents: Vec3Fx::splat(half),
        });
        let kind = BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: false,
        };
        for position in [self.cfg.origin, self.cfg.origin.offset(offset)] {
            let body = self.add_body(Body3dDef {
                kind,
                pose: Pose3 {
                    position,
                    rotation: QuatFx::IDENTITY,
                },
                velocity: Velocity3::default(),
            });
            self.add_collider(Collider3dDef {
                body,
                local_pos: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                shape: shape.clone(),
                filter: CollisionFilter::ALL,
                friction: half,
                restitution: Fx::ZERO,
                is_sensor: false,
            });
        }
        self.collect_manifolds()
    }
}

fn pair_contacts(
    ca: &ColliderRecord,
    a_tr: (Vec3Fx, QuatFx),
    cb: &ColliderRecord,
    b_tr: (Vec3Fx, QuatFx),
) -> Vec<Contact3> {
    use ColliderShape3d as S;
    let (pa, ra) = a_tr;
    let (pb, rb) = b_tr;
    let flip = matches!(
        (&ca.def.shape, &cb.def.shape),
        (
            S::TriMesh(_) | S::HeightField(_) | S::Field(_),
            S::Convex(_)
        )
    );
    let ((sa, pa, ra), (sb, pb, rb)) = if flip {
        ((&cb.def.shape, pb, rb), (&ca.def.shape, pa, ra))
    } else {
        ((&ca.def.shape, pa, ra), (&cb.def.shape, pb, rb))
    };
    if let (S::Convex(a), S::Convex(b)) = (sa, sb) {
        return convex_pair(a, (pa, ra), b, (pb, rb));
    }
    let S::Convex(c) = sa else {
        return Vec::new();
    };
    let mut v = Vec::new();
    let inv = rb.conjugate();
    let (lp, lr) = (inv.rotate(pa.sub_sat(pb)), inv.mul(ra));
    match sb {
        S::TriMesh(m) => m.contacts_convex(c, lp, lr, &mut v),
        S::HeightField(h) => h.contacts_convex(c, lp, lr, &mut v),
        S::Field(f) if ca.def.is_sensor || cb.def.is_sensor => {
            v.extend(first_contact(f, c, lp, lr));
        }
        S::Field(f) => v = field_contacts(f, c, lp, lr),
        S::Convex(_) => {}
    }
    for c in &mut v {
        c.normal = rb.rotate(c.normal);
        c.point_a = pb.add_sat(rb.rotate(c.point_a));
        c.point_b = pb.add_sat(rb.rotate(c.point_b));
        if flip {
            c.normal = c.normal.neg();
            std::mem::swap(&mut c.point_a, &mut c.point_b);
        }
    }
    v
}

fn convex_pair(
    a: &Convex3,
    a_tr: (Vec3Fx, QuatFx),
    b: &Convex3,
    b_tr: (Vec3Fx, QuatFx),
) -> Vec<Contact3> {
    use Convex3 as C;
    let ((pa, ra), (pb, rb)) = (a_tr, b_tr);
    if let (C::Box3 { half_extents: ha }, C::Box3 { half_extents: hb }) = (a, b) {
        return box_box_contacts((pa, ra, *ha), (pb, rb, *hb));
    }
    let single = match (a, b) {
        (C::Sphere { radius: r1 }, C::Sphere { radius: r2 }) => sphere_vs_sphere(pa, *r1, pb, *r2),
        (C::Sphere { radius }, C::Box3 { half_extents }) => {
            sphere_vs_obb(pa, *radius, pb, rb, *half_extents)
        }
        (C::Box3 { half_extents }, C::Sphere { radius }) => {
            sphere_vs_obb(pb, *radius, pa, ra, *half_extents).map(|mut c| {
                c.normal = c.normal.neg();
                std::mem::swap(&mut c.point_a, &mut c.point_b);
                c
            })
        }
        (
            C::CapsuleY {
                half_height,
                radius: r1,
            },
            C::Sphere { radius: r2 },
        ) => capsule_vs_sphere(pa, ra, *half_height, *r1, pb, *r2),
        _ => contact_convex3(a, pa, ra, b, pb, rb),
    };
    single.into_iter().collect()
}

fn box_box_contacts(a: (Vec3Fx, QuatFx, Vec3Fx), b: (Vec3Fx, QuatFx, Vec3Fx)) -> Vec<Contact3> {
    let ((pa, ra, ha), (pb, rb, hb)) = (a, b);
    let Some(base) = obb_vs_obb_sat(pa, ra, ha, pb, rb, hb) else {
        return Vec::new();
    };
    let basis = [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::Z];
    let (ax_a, ax_b) = (basis.map(|v| ra.rotate(v)), basis.map(|v| rb.rotate(v)));
    let best = |ax: [Vec3Fx; 3], d: Vec3Fx| {
        (0..3)
            .map(|i| (i, ax[i].dot_wide(d)))
            .max_by_key(|x| x.1.abs())
            .unwrap()
    };
    let ((ia, da), (ib, db)) = (best(ax_a, base.normal.neg()), best(ax_b, base.normal));
    let ba = (pa, ax_a, [ha.x, ha.y, ha.z]);
    let bb = (pb, ax_b, [hb.x, hb.y, hb.z]);
    let ((rp, rx, rh), (ip, ix, ih), ri, rd) = if da.abs() >= db.abs() {
        (ba, bb, ia, da)
    } else {
        (bb, ba, ib, db)
    };
    let rfn = if rd >= 0 { rx[ri] } else { rx[ri].neg() };
    let fc = rp.add_sat(rfn.scale_sat(rh[ri]));
    let (ii, idot) = best(ix, rfn);
    let ifn = if idot >= 0 { ix[ii].neg() } else { ix[ii] };
    let (iu, iv) = ((ii + 1) % 3, (ii + 2) % 3);
    let (ic, u, v) = (
        ip.add_sat(ifn.scale_sat(ih[ii])),
        ix[iu].scale_sat(ih[iu]),
        ix[iv].scale_sat(ih[iv]),
    );
    let mut poly = vec![
        ic.add_sat(u).add_sat(v),
        ic.sub_sat(u).add_sat(v),
        ic.sub_sat(u).sub_sat(v),
        ic.add_sat(u).sub_sat(v),
    ];
    for side in [(ri + 1) % 3, (ri + 2) % 3] {
        for s in [rx[side], rx[side].neg()] {
            poly = clip_plane(&poly, s, rh[side], fc);
        }
    }
    let slop = i128::from(Fx::ratio(1, 50).0);
    let pts: Vec<Contact3> = poly
        .into_iter()
        .filter_map(|p| {
            let d = p.sub_sat(fc).dot_wide(rfn) >> 16;
            let depth = Fx((-d).clamp(0, i128::from(i32::MAX)) as i32);
            (d <= slop).then_some(Contact3 {
                normal: base.normal,
                depth,
                point_a: p,
                point_b: p,
            })
        })
        .collect();
    if pts.is_empty() {
        vec![base]
    } else if pts.len() > 4 {
        let n = pts.len();
        [0, n / 4, n / 2, (3 * n) / 4].map(|k| pts[k]).into()
    } else {
        pts
    }
}

fn clip_plane(poly: &[Vec3Fx], n: Vec3Fx, limit: Fx, origin: Vec3Fx) -> Vec<Vec3Fx> {
    if poly.is_empty() {
        return Vec::new();
    }
    let dist = |p: Vec3Fx| (p.sub_sat(origin).dot_wide(n) >> 16) - i128::from(limit.0);
    let mut out = Vec::with_capacity(poly.len() + 1);
    let (mut prev, mut pd) = (*poly.last().unwrap(), dist(*poly.last().unwrap()));
    for &cur in poly {
        let cd = dist(cur);
        if (cd <= 0) != (pd <= 0) && pd != cd {
            let d = cur.sub_sat(prev);
            let l = |a: Fx, b: Fx| Fx(a.0 + ((i128::from(b.0) * pd) / (pd - cd)) as i32);
            out.push(Vec3Fx::new(l(prev.x, d.x), l(prev.y, d.y), l(prev.z, d.z)));
        }
        if cd <= 0 {
            out.push(cur);
        }
        (prev, pd) = (cur, cd);
    }
    out
}
