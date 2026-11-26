// The sky, for every pixel what `rustine_game::daylight::Daylight::sky_from`
// says of a direction: from the horizon's haze up to the zenith's colour,
// glowing towards a low sun; on it the stars, the moon and, where asked,
// the sun's disc. Its colours come linear from `daylight::SkyPaint`
// (`light.rs` writes them when they change), brought down by `dim` as all
// that is painted rather than lit (`light::painted_dim`), and by
// `unopened` besides: Godot opens the sky's own light with the camera,
// which what is painted on a mesh is not.
//
// What reflects the sky (the water, a wet road) takes it from the picture
// Godot keeps of it all around: the gradient and its glow, without the
// stars nor the discs, whose light the sun and the moon already give.
shader_type sky;

uniform vec3 zenith;
uniform vec3 horizon;
uniform vec3 glow;
uniform float glow_strength;
// Towards the sun and the moon.
uniform vec3 sun = vec3(0.0, 1.0, 0.0);
uniform vec3 moon = vec3(0.0, -1.0, 0.0);
// How much the stars and the moon show, 0 to 1.
uniform float stars;
uniform float moon_shown;
// The moon's colour, and how wide it is drawn, radians.
uniform vec3 moon_color = vec3(1.0);
uniform float moon_radius = 0.018;
// The sun's disc: how much of it shows (0: none), and its colour.
uniform float sun_disc;
uniform vec3 sun_color = vec3(1.0);
// How far above the sea the eye is, as a share of how far the sky is: the
// sky is a dome around the foot of where one stands, looked at higher up
// from a col.
uniform float above;
// What a painted colour is brought down by (`light::painted_dim`), and
// what Godot's own opening of the sky's light is taken out by.
uniform float dim = 1.0;
uniform float unopened = 1.0;

// The stars' white.
const vec3 STAR = vec3(0.983, 0.964, 0.905);
// How many cells of stars across half a face of the sky's cube, and how
// many of them hold a star, high up and low down: more of them low,
// where a camera behind a rider sees the sky.
const float CELLS = 34.0;
const float STARS_HIGH = 0.035;
const float STARS_LOW = 0.11;
// The sun's disc, radians: twice what it is, and the halo around it.
const float SUN_RADIUS = 0.0095;

vec3 hash3(vec3 p) {
	p = fract(p * vec3(0.1031, 0.1030, 0.0973));
	p += dot(p, p.yxz + 33.33);
	return fract((p.xxy + p.yxx) * p.zyx);
}

// A point of a face of the cube (0 to 5), from its two coordinates on it.
vec3 on_cube(float face, vec2 at) {
	if (face < 0.5) {
		return vec3(at.x, 1.0, at.y);
	} else if (face < 1.5) {
		return vec3(at.x, -1.0, at.y);
	} else if (face < 2.5) {
		return vec3(1.0, at.x, at.y);
	} else if (face < 3.5) {
		return vec3(-1.0, at.x, at.y);
	} else if (face < 4.5) {
		return vec3(at.x, at.y, 1.0);
	}
	return vec3(at.x, at.y, -1.0);
}

// How much of a star this direction shows, 0 to 1: one star at most in
// each cell of a grid on the faces of a cube around the eye.
float star_at(vec3 d) {
	vec3 a = abs(d);
	float face;
	vec2 at;
	if (a.y >= a.x && a.y >= a.z) {
		face = d.y > 0.0 ? 0.0 : 1.0;
		at = d.xz / a.y;
	} else if (a.x >= a.z) {
		face = d.x > 0.0 ? 2.0 : 3.0;
		at = d.yz / a.x;
	} else {
		face = d.z > 0.0 ? 4.0 : 5.0;
		at = d.xy / a.z;
	}
	vec2 cell = floor(at * CELLS);
	vec3 dice = hash3(vec3(cell, face * 17.0 + 3.0));
	vec3 more = hash3(vec3(cell.yx + 91.7, face * 5.0 + 11.0));
	// Where it is in its cell, clear of the edges.
	vec3 towards = normalize(on_cube(face, (cell + 0.2 + 0.6 * dice.xy) / CELLS));
	// None under the horizon's haze, more of them low down.
	float up = asin(clamp(towards.y, -1.0, 1.0));
	float share = mix(STARS_LOW, STARS_HIGH, smoothstep(0.05, 1.1, up)) * step(0.03, up);
	if (more.x >= share) {
		return 0.0;
	}
	// Most are small, a few larger.
	float radius = 0.0008 + pow(dice.z, 4.0) * 0.0013;
	float away = length(d - towards);
	return smoothstep(radius, radius * 0.45, away) * (0.55 + 0.45 * more.y);
}

void sky() {
	vec3 d = normalize(EYEDIR);
	// How high on its dome the sky is looked at: how far along the look the
	// dome is, from so far above its middle.
	float y = clamp(d.y, -1.0, 1.0);
	float along = -above * y + sqrt(above * above * (y * y - 1.0) + 1.0);
	// From a little below the horizon up to the zenith: haze for a hand's
	// width above the horizon, then quickly the sky's colour.
	float up = asin(clamp(above + along * y, -1.0, 1.0));
	float height = (up + 0.12) / (PI * 0.5 + 0.12);
	float t = clamp((height - 0.07) / 0.3, 0.0, 1.0);
	vec3 color = mix(horizon, zenith, t * t * (3.0 - 2.0 * t));
	// Towards the sun, low down, the sky glows.
	float level = length(d.xz);
	float sun_level = length(sun.xz);
	if (level > 1e-6 && sun_level > 1e-6) {
		float facing = max(dot(d.xz / level, sun.xz / sun_level), 0.0);
		float low = (1.0 - t) * (1.0 - t);
		color = mix(color, glow, facing * facing * facing * low * glow_strength);
	}
	vec3 more = vec3(0.0);
	if (!AT_CUBEMAP_PASS) {
		if (stars > 0.001) {
			color = mix(color, STAR, stars * star_at(d));
		}
		if (moon_shown > 0.02) {
			float away = length(d - normalize(moon));
			float disc = smoothstep(moon_radius, moon_radius * 0.94, away);
			color = mix(color, mix(color, moon_color, moon_shown), disc);
		}
		if (sun_disc > 0.001) {
			float away = length(d - normalize(sun));
			float disc = smoothstep(SUN_RADIUS, SUN_RADIUS * 0.85, away);
			float halo = exp(-away * away / (SUN_RADIUS * SUN_RADIUS * 18.0));
			more = sun_color * sun_disc * (6.0 * disc + 0.35 * halo);
		}
	}
	// No brighter than a painted colour can be, as the sky always was
	// (the zenith's blue of a fine day is held there); but the sun's disc.
	COLOR = (min(color * dim, vec3(1.0)) + more * dim) * unopened;
}
