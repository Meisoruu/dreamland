//! Сплайны: значения шума → параметры рельефа. Кубические, без выбросов: между точками кривая не выходит за их высоты.

use super::config::{Points, Shape};

pub struct Spline {
    points: Points,
    /// Наклон в каждой точке
    slopes: Vec<f64>,
}

impl Spline {
    pub fn new(points: Points) -> Self {
        assert!(points.len() > 1 && points.is_sorted_by(|a, b| a.0 < b.0), "точки сплайна идут не по порядку");
        let steps: Vec<f64> = points.windows(2).map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0)).collect();
        let slopes = (0..points.len())
            .map(|i| match (i.checked_sub(1).map(|i| steps[i]), steps.get(i)) {
                // Среднее гармоническое; на вершинах и полках наклона нет
                (Some(a), Some(&b)) if a * b > 0.0 => 2.0 * a * b / (a + b),
                _ => 0.0,
            })
            .collect();
        Self { points, slopes }
    }

    pub fn at(&self, x: f64) -> f64 {
        let p = self.points;
        let last = p.len() - 1;
        if x <= p[0].0 {
            return p[0].1;
        }
        if x >= p[last].0 {
            return p[last].1;
        }
        let i = p.iter().rposition(|q| q.0 <= x).unwrap_or(0).min(last - 1);
        let ((x0, a), (x1, b)) = (p[i], p[i + 1]);
        let (w, t) = (x1 - x0, (x - x0) / (x1 - x0));
        let (t2, t3) = (t * t, t * t * t);
        a * (2.0 * t3 - 3.0 * t2 + 1.0)
            + b * (3.0 * t2 - 2.0 * t3)
            + w * (self.slopes[i] * (t3 - 2.0 * t2 + t) + self.slopes[i + 1] * (t3 - t2))
    }
}

pub struct TerrainSplines {
    pub height: Spline,
    pub mountains: Spline,
    pub peaks: Spline,
    pub plateau: Spline,
    pub squash: Spline,
    pub rough: Spline,
}

impl TerrainSplines {
    pub fn new(s: &Shape) -> Self {
        Self {
            height: Spline::new(s.height),
            mountains: Spline::new(s.mountains),
            peaks: Spline::new(s.peaks),
            plateau: Spline::new(s.plateau),
            squash: Spline::new(s.squash),
            rough: Spline::new(s.rough),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spline_keeps_between_its_points() {
        let s = Spline::new(&[(0.0, 1.0), (1.0, 5.0), (2.0, 5.0), (3.0, 0.0)]);
        assert_eq!((s.at(-1.0), s.at(0.0), s.at(1.0), s.at(9.0)), (1.0, 1.0, 5.0, 0.0));
        let mut was = 1.0;
        for i in 0..=100 {
            let v = s.at(f64::from(i) / 100.0);
            assert!((1.0..=5.0).contains(&v) && v >= was, "{i}: {v}");
            was = v;
        }
        assert!((s.at(1.5) - 5.0).abs() < 1e-9);
    }
}
