//! The path of the mouse between two points.

use std::time::Duration;

use rand::{Rng, RngExt};
use rand_distr::{Distribution, StandardNormal};

/// A place on the screen, in the unit of the mouse.
pub type Point = (f32, f32);

/// The time between two points of a path.
const STEP: Duration = Duration::from_millis(8);

/// A path that bends a little. It starts slowly and it stops slowly.
///
/// `size` is the size of the target. A small target that is far away needs
/// more time, as the law of Fitts says.
pub fn path(from: Point, to: Point, size: f32, speed: f32, random: &mut impl Rng) -> Vec<Point> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let distance = dx.hypot(dy);
    let seconds = 0.08 + 0.09 * (distance / size + 1.0).log2();
    let seconds = seconds * random.random_range(0.85..1.2) / speed;
    let steps = (seconds / STEP.as_secs_f32()).ceil().max(2.0) as usize;
    // The two middle points of the curve are beside the straight line.
    let bend = random.random_range(-0.12..0.12_f32);
    let side = |along: f32, bend: f32| {
        (
            from.0 + dx * along - dy * bend,
            from.1 + dy * along + dx * bend,
        )
    };
    let first = side(0.3, bend);
    let second = side(0.7, bend * random.random_range(0.4..1.1));
    let mut points: Vec<Point> = (1..steps)
        .map(|step| {
            let time = step as f32 / steps as f32;
            // The speed and the acceleration are 0 at the two ends.
            let t = time.powi(3) * (time * (time * 6.0 - 15.0) + 10.0);
            let u = 1.0 - t;
            let mix = |a: f32, b: f32, c: f32, d: f32| {
                u.powi(3) * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t.powi(3) * d
            };
            (
                mix(from.0, first.0, second.0, to.0),
                mix(from.1, first.1, second.1, to.1),
            )
        })
        .collect();
    points.push(to);
    points
}

pub fn step(speed: f32) -> Duration {
    // A high speed has fewer points and not shorter steps.
    STEP.min(STEP.div_f32(speed.min(1.0)))
}

/// A place near the middle of a square. It is never near the edge.
pub fn near(middle: Point, size: f32, random: &mut impl Rng) -> Point {
    let mut offset = || {
        let value: f32 = StandardNormal.sample(random);
        value.clamp(-2.5, 2.5) * size * 0.08
    };
    (middle.0 + offset(), middle.1 + offset())
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn a_path_ends_at_its_target_and_has_no_jump() {
        let mut random = StdRng::seed_from_u64(1);
        for _ in 0..200 {
            let to = (500.0, 320.0);
            let points = path((100.0, 80.0), to, 70.0, 1.0, &mut random);
            assert_eq!(*points.last().unwrap(), to);
            let mut before = (100.0, 80.0);
            for point in points {
                let jump = (point.0 - before.0).hypot(point.1 - before.1);
                assert!(jump < 60.0, "{jump}");
                before = point;
            }
        }
    }

    #[test]
    fn a_longer_way_takes_more_time() {
        let mean = |x: f32| {
            let mut random = StdRng::seed_from_u64(2);
            let mut count = || path((0.0, 0.0), (x, 0.0), 70.0, 1.0, &mut random).len();
            (0..100).map(|_| count()).sum::<usize>() / 100
        };
        assert!(mean(490.0) > mean(70.0) * 3 / 2);
        // The longest way on a board takes less than one second.
        assert!(step(1.0) * (mean(700.0) as u32) < Duration::from_secs(1));
    }

    #[test]
    fn a_place_in_a_square_is_inside_of_it() {
        let mut random = StdRng::seed_from_u64(3);
        let places: Vec<Point> = (0..2000)
            .map(|_| near((0.0, 0.0), 50.0, &mut random))
            .collect();
        assert!(
            places
                .iter()
                .all(|p| p.0.abs() <= 10.0 && p.1.abs() <= 10.0)
        );
        assert!(places.iter().any(|p| p.0.abs() > 5.0));
    }
}
