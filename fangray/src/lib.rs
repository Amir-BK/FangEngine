// fangray - a room as light makes it: textured, physically based materials (fangray::model) and a path tracer that runs on the ray
// cores of the graphics card (VK_KHR_ray_query). Light falls through openings and from lamps, bounces, mirrors and hangs in the dust.
// While one moves, the few paths a pixel gets are gathered over frames and smoothed; when one stands still they are added up until the
// picture is the plain sum. A renderer beside fangvk's, for small places seen from near: README.md.
pub mod gpu;
pub mod model;
#[rustfmt::skip]
mod spv;
pub mod sys;
pub mod tracer;
pub mod words;
