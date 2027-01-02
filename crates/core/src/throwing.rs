//! Бросок яйца, какашки и снежка: скорость и набор силы. Одни числа у сервера и у линии прицела.

use crate::math::{Point, cos, sin, smoothstep};

/// Сидя с такой вещью в руке, силу копят столько секунд
pub const CHARGE: f64 = 1.6;
/// Во столько раз быстрее летит с полной силой: дальше обычного чуть больше чем вдвое
pub const MAX_POWER: f64 = 1.5;

/// Обычная скорость, блоков в секунду; None — эту вещь не бросают
pub fn speed(name: &str) -> Option<f64> {
    match name {
        "egg" => Some(12.0),
        "poop" | "snowball" => Some(15.0),
        _ => None,
    }
}

/// Сила после стольких секунд: сначала растёт медленно, у предела останавливается. До сотых, как в сообщении
pub fn power(held: f64) -> f64 {
    ((1.0 + (MAX_POWER - 1.0) * smoothstep(0.0, CHARGE, held)) * 100.0).round() / 100.0
}

/// Куда и как быстро
pub fn velocity(yaw: f64, pitch: f64, speed: f64) -> Point {
    let cp = cos(pitch);
    Point::new(-sin(yaw) * cp * speed, sin(pitch) * speed, -cos(yaw) * cp * speed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_grows_and_stops() {
        assert_eq!((power(0.0), power(CHARGE), power(60.0)), (1.0, MAX_POWER, MAX_POWER));
        let steps: Vec<f64> = (0..=16).map(|i| power(f64::from(i) * 0.1)).collect();
        assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");
    }
}
