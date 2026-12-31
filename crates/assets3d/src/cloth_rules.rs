//! Which joints of a model are cloth and how it moves: the chunk `CLTH`, as the cloth contract has it (CLO-29 and CLO-30).

use crate::animation::MAX_SKIN_JOINTS;
use crate::l3d::Enc;
use crate::l3d_dec::Dec;
use crate::l3d2::L3dView;
use crate::l3d2_meta::ensure;
use crate::verts::L3D_MAGIC;
use crate::{Asset3dError, Asset3dError::InvalidL3d};
use fixed::{Angle, Fx, Vec3Fx};
use std::collections::BTreeSet;

/// The name of the chunk. Readers that do not know it skip it.
pub const CLOTH_TAG: [u8; 4] = *b"CLTH";
const VERSION: u16 = 1;
const HEAD_LEN: u64 = 16;
const SHEET_LEN: u64 = 68;
const ROW_LEN: u64 = 32;

/// The caps of `skel3d::ClothRig3d::new`: points of all sheets together, sheets, and joints in a row.
pub(crate) const MOST_POINTS: usize = 1024;
pub(crate) const MOST_SHEETS: usize = 128;

/// The cloth of a model's first skin. The sheets are in the order of the bytes of their names, which a pack does not have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClothRules3d {
    /// How many joints the skin has.
    pub joints: u32,
    pub sheets: Vec<ClothSheetRule3d>,
}

/// Rows of joints that are one piece of cloth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClothSheetRule3d {
    /// Side by side, in order.
    pub rows: Vec<ClothRowRule3d>,
    /// Whether the last row is also beside the first.
    pub closed: bool,
    pub feel: ClothFeelRule3d,
}

/// Joints that hang one on the other. Those between the two are found by going up from the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClothRowRule3d {
    pub first: u16,
    pub last: u16,
    /// Where the last joint's bone ends, in its own space. `ZERO` asks the skeleton.
    pub tail: Vec3Fx,
    /// Away from the body, in the axes of the first joint at rest.
    pub out: Vec3Fx,
}

/// How a sheet moves. `skel3d::ClothFeel3d` says what each of them does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClothFeelRule3d {
    pub hertz: [Fx; 2],
    pub damping: Fx,
    pub gravity: Fx,
    pub drag: Fx,
    pub wind: Fx,
    pub radius: Fx,
    /// A bit for each group of colliders that pushes it.
    pub groups: u32,
    pub back: [Fx; 2],
    pub bend: Angle,
    pub swing: Angle,
    pub fold: Fx,
    pub give: Fx,
    pub shear: Fx,
}

impl ClothFeelRule3d {
    /// The ranges to which `skel3d::ClothRig3d::new` brings its settings.
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        let within = |v: Fx, low: i32, high: i32| (low * 65_536..=high * 65_536).contains(&v.0);
        let both = |v: [Fx; 2], high| v.iter().all(|&v| within(v, 0, high));
        let half = Angle::HALF_TURN;
        let checks = [
            (both(self.hertz, 20), "hertz is not from 0 to 20"),
            (within(self.damping, 0, 60), "damping is not from 0 to 60"),
            (
                within(self.gravity, -200, 200),
                "gravity is not from -200 to 200",
            ),
            (within(self.drag, 0, 1), "drag is not from 0 to 1"),
            (within(self.wind, 0, 10), "wind is not from 0 to 10"),
            (within(self.radius, 0, 4), "radius is not from 0 to 4"),
            (both(self.back, 32), "back is not from 0 to 32"),
            (self.bend <= half, "bend is above 180 degrees"),
            (self.swing <= half, "swing is above 180 degrees"),
            (within(self.fold, 0, 1), "fold is not from 0 to 1"),
            (within(self.give, 1, 4), "give is not from 1 to 4"),
            (within(self.shear, 1, 4), "shear is not from 1 to 4"),
        ];
        let wrong = checks.iter().find(|(good, _)| !good);
        wrong.map_or(Ok(()), |(_, why)| Err(why))
    }
}

impl ClothRules3d {
    pub fn is_empty(&self) -> bool {
        self.sheets.is_empty()
    }

    fn check(&self) -> Result<(), Asset3dError> {
        let count = self.joints as usize;
        ensure((1..=MAX_SKIN_JOINTS).contains(&count), "cloth joint count")?;
        let rows = self.sheets.iter().map(|s| s.rows.len()).sum();
        check_counts(self.sheets.len(), rows)?;
        let mut ends = BTreeSet::new();
        for sheet in &self.sheets {
            ensure(!sheet.rows.is_empty(), "a sheet of cloth without rows")?;
            let ring = !sheet.closed || sheet.rows.len() >= 3;
            ensure(ring, "a closed sheet of cloth with fewer than three rows")?;
            sheet.feel.check().map_err(InvalidL3d)?;
            for row in &sheet.rows {
                let there = u32::from(row.first.max(row.last)) < self.joints;
                ensure(there, "a row of cloth on no joint")?;
                let once =
                    ends.insert(row.first) && (row.last == row.first || ends.insert(row.last));
                ensure(once, "a joint that is in a cloth twice")?;
                ensure(
                    row.out != Vec3Fx::ZERO,
                    "a row of cloth whose out has no length",
                )?;
            }
        }
        Ok(())
    }

    /// The bytes of the chunk. Rules without a sheet have none.
    pub fn encode(&self) -> Result<Vec<u8>, Asset3dError> {
        self.check()?;
        let mut e = Enc(Vec::new());
        e.u16(VERSION);
        e.u16(0);
        let rows: usize = self.sheets.iter().map(|s| s.rows.len()).sum();
        let head = [self.joints, self.sheets.len() as u32, rows as u32];
        head.into_iter().for_each(|n| e.u32(n));
        for ClothSheetRule3d { rows, closed, feel } in &self.sheets {
            e.u32(u32::from(*closed));
            e.u32(rows.len() as u32);
            let ones = [
                feel.damping,
                feel.gravity,
                feel.drag,
                feel.wind,
                feel.radius,
            ];
            feel.hertz.into_iter().chain(ones).for_each(|v| e.fx(v));
            e.u32(feel.groups);
            feel.back.into_iter().for_each(|v| e.fx(v));
            [feel.bend, feel.swing].into_iter().for_each(|a| e.u32(a.0));
            let last = [feel.fold, feel.give, feel.shear];
            last.into_iter().for_each(|v| e.fx(v));
        }
        for (i, sheet) in (0u16..).zip(&self.sheets) {
            for row in &sheet.rows {
                [i, row.first, row.last, 0]
                    .into_iter()
                    .for_each(|n| e.u16(n));
                e.vec3(row.tail);
                e.vec3(row.out);
            }
        }
        Ok(e.0)
    }

    /// The cloth in a packed `.l3d`, or none if it has none.
    pub fn decode(l3d: &[u8]) -> Result<Self, Asset3dError> {
        if l3d.starts_with(&L3D_MAGIC) {
            return Ok(Self::default());
        }
        L3dView::parse(l3d)?.cloth_rules()
    }

    fn read(raw: &[u8]) -> Result<Self, Asset3dError> {
        let mut d = Dec(raw);
        ensure(d.u16()? == VERSION, "cloth version")?;
        ensure(d.u16()? == 0, "cloth reserved")?;
        let [joints, sheets, rows] = [d.u32()?, d.u32()?, d.u32()?];
        // Nothing is reserved for more than the bytes that are there.
        let want = HEAD_LEN + SHEET_LEN * u64::from(sheets) + ROW_LEN * u64::from(rows);
        ensure(want == raw.len() as u64, "cloth length")?;
        check_counts(sheets as usize, rows as usize)?;
        let made = (0..sheets).map(|_| dec_sheet(&mut d));
        let made: Vec<(ClothSheetRule3d, u32)> = made.collect::<Result<_, _>>()?;
        let all: u64 = made.iter().map(|(_, count)| u64::from(*count)).sum();
        ensure(all == u64::from(rows), "cloth row count")?;
        let mut rules = Self {
            joints,
            sheets: Vec::with_capacity(made.len()),
        };
        for (i, (mut sheet, count)) in (0u16..).zip(made) {
            let rows = (0..count).map(|_| dec_row(&mut d, i));
            sheet.rows = rows.collect::<Result<_, _>>()?;
            rules.sheets.push(sheet);
        }
        rules.check()?;
        Ok(rules)
    }
}

impl L3dView<'_> {
    /// The cloth of the model, or none if the pack has none.
    pub fn cloth_rules(&self) -> Result<ClothRules3d, Asset3dError> {
        match self.chunk_entry(CLOTH_TAG) {
            Some(_) => ClothRules3d::read(&self.chunk_bytes(CLOTH_TAG)?),
            None => Ok(ClothRules3d::default()),
        }
    }
}

/// What can be said without the skeleton: a row has two points or more.
fn check_counts(sheets: usize, rows: usize) -> Result<(), Asset3dError> {
    ensure(sheets > 0, "cloth without a sheet")?;
    ensure(sheets <= MOST_SHEETS, "more than 128 sheets of cloth")?;
    ensure(rows <= MOST_POINTS / 2, "more than 1024 points of cloth")
}

/// A sheet that has no rows yet, and how many it will have.
fn dec_sheet(d: &mut Dec<'_>) -> Result<(ClothSheetRule3d, u32), Asset3dError> {
    let closed = d.u32()?;
    ensure(closed <= 1, "cloth closed is not 0 or 1")?;
    let count = d.u32()?;
    let feel = ClothFeelRule3d {
        hertz: [d.fx()?, d.fx()?],
        damping: d.fx()?,
        gravity: d.fx()?,
        drag: d.fx()?,
        wind: d.fx()?,
        radius: d.fx()?,
        groups: d.u32()?,
        back: [d.fx()?, d.fx()?],
        bend: Angle(d.u32()?),
        swing: Angle(d.u32()?),
        fold: d.fx()?,
        give: d.fx()?,
        shear: d.fx()?,
    };
    let sheet = ClothSheetRule3d {
        rows: Vec::new(),
        closed: closed == 1,
        feel,
    };
    Ok((sheet, count))
}

fn dec_row(d: &mut Dec<'_>, sheet: u16) -> Result<ClothRowRule3d, Asset3dError> {
    ensure(d.u16()? == sheet, "cloth row order")?;
    let [first, last] = [d.u16()?, d.u16()?];
    ensure(d.u16()? == 0, "cloth reserved")?;
    Ok(ClothRowRule3d {
        first,
        last,
        tail: d.vec3()?,
        out: d.vec3()?,
    })
}
