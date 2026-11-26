// The rain's drops and the snow's flakes, each falling where it is in the
// world (`falling.rs`): they start in a box around the camera, fall, and
// stop on what the square of heights around the camera says is under
// them (Godot's own collision; anything under a roof or the leaves is
// "in" it, and goes).
//
// The box goes with the camera, and they stay in it: one that the camera
// leaves behind comes back in on the other side, at the same height, as
// one more of the many ahead. So the air around a rider is as full at
// 60 km/h as standing still, and each one still falls where it is: the
// rider rides through them.
shader_type particles;

// The middle of the box now, and half its width, metres.
uniform vec3 centre = vec3(0.0);
uniform float half_wide = 20.0;
// Where they start in it: how far above its middle, and half as high.
uniform float above = 0.0;
uniform float half_high = 1.0;
// How they fall, m/s (the wind takes them along), each a little faster
// or slower: the least and the most of it.
uniform vec3 down = vec3(0.0, -9.0, 0.0);
uniform vec2 speeds = vec2(1.0, 1.0);
// How large each is: the least and the most.
uniform vec2 sizes = vec2(1.0, 1.0);
// How many of them fall, 0 to 1.
uniform float amount = 1.0;
// A streak (the rain) rather than a speck: turned and stretched along the
// way it comes at the camera, which goes by at `passing`, m/s.
uniform bool streak = false;
uniform vec3 passing = vec3(0.0);
// How far a flake wanders sideways as it falls, m/s.
uniform float wanders = 0.0;
// How many drops a drop throws up where it lands.
uniform int splashes = 0;

uint hash(uint x) {
	x = ((x >> uint(16)) ^ x) * uint(73244475);
	x = ((x >> uint(16)) ^ x) * uint(73244475);
	x = (x >> uint(16)) ^ x;
	return x;
}

// The next number of a particle's own dice, 0 to 1.
float dice(inout uint seed) {
	seed = hash(seed + 2654435769u);
	return float(seed % uint(65536)) / 65535.0;
}

void start() {
	uint seed = hash(NUMBER + uint(1) + RANDOM_SEED);
	vec3 at = vec3(dice(seed), dice(seed), dice(seed)) * 2.0 - 1.0;
	TRANSFORM[3].xyz = centre + at * vec3(half_wide, half_high, half_wide) + vec3(0.0, above, 0.0);
	float size = mix(sizes.x, sizes.y, dice(seed));
	TRANSFORM[0].xyz = vec3(size, 0.0, 0.0);
	TRANSFORM[1].xyz = vec3(0.0, size, 0.0);
	TRANSFORM[2].xyz = vec3(0.0, 0.0, size);
	// Its size, how fast it falls and where its wandering is.
	CUSTOM = vec4(size, mix(speeds.x, speeds.y, dice(seed)), dice(seed) * TAU, 0.0);
	VELOCITY = down * CUSTOM.y;
	// As it rains less, fewer of them start.
	if (dice(seed) > amount) {
		ACTIVE = false;
	}
}

void process() {
	// Godot has moved it along already, and looked at what it met.
	if (COLLIDED) {
		// On the ground it came down to, a splash; not where it only
		// found itself under a roof.
		float came = length(VELOCITY) * DELTA * 1.5 + 0.3;
		if (splashes > 0 && COLLISION_DEPTH < came) {
			mat4 landed = mat4(1.0);
			landed[3].xyz = TRANSFORM[3].xyz + COLLISION_NORMAL * COLLISION_DEPTH;
			for (int i = 0; i < splashes; i++) {
				emit_subparticle(landed, vec3(0.0), vec4(0.0), vec4(0.0), FLAG_EMIT_POSITION);
			}
		}
		ACTIVE = false;
	}
	// Kept in the box as the camera goes.
	vec2 off = TRANSFORM[3].xz - centre.xz;
	off = mod(off + vec2(half_wide), vec2(2.0 * half_wide)) - vec2(half_wide);
	TRANSFORM[3].xz = centre.xz + off;

	VELOCITY = down * CUSTOM.y;
	if (wanders > 0.0) {
		float high = TRANSFORM[3].y;
		VELOCITY.x += wanders * sin(TIME * 0.9 + CUSTOM.z + high * 0.7);
		VELOCITY.z += wanders * cos(TIME * 0.7 + CUSTOM.z * 1.7 + high * 0.5);
	}
	if (streak) {
		vec3 coming = VELOCITY - passing;
		float fast = length(coming);
		vec3 along = coming / max(fast, 0.001);
		vec3 across = normalize(cross(along, vec3(0.0, 0.0, 1.0)));
		vec3 third = cross(across, along);
		// Longer as it comes faster, as a streak is what the eye keeps
		// of a drop.
		float reach = CUSTOM.x * clamp(fast / max(length(down), 0.001), 1.0, 2.2);
		TRANSFORM[0].xyz = across * CUSTOM.x;
		TRANSFORM[1].xyz = along * reach;
		TRANSFORM[2].xyz = third * CUSTOM.x;
	}
}
