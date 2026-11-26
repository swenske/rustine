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

void vertex() {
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
