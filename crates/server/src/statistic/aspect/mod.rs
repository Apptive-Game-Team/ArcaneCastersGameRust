//! Java's `UpdateTimeAspect` and `FrameIntervalAspect` are AOP advice around the loop's systems.
//! The port wraps the systems instead: the loop factory builds every system inside a
//! [`update_time_aspect::TimedSystem`] and the frame data system inside a
//! [`frame_interval_aspect::FrameIntervalRecorder`].

pub mod frame_interval_aspect;
pub mod update_time_aspect;
