//! The poses of hands closed on things, worked out off the frame: closing a hand on a thing's
//! surface points ([`closed`]) runs on the computing threads, once per thing and place in the
//! hand, and is kept. A grasp the application said ahead (`ViewerGrasps::ahead`) is ready
//! before a hand takes it; one that was not shows the tracked hand for the few frames its
//! pose takes.

use bevy::{
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, TaskPool, block_on, poll_once},
};
use fauri_input_core::{GraspShape, HandGrasp, Handedness};

use super::{HandPose, closed};

/// At most this many poses are kept; the one asked for the longest ago goes first.
const MOST_KEPT: usize = 256;

struct Kept {
    hand: Handedness,
    scale: f32,
    grasp: HandGrasp,
    pose: Option<HandPose>,
    task: Option<Task<HandPose>>,
}

/// The poses worked out and those on their way.
#[derive(Default)]
pub(crate) struct Poses(Vec<Kept>);

impl Poses {
    /// The pose of `hand` (`scale` times a real one) closed on `grasp`, once it is known:
    /// asking starts the work.
    pub(crate) fn pose(&mut self, hand: Handedness, grasp: &HandGrasp, scale: f32) -> Option<HandPose> {
        let found = self.0.iter().position(|kept| kept.hand == hand && (kept.scale - scale).abs() < 1e-3 * scale && same(&kept.grasp, grasp));
        let mut kept = match found {
            Some(index) => self.0.remove(index),
            None => {
                let thing = grasp.clone();
                let task = AsyncComputeTaskPool::get_or_init(TaskPool::new).spawn(async move { closed(hand, &thing, scale) });
                Kept { hand, scale, grasp: grasp.clone(), pose: None, task: Some(task) }
            }
        };
        if let Some(pose) = kept.task.as_mut().and_then(|task| block_on(poll_once(task))) {
            (kept.pose, kept.task) = (Some(pose), None);
        }
        let pose = kept.pose;
        // The latest asked for is the last to go.
        self.0.push(kept);
        if self.0.len() > MOST_KEPT {
            self.0.remove(0);
        }
        pose
    }
}

/// Whether two grasps are the same thing in the same place, give or take the noise of the
/// application's arithmetic: a cloud is told by its points' address, not by comparing them.
pub(crate) fn same(a: &HandGrasp, b: &HandGrasp) -> bool {
    let shapes = match (&a.shape, &b.shape) {
        (GraspShape::Cloud { points: one, scale: size, .. }, GraspShape::Cloud { points: other, scale: other_size, .. }) => std::sync::Arc::ptr_eq(one, other) && size.abs_diff_eq(*other_size, 1e-3),
        (one, other) => one == other,
    };
    shapes && a.position.abs_diff_eq(b.position, 2e-3) && a.rotation.angle_between(b.rotation) < 2e-3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pose_is_worked_out_once_and_kept() {
        let grasp = HandGrasp { shape: GraspShape::Round { axis: 0, radius: 0.02, half: 0.1 }, position: Vec3::new(0.0, -0.035, -0.085), rotation: Quat::IDENTITY };
        let mut poses = Poses::default();
        let wait = |poses: &mut Poses, hand, grasp: &HandGrasp| {
            (0..2000).find_map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(1));
                poses.pose(hand, grasp, 1.0)
            })
        };
        let right = wait(&mut poses, Handedness::Right, &grasp).expect("worked out");
        assert_eq!(right, closed(Handedness::Right, &grasp, 1.0));
        // The same grasp, a hair off: at once, without more work.
        let nudged = HandGrasp { position: grasp.position + Vec3::splat(5e-4), ..grasp.clone() };
        assert_eq!((poses.pose(Handedness::Right, &nudged, 1.0), poses.0.len()), (Some(right), 1));
        // Another hand, another place: other poses.
        wait(&mut poses, Handedness::Left, &grasp).expect("worked out");
        let moved = HandGrasp { position: grasp.position + Vec3::X * 0.02, ..grasp.clone() };
        wait(&mut poses, Handedness::Right, &moved).expect("worked out");
        assert_eq!(poses.0.len(), 3);
    }
}
