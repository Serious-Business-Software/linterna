//! Standard operators for the fixed-point types. Each one calls the matching named method, so `a + b` and
//! `a.add(b)` give the same bits: addition and subtraction wrap, multiplication floors, and division by zero
//! returns the dividend.

use crate::fx::Fx;
use crate::quat::QuatFx;
use crate::vec2::Vec2Fx;
use crate::vec3::Vec3Fx;
use crate::world::WorldPos;
use crate::world3::WorldPos3;
use core::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

impl Add for Fx {
    type Output = Fx;
    fn add(self, rhs: Fx) -> Fx {
        Fx::add(self, rhs)
    }
}

impl AddAssign for Fx {
    fn add_assign(&mut self, rhs: Fx) {
        *self = Add::add(*self, rhs);
    }
}

impl Sub for Fx {
    type Output = Fx;
    fn sub(self, rhs: Fx) -> Fx {
        Fx::sub(self, rhs)
    }
}

impl SubAssign for Fx {
    fn sub_assign(&mut self, rhs: Fx) {
        *self = Sub::sub(*self, rhs);
    }
}

impl Mul for Fx {
    type Output = Fx;
    fn mul(self, rhs: Fx) -> Fx {
        Fx::mul(self, rhs)
    }
}

impl MulAssign for Fx {
    fn mul_assign(&mut self, rhs: Fx) {
        *self = Mul::mul(*self, rhs);
    }
}

impl Div for Fx {
    type Output = Fx;
    fn div(self, rhs: Fx) -> Fx {
        Fx::div(self, rhs)
    }
}

impl DivAssign for Fx {
    fn div_assign(&mut self, rhs: Fx) {
        *self = Div::div(*self, rhs);
    }
}

impl Add for Vec2Fx {
    type Output = Vec2Fx;
    fn add(self, rhs: Vec2Fx) -> Vec2Fx {
        Vec2Fx::add(self, rhs)
    }
}

impl AddAssign for Vec2Fx {
    fn add_assign(&mut self, rhs: Vec2Fx) {
        *self = Add::add(*self, rhs);
    }
}

impl Sub for Vec2Fx {
    type Output = Vec2Fx;
    fn sub(self, rhs: Vec2Fx) -> Vec2Fx {
        Vec2Fx::sub(self, rhs)
    }
}

impl SubAssign for Vec2Fx {
    fn sub_assign(&mut self, rhs: Vec2Fx) {
        *self = Sub::sub(*self, rhs);
    }
}

impl Mul<Fx> for Vec2Fx {
    type Output = Vec2Fx;
    fn mul(self, rhs: Fx) -> Vec2Fx {
        self.scale(rhs)
    }
}

impl MulAssign<Fx> for Vec2Fx {
    fn mul_assign(&mut self, rhs: Fx) {
        *self = Mul::mul(*self, rhs);
    }
}

impl Add for Vec3Fx {
    type Output = Vec3Fx;
    fn add(self, rhs: Vec3Fx) -> Vec3Fx {
        Vec3Fx::add(self, rhs)
    }
}

impl AddAssign for Vec3Fx {
    fn add_assign(&mut self, rhs: Vec3Fx) {
        *self = Add::add(*self, rhs);
    }
}

impl Sub for Vec3Fx {
    type Output = Vec3Fx;
    fn sub(self, rhs: Vec3Fx) -> Vec3Fx {
        Vec3Fx::sub(self, rhs)
    }
}

impl SubAssign for Vec3Fx {
    fn sub_assign(&mut self, rhs: Vec3Fx) {
        *self = Sub::sub(*self, rhs);
    }
}

impl Mul<Fx> for Vec3Fx {
    type Output = Vec3Fx;
    fn mul(self, rhs: Fx) -> Vec3Fx {
        self.scale(rhs)
    }
}

impl MulAssign<Fx> for Vec3Fx {
    fn mul_assign(&mut self, rhs: Fx) {
        *self = Mul::mul(*self, rhs);
    }
}

impl Neg for Vec3Fx {
    type Output = Vec3Fx;
    fn neg(self) -> Vec3Fx {
        Vec3Fx::neg(self)
    }
}

impl Add<Vec2Fx> for WorldPos {
    type Output = WorldPos;
    fn add(self, rhs: Vec2Fx) -> WorldPos {
        self.offset(rhs)
    }
}

impl AddAssign<Vec2Fx> for WorldPos {
    fn add_assign(&mut self, rhs: Vec2Fx) {
        *self = Add::add(*self, rhs);
    }
}

impl Sub<Vec2Fx> for WorldPos {
    type Output = WorldPos;
    fn sub(self, rhs: Vec2Fx) -> WorldPos {
        self.offset(-rhs)
    }
}

impl SubAssign<Vec2Fx> for WorldPos {
    fn sub_assign(&mut self, rhs: Vec2Fx) {
        *self = Sub::sub(*self, rhs);
    }
}

impl Neg for Fx {
    type Output = Fx;
    fn neg(self) -> Fx {
        Fx::neg(self)
    }
}

impl Neg for Vec2Fx {
    type Output = Vec2Fx;
    fn neg(self) -> Vec2Fx {
        Vec2Fx::new(Fx::neg(self.x), Fx::neg(self.y))
    }
}

/// `a - b` is the vector from `b` to `a`, the same as `b.delta_to(a)`.
impl Sub for WorldPos {
    type Output = Vec2Fx;
    fn sub(self, rhs: WorldPos) -> Vec2Fx {
        rhs.delta_to(self)
    }
}

impl Add<Vec3Fx> for WorldPos3 {
    type Output = WorldPos3;
    fn add(self, rhs: Vec3Fx) -> WorldPos3 {
        self.offset(rhs)
    }
}

impl AddAssign<Vec3Fx> for WorldPos3 {
    fn add_assign(&mut self, rhs: Vec3Fx) {
        *self = Add::add(*self, rhs);
    }
}

impl Sub<Vec3Fx> for WorldPos3 {
    type Output = WorldPos3;
    fn sub(self, rhs: Vec3Fx) -> WorldPos3 {
        self.offset(-rhs)
    }
}

impl SubAssign<Vec3Fx> for WorldPos3 {
    fn sub_assign(&mut self, rhs: Vec3Fx) {
        *self = Sub::sub(*self, rhs);
    }
}

/// `a - b` is the vector from `b` to `a`, the same as `b.delta_to(a)`.
impl Sub for WorldPos3 {
    type Output = Vec3Fx;
    fn sub(self, rhs: WorldPos3) -> Vec3Fx {
        rhs.delta_to(self)
    }
}

impl Mul<QuatFx> for QuatFx {
    type Output = QuatFx;
    fn mul(self, rhs: QuatFx) -> QuatFx {
        QuatFx::mul(self, rhs)
    }
}

impl MulAssign<QuatFx> for QuatFx {
    fn mul_assign(&mut self, rhs: QuatFx) {
        *self = Mul::mul(*self, rhs);
    }
}

impl Mul<Vec3Fx> for QuatFx {
    type Output = Vec3Fx;
    fn mul(self, rhs: Vec3Fx) -> Vec3Fx {
        self.rotate(rhs)
    }
}
