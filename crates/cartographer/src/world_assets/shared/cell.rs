use super::direction::Direction;
use bevy::prelude::*;

pub const CELL_RAD: f32 = 10.0;

#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Component)]
pub struct Cell {
    pub q: i32,
    pub r: i32,
}

impl Cell {
    pub fn s(self) -> i32 {
        -self.q - self.r
    }
    pub fn new(q: i32, r: i32) -> Self {
        Cell { q, r }
    }
    pub fn neighbour(self, direction: Direction) -> Cell {
        match direction {
            _ => todo!("neighbor generation is not implemented yet"),
        }
    }

    pub fn axial_to_cart(q: f32, r: f32) -> (f32, f32) {
        let z: f32 = ((3.0f32.sqrt() * q) + (3.0f32.sqrt() / 2.0f32 * r)) * CELL_RAD;
        let x: f32 = (3.0f32 / 2.0f32 * r) * CELL_RAD;

        return (x, z);
    }
    pub fn axial_to_cart_vec(vec: &Vec2) -> Vec3 {
        let q = vec.x.clone(); //useless but for clarity
        let r = vec.y.clone(); //useless but for clarity

        let z: f32 = ((3.0f32.sqrt() * q) + (3.0f32.sqrt() / 2.0f32 * r)) * CELL_RAD;
        let x: f32 = (3.0f32 / 2.0f32 * r) * CELL_RAD;

        return Vec3 { x, y: 0.0, z };
    }
    pub fn cart_to_axial(x: f32, z: f32) -> (f32, f32) {
        let r = (2.0 * x) / (3.0 * CELL_RAD);
        let q = z / (3.0f32.sqrt() * CELL_RAD) - r / 2.0;

        return (q, r);
    }
    pub fn cart_to_axial_vec(vec: &Vec3) -> Vec2 {
        let r = (2.0 * vec.x) / (3.0 * CELL_RAD);
        let q = vec.z / (3.0f32.sqrt() * CELL_RAD) - r / 2.0;

        return Vec2 { x: q, y: r };
    }

    pub fn cart_to_axial_rounded(x: f32, z: f32) -> (i32, i32) {
        let (q, r) = Cell::cart_to_axial(x, z);

        let s = -q - r;

        let mut rq = q.round();
        let mut rr = r.round();
        let rs = s.round();

        let q_diff = (rq - q).abs();
        let r_diff = (rr - r).abs();
        let s_diff = (rs - s).abs();

        if q_diff > r_diff && q_diff > s_diff {
            rq = -rr - rs;
        } else if r_diff > s_diff {
            rr = -rq - rs;
        }

        (rq as i32, rr as i32)
    }

    pub fn cart_to_axial_rounded_vec(x: f32, z: f32) -> IVec2 {
        let (q, r) = Cell::cart_to_axial(x, z);

        let s = -q - r;

        let mut rq = q.round();
        let mut rr = r.round();
        let rs = s.round();

        let q_diff = (rq - q).abs();
        let r_diff = (rr - r).abs();
        let s_diff = (rs - s).abs();

        if q_diff > r_diff && q_diff > s_diff {
            rq = -rr - rs;
        } else if r_diff > s_diff {
            rr = -rq - rs;
        }

        IVec2 {
            x: rq as i32,
            y: rr as i32,
        }
    }

    pub fn get_transform(self) -> Transform {
        let (x, z) = Cell::axial_to_cart(self.q.val_num_f32(), self.r.val_num_f32());

        return Transform::from_xyz(x, 0.0, z);
    }
}
