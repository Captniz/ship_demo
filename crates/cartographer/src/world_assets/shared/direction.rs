#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Direction {
    East,
    NorthEast,
    NorthWest,
    West,
    SouthWest,
    SouthEast,
}
impl Direction {
    pub fn offset(self) -> (i32, i32) {
        return match self {
            Direction::East => (1, 0),
            Direction::SouthEast => (0, 1),
            Direction::SouthWest => (-1, 1),
            Direction::West => (-1, 0),
            Direction::NorthWest => (0, -1),
            Direction::NorthEast => (1, -1),
        };
    }

    pub fn all() -> &'static [Direction] {
        &[
            Direction::East,
            Direction::NorthEast,
            Direction::NorthWest,
            Direction::West,
            Direction::SouthWest,
            Direction::SouthEast,
        ]
    }

    fn direction_value(self) -> u8 {
        return match self {
            Direction::East => 0,
            Direction::SouthEast => 1,
            Direction::SouthWest => 2,
            Direction::West => 3,
            Direction::NorthWest => 4,
            Direction::NorthEast => 5,
        };
    }
    /// 0 for the same direction, 3 for the opposite one.
    pub fn relative_angle(self, other: Direction) -> u8 {
        let delta = self.direction_value().abs_diff(other.direction_value());
        return if delta <= 3 { delta } else { 3 - (delta % 3) };
    }
}
