// The look's uniform block, for look.glsl and water.vert.
layout(set = LK_SET, binding = 1) uniform Look {
    mat4 cascade[4]; // from the renderer's space to the shadow map of each distance: x and y 0 to 1, z the depth
    vec4 texel;      // the size of one texel of each, renderer units
    vec4 origin;     // where the renderer's origin is in the world (x, z; repeats every 4096 units); z: the time, seconds; w: 0, or 1 + the wind with a sea
    vec4 vol;        // the volumetric clouds (clouds.rs): xy from places of this frame to theirs, z their base, w 1 with them on (else 0)
    vec4 wake_about; // the wake of a boat or a swimmer (Game::wake_line), places in the renderer's space: xy its middle (x, z), z how far it reaches (0: none), w half the beam
    vec4 wake[26];   // its line, the oldest first: xy the place, z the age, 0 to 1, w how strong, 0 to 1 (below 0: the line has ended)
    vec4 join;       // the chunks' ground thins out from x to y units from the eye, and the far pass's shows there (0: none does)
    mat4 spot_vp;    // active car headlamp / player flashlight perspective shadow matrix (XY 0..1, Z 0..1)
    vec4 spot_info;  // x: active 0/1, y: 1 / SPOT_SIDE, zw: unused
} lk;
