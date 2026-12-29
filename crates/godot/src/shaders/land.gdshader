// The squares of the world (the ground and all that stands on it): for
// every pixel what the one material is (`mesh::material`: the colour in
// the corners, kept in sRGB and read back as linear, on a rough surface
// that reflects little), and the ground's answer to the rain, which that
// material cannot give: what a road is made of says in its colour how
// much it shines when wet (`rustine_game::geometry::shining`: its fourth
// number, 1 less it), and `wet` how wet the ground is
// (`rustine_game::weather::Weather::soaked`). Dry, it is that material
// to the pixel.
//
// It leaves the corners where they are: Godot then draws the squares'
// shadows and depth with what it draws every plain surface's.
shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, diffuse_burley, specular_schlick_ggx;

// How wet the ground is, 0 to 1.
uniform float wet = 0.0;

// How dark a soaked road is against a dry one, how rough a damp one and a
// puddle are (a dry one 0.92), and how much a wet one reflects (dry 0.08).
const float SOAKED = 0.68;
const float DAMP = 0.38;
const float PUDDLE = 0.05;
const float REFLECTS = 0.5;

// A number from a square of the ground, 0 to 1, always the same.
float dice(vec2 square) {
	uvec2 q = uvec2(ivec2(floor(square))) * uvec2(1597334673u, 3812015801u);
	uint n = (q.x ^ q.y) * 1597334673u;
	return float(n) * (1.0 / 4294967295.0);
}

// The same, smooth from a square to the next.
float uneven(vec2 at) {
	vec2 square = floor(at);
	vec2 f = fract(at);
	f = f * f * (3.0 - 2.0 * f);
	return mix(
			mix(dice(square), dice(square + vec2(1.0, 0.0)), f.x),
			mix(dice(square + vec2(0.0, 1.0)), dice(square + vec2(1.0, 1.0)), f.x),
			f.y);
}

// How much of what things are made of shows, 0 (flat colours) to 1.
uniform float matter = 0.0;

varying vec3 spot;
varying flat vec3 faces;
varying flat float corner;

vec2 dice2(vec2 square) {
	return vec2(dice(square), dice(square + vec2(57.0, 113.0)));
}

// Stones lying against each other: how far a point is from the joint
// between two (x), and the number of its stone (y).
vec2 stones(vec2 at) {
	vec2 square = floor(at);
	float first = 9.0;
	float second = 9.0;
	float stone = 0.0;
	for (int j = -1; j <= 1; j++) {
		for (int i = -1; i <= 1; i++) {
			vec2 one = square + vec2(float(i), float(j));
			vec2 away = one + 0.15 + 0.7 * dice2(one) - at;
			float d = dot(away, away);
			if (d < first) {
				second = first;
				first = d;
				stone = dice(one + 7.0);
			} else if (d < second) {
				second = d;
			}
		}
	}
	return vec2(sqrt(second) - sqrt(first), stone);
}

// Courses of blocks, each half a block along from the one below: how far
// from the joint, in metres (x), and the number of the block (y).
vec2 courses(vec2 at, vec2 size) {
	float row = floor(at.y / size.y);
	float along = at.x / size.x + 0.5 * mod(row, 2.0);
	vec2 in_block = vec2(fract(along), fract(at.y / size.y));
	vec2 edge = min(in_block, 1.0 - in_block) * size;
	return vec2(min(edge.x, edge.y), dice(vec2(floor(along), row)));
}

// How much of a pattern whose parts are `size` metres shows from here:
// none before it would shimmer.
float shows(float pixel, float size) {
	return 1.0 - smoothstep(0.28, 0.75, pixel / size);
}

// What a surface is made of, at a point: its tone, about 1. No relief: a
// normal bent from a pixel to the next tears the shadows that fall on it.
float made_of(int kind, vec2 at, float pixel) {
	if (kind == 1) {
		vec2 s = stones((at + 0.05 * vec2(uneven(at * 5.0), uneven(at * 5.0 + 9.0))) / vec2(0.32, 0.18));
		float joint = smoothstep(0.03, 0.16, s.x);
		float k = shows(pixel, 0.18);
		return mix(1.0, (0.84 + 0.30 * s.y) * mix(0.74, 1.0, joint) + 0.05, k);
	}
	if (kind == 2) {
		vec2 s = courses(at, vec2(0.62, 0.31));
		float joint = smoothstep(0.004, 0.016, s.x);
		float k = shows(pixel, 0.31);
		return mix(1.0, (0.94 + 0.12 * s.y) * mix(0.80, 1.0, joint), k);
	}
	if (kind == 3) {
		vec2 s = courses(at, vec2(0.23, 0.075));
		float joint = smoothstep(0.003, 0.010, s.x);
		float k = shows(pixel, 0.075);
		return mix(1.0, mix(1.35, 0.80 + 0.32 * s.y, joint), k);
	}
	if (kind == 4) {
		float board = at.x / 0.16;
		float edge = min(fract(board), 1.0 - fract(board));
		float k = shows(pixel, 0.16);
		float grain = uneven(vec2(at.x * 60.0, at.y * 2.0 + floor(board) * 7.0));
		return mix(1.0, (0.86 + 0.2 * dice(vec2(floor(board), 3.0)) + 0.1 * grain) * mix(0.55, 1.0, smoothstep(0.02, 0.08, edge)), k);
	}
	if (kind == 5) {
		float worn = uneven(at * 0.7) * 0.6 + uneven(vec2(at.x * 2.3, at.y * 0.22)) * 0.4;
		return 0.92 + 0.15 * worn + (uneven(at * 28.0) - 0.5) * 0.06 * shows(pixel, 0.04);
	}
	if (kind == 6) {
		// Flat tiles with rounded ends, each course over the next.
		vec2 size = vec2(0.24, 0.20);
		float row = floor(at.y / size.y);
		float along = at.x / size.x + 0.5 * mod(row, 2.0);
		vec2 in_tile = vec2(fract(along) - 0.5, fract(at.y / size.y));
		float end = in_tile.y - 1.3 * in_tile.x * in_tile.x;
		float tile = end < 0.0 ? dice(vec2(floor(along + 0.5), row - 1.0) + 40.0) : dice(vec2(floor(along), row));
		float lip = smoothstep(-0.16, 0.0, end) * (1.0 - step(0.0, end));
		float k = shows(pixel, 0.20);
		return mix(1.0, (0.76 + 0.44 * tile) * (1.0 - 0.55 * lip) + 0.03, k) * (0.90 + 0.20 * uneven(at * 0.9));
	}
	vec2 size = vec2(0.30, 0.19);
	float row = floor(at.y / size.y);
	float along = at.x / size.x + 0.5 * mod(row, 2.0);
	float up = fract(at.y / size.y);
	float gap = min(fract(along), 1.0 - fract(along));
	float k = shows(pixel, 0.19);
	return mix(1.0, (0.80 + 0.40 * dice(vec2(floor(along), row))) * mix(0.62, 1.0, smoothstep(0.0, 0.05, gap)) * mix(1.0, 0.62, smoothstep(0.86, 1.0, up)), k) * (0.90 + 0.20 * uneven(at * 0.9));
}

// The ground's: stones and gravel, earth, the grain of asphalt.
float strewn(float shine, vec2 at, float pixel) {
	if (shine > 0.9) {
		float grain = dice(at * 70.0) - 0.5;
		return 0.97 + 0.06 * uneven(at * 0.6) + grain * 0.16 * shows(pixel, 0.03);
	}
	if (abs(shine - 0.3) < 0.012 || abs(shine - 0.2) < 0.012) {
		// Small stones in fine gravel, a larger one here and there; fewer
		// of them in earth.
		float stony = shine > 0.25 ? 1.0 : 0.55;
		vec2 small = stones(at / 0.06);
		vec2 large = stones(at / 0.19 + 13.0);
		float lies = step(1.0 - 0.7 * stony, fract(small.y * 31.0)) * smoothstep(0.08, 0.30, small.x) * shows(pixel, 0.06);
		float big = step(1.0 - 0.2 * stony, large.y) * smoothstep(0.14, 0.30, large.x) * shows(pixel, 0.19);
		float fine = 0.90 + 0.10 * uneven(at * 30.0) * shows(pixel, 0.03) + 0.05;
		float tone = mix(fine, 0.84 + 0.34 * small.y, lies);
		tone = mix(tone, 0.88 + 0.34 * fract(large.y * 17.0), big);
		return tone * (0.93 + 0.14 * uneven(at * 0.8));
	}
	return 1.0;
}

// The colour of a road's stones (`rustine_game::route::STONES`).
const vec3 PEBBLE = vec3(0.451, 0.392, 0.275);

// Where a road of stones or earth fades into the grass beside it: its
// stones close together by the road, then here and there. The tone, and
// how much of the point is a stone's.
vec2 thinning(float shine, vec2 at, float pixel) {
	float left = clamp(shine / 0.3, 0.0, 1.0);
	// Ragged: further into the grass here than there.
	left = clamp(left + (uneven(at * 1.7) - 0.5) * 0.45 * smoothstep(0.0, 0.2, left), 0.0, 1.0);
	vec2 small = stones(at / 0.06);
	vec2 large = stones(at / 0.19 + 13.0);
	float k = shows(pixel, 0.06);
	float K = shows(pixel, 0.19);
	float is_small = step(fract(small.y * 31.0), left * left) * smoothstep(0.03, 0.2, small.x) * k;
	float is_large = step(1.0 - 0.28 * left, large.y) * smoothstep(0.10, 0.24, large.x) * K;
	float ground = 0.86 + 0.22 * uneven(at * 9.0) * k + 0.06 * uneven(at * 0.8);
	float tone = mix(ground, 0.80 + 0.34 * small.y, is_small);
	tone = mix(tone, 0.86 + 0.5 * fract(large.y * 17.0), is_large);
	return vec2(tone, max(is_small, is_large));
}

void vertex() {
	spot = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	faces = normalize(mat3(MODEL_MATRIX) * NORMAL);
	corner = COLOR.a;
	// The corners' colours are kept in sRGB (`convert::corner`).
	if (!OUTPUT_IS_SRGB) {
		COLOR.rgb = mix(
				pow((COLOR.rgb + vec3(0.055)) * (1.0 / (1.0 + 0.055)), vec3(2.4)),
				COLOR.rgb * (1.0 / 12.92),
				lessThan(COLOR.rgb, vec3(0.04045)));
	}
}

void fragment() {
	vec3 albedo = COLOR.rgb;
	float rough = 0.92;
	float reflects = 0.08;
	float shines = 1.0 - COLOR.a;
	int kind = int(round(shines / 0.02));
	// Of one matter from corner to corner: a verge that fades into the
	// grass goes through every number on its way.
	bool whole = abs(COLOR.a - corner) < 0.002;
	bool made = whole && kind >= 1 && kind <= 7 && faces.y < 0.985;
	if (matter > 0.0) {
		float pixel = max(length(dFdx(spot)), length(dFdy(spot)));
		float told = 1.0;
		if (made) {
			// Along the wall, or across the slope, and up it.
			vec2 level = normalize(vec2(-faces.z, faces.x));
			told = made_of(kind, vec2(dot(spot.xz, level), spot.y / length(faces.xz)), pixel);
		} else if (faces.y > 0.6 && whole) {
			told = strewn(shines, spot.xz, pixel);
		} else if (faces.y > 0.6 && shines > 0.004 && shines < 0.31) {
			vec2 thin = thinning(shines, spot.xz, pixel);
			albedo = mix(albedo, PEBBLE, 0.75 * thin.y * matter);
			told = thin.x;
		}
		albedo *= mix(1.0, told, matter);
	}
	if (made) {
		shines = 0.0;
	}
	if (wet > 0.001 && shines > 0.001) {
		// Stones and earth darken more than they shine.
		albedo *= mix(1.0, SOAKED, min(shines * 2.5, 1.0) * wet);
		// Asphalt holds puddles where it lies a little lower: more of
		// them, and wider, the wetter it is.
		vec3 world = (INV_VIEW_MATRIX * vec4(VERTEX, 1.0)).xyz;
		float low = uneven(world.xz * 0.4) * 0.65 + uneven(world.xz * 1.5 + 31.0) * 0.35;
		float puddle = smoothstep(0.66 - 0.2 * wet, 0.74, low) * smoothstep(0.85, 1.0, shines);
		rough = mix(rough, mix(DAMP, PUDDLE, puddle), shines * wet);
		reflects = mix(reflects, REFLECTS, shines * wet);
	}
	ALBEDO = albedo;
	METALLIC = 0.0;
	SPECULAR = reflects;
	ROUGHNESS = rough;
}
