// The speed camera's blur (`rush.rs`): the picture streams out from where
// the ride is heading, untouched round its middle where the rider is, more
// towards its edges and the faster the ride goes, as what goes past close
// does to an eye (`rustine_game::camera::rush`).
shader_type canvas_item;

uniform sampler2D picture : hint_screen_texture, filter_linear, repeat_disable;
// How much speed is felt, 0 to 1.
uniform float rush = 0.0;
// Where the ride is heading, as shares of the window.
uniform vec2 heading = vec2(0.5, 0.45);

// How many times the picture is looked at along a streak.
const int TAPS = 12;
// How far out from the heading the picture starts to stream, and is
// streaming most: shares of the way to a corner.
const float CALM = 0.38;
const float FULL = 1.0;
// How long a streak is at the corners at full speed: a share of the way
// from the heading.
const float STREAK = 0.11;

void fragment() {
	vec2 out_of = SCREEN_UV - heading;
	// Seen as square pixels, the way to a corner as 1.
	float wide = SCREEN_PIXEL_SIZE.y / SCREEN_PIXEL_SIZE.x;
	float far = length(out_of * vec2(wide, 1.0)) / length(vec2(wide, 1.0) * 0.5);
	float streak = rush * smoothstep(CALM, FULL, far) * STREAK;
	if (streak < 0.0005) {
		discard;
	}
	// Back towards the heading, the nearest weighing most.
	vec3 sum = vec3(0.0);
	float weight = 0.0;
	for (int k = 0; k < TAPS; k++) {
		float t = float(k) / float(TAPS - 1);
		float w = 1.0 - 0.6 * t;
		sum += texture(picture, SCREEN_UV - out_of * streak * t).rgb * w;
		weight += w;
	}
	COLOR = vec4(sum / weight, 1.0);
}
