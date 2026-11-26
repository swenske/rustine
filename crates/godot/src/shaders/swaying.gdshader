// What sways in the wind (the trees, what grows under them): the one
// material for every pixel (`mesh::material`: the colour in the corners,
// kept in sRGB and read back as linear, rough), each corner moved along
// the wind by as much as it says it sways
// (`rustine_game::geometry::FlatMesh::sways`: its colour's fourth number,
// 1 less it; none at a tree's foot, most at its top).
//
// A gust goes down the wind, long against a crown, so that a tree leans
// and swings almost as one piece, the next one a moment later. It goes by
// Godot's own clock (`TIME`): Godot then knows where each corner was a
// frame ago, and what smooths the picture over the frames (TAA, FSR 2)
// follows the leaves instead of smearing them. `held` is how long the
// world has stood still since the start, taken off that clock: a photo's
// trees hold their lean.
//
// Unlike the land's shader this one moves the corners: Godot draws these
// squares' shadows and depth with it, so only what sways is drawn with
// it.
shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, diffuse_burley, specular_schlick_ggx;

// Which way the wind blows (east, south), as long as it is strong: 0 to 1
// and a little more.
uniform vec2 wind = vec2(0.0, 0.0);
// Seconds the world has stood still.
uniform float held = 0.0;

// How far the top of the tallest tree goes in the hardest wind, metres.
const float FURTHEST_M = 0.7;
// A gust and the swell under it: how fast they come (whole turns in an
// hour of Godot's clock, which starts again then), and how long they are
// along the wind.
const float GUST = 1.9007;
const float SWELL = 0.69988;
const float GUST_PER_M = 0.14;
const float SWELL_PER_M = 0.05;

void vertex() {
	// The corners' colours are kept in sRGB (`convert::corner`).
	if (!OUTPUT_IS_SRGB) {
		COLOR.rgb = mix(
				pow((COLOR.rgb + vec3(0.055)) * (1.0 / (1.0 + 0.055)), vec3(2.4)),
				COLOR.rgb * (1.0 / 12.92),
				lessThan(COLOR.rgb, vec3(0.04045)));
	}
	float sways = 1.0 - COLOR.a;
	float strength = length(wind);
	if (sways > 0.001 && strength > 0.001) {
		vec2 along = wind / strength;
		vec3 world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
		float where = dot(world.xz, along);
		float t = TIME - held;
		float gust = 0.6 * sin(where * GUST_PER_M - t * GUST)
				+ 0.4 * sin(where * SWELL_PER_M - t * SWELL + 1.3);
		// Leaning with the wind, swinging about that lean.
		float by = sways * FURTHEST_M * strength * (0.4 + 0.6 * gust);
		VERTEX.xz += along * by;
	}
}

void fragment() {
	ALBEDO = COLOR.rgb;
	METALLIC = 0.0;
	SPECULAR = 0.08;
	ROUGHNESS = 0.92;
}
