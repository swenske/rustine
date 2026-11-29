// The velodrome's big screen (`big_screen.rs`): a wall of round lights,
// each a pixel of the page's picture (`page`) or, live, of what the
// screen's own camera sees (`live`) under the page's words. A light's
// edge is as soft as a pixel; far off, where lights are smaller than a
// pixel or two, they melt into their mean as an eye sees them, and do not
// shimmer. Lit from within, it is under no light; `strength` is how bright
// (the painted colours' dimming, as stained glass's).
shader_type spatial;
render_mode unshaded, cull_back, shadows_disabled;

uniform sampler2D page : source_color, filter_linear_mipmap;
uniform sampler2D live : source_color, filter_nearest;
uniform bool live_on = false;
uniform vec2 lights = vec2(144.0, 72.0);
uniform float strength = 1.0;

// A light's radius, in its square; what a square of them lights on
// average.
const float RADIUS = 0.38;
const float SHARE = 0.4536;

void fragment() {
	vec2 cell = UV * lights;
	vec2 middle = (floor(cell) + 0.5) / lights;
	vec3 shown = textureGrad(page, middle, dFdx(UV), dFdy(UV)).rgb;
	if (live_on) {
		shown = max(shown, texture(live, middle).rgb);
	}
	float pixel = length(fwidth(cell));
	float r = length(fract(cell) - 0.5);
	float one = 1.0 - smoothstep(RADIUS - pixel, RADIUS + pixel, r);
	float lit = mix(one, SHARE, smoothstep(0.35, 0.9, pixel));
	// A light out is dark grey on the black board.
	ALBEDO = mix(vec3(0.006), max(shown, vec3(0.02)) * strength, lit);
}
