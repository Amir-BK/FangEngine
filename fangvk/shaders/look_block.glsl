// The look's uniform block, for look.glsl and water.vert.
layout(set = LK_SET, binding = 1) uniform Look {
    mat4 cascade[4]; // from the renderer's space to the shadow map of each distance: x and y 0 to 1, z the depth
    vec4 texel;      // the size of one texel of each, renderer units
    vec4 origin;     // where the renderer's origin is in the world (x, z; repeats every 4096 units); z: the time, seconds; w: 0, or 1 + the wind with a sea
    vec4 vol;        // the volumetric clouds (clouds.rs): xy from places of this frame to theirs, z their base, w 1 with them on (else 0)
} lk;
