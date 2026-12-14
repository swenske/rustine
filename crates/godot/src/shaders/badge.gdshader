// An achievement's badge, an embroidered patch the shape of a rustine
// (`menus/screens/achievements.rs`; the owner's canvas « Hauts faits :
// nouveaux badges » of 2026-12-14, whose website's copy is `badge` in
// `crates/server/web/theme.css`): a rim of metal, the tier's, round a
// cloth of the family's colour, stitched with a thread of that metal,
// tilted 5° as if sewn on by hand. Reached, a shine sweeps over it; in
// platinum and above it sparkles, and the legendary's rim is a rainbow
// that turns. One done again has its three stars under it, those earned
// in gold.
//
// Drawn in two parts, either side of the glyph, a label of its own:
// `part` 0 the shadow, the rim, the cloth and its stitches; 1 the shine,
// the sparkles and the stars. Its colours are worked out as a file keeps
// them, and made the window's at the end where it mixes light as light
// (`linear_out`, the hidden `--hdr`).
shader_type canvas_item;

// How big the patch is, pixels, and where it starts in the rectangle
// drawn (which leaves room round it for the sparkles and under it for
// the stars).
uniform float side = 66.0;
uniform vec2 origin = vec2(0.0);
uniform vec2 drawn = vec2(66.0);
// The family's colour, as a file keeps it.
uniform vec3 cloth = vec3(0.91, 0.44, 0.31);
// 0 locked, 1 bronze, 2 silver, 3 gold, 4 platinum, 5 the legendary.
uniform int metal = 0;
// Its stars: none (0), else how many of the three are earned.
uniform bool starred = false;
uniform int earned = 0;
// The climber's polka dots.
uniform bool dots = false;
// When its shine and sparkles start, seconds: badges side by side are
// not in step.
uniform float delay = 0.0;
uniform int part = 0;
uniform bool linear_out = false;

const float TILT = 0.0872665; // 5°
const vec3 INK = vec3(0.169, 0.176, 0.259); // #2b2d42
const vec3 NIGHT = vec3(0.078, 0.086, 0.165); // #14162a
const vec3 SLATE = vec3(0.290, 0.302, 0.400); // #4a4d66

vec3 hex(int c) {
	return vec3(float((c >> 16) & 255), float((c >> 8) & 255), float(c & 255)) / 255.0;
}

// A gradient of five colours, the first at 0, the last at 1.
vec3 ramp(float t, vec3 c0, float s1, vec3 c1, float s2, vec3 c2, float s3, vec3 c3, vec3 c4) {
	t = clamp(t, 0.0, 1.0);
	if (t < s1) return mix(c0, c1, t / s1);
	if (t < s2) return mix(c1, c2, (t - s1) / (s2 - s1));
	if (t < s3) return mix(c2, c3, (t - s2) / (s3 - s2));
	return mix(c3, c4, (t - s3) / (1.0 - s3));
}

// The metal of the rim, along its gradient, light at its top left.
vec3 metal_at(float t) {
	if (metal == 1) return ramp(t, hex(0xf8d6b0), 0.28, hex(0xd0915a), 0.58, hex(0x8a5126), 0.80, hex(0xc98a4b), hex(0xf1c08f));
	if (metal == 2) return ramp(t, hex(0xffffff), 0.28, hex(0xc9d1da), 0.58, hex(0x7f8b98), 0.80, hex(0xc3ccd6), hex(0xf4f7fa));
	if (metal == 3) return ramp(t, hex(0xfff6c9), 0.28, hex(0xf0c24b), 0.58, hex(0xa8740f), 0.80, hex(0xe5b23a), hex(0xfff0b0));
	if (metal >= 4) return ramp(t, hex(0xffffff), 0.22, hex(0xe4ebf3), 0.52, hex(0x93a7be), 0.76, hex(0xdbe4ef), hex(0xffffff));
	return ramp(t, hex(0xa3a6b8), 0.225, hex(0x888ba0), 0.45, hex(0x6c6f86), 0.725, hex(0x595c73), hex(0x45485f));
}

// The thread of the stitches.
vec3 thread() {
	if (metal == 1) return hex(0xf3cfa3);
	if (metal == 2) return hex(0xeef2f6);
	if (metal == 3) return hex(0xffe89a);
	if (metal >= 4) return hex(0xffffff);
	return hex(0x9a9db0);
}

// The legendary's rainbow, `a` turns round from the top.
vec3 rainbow(float a) {
	float k = fract(a) * 7.0;
	int i = int(floor(k));
	vec3 c[8] = vec3[8](hex(0xff5e5e), hex(0xffb347), hex(0xffe66d), hex(0x6bdb8f),
		hex(0x4dc9ff), hex(0x7a8cff), hex(0xd77bff), hex(0xff5e5e));
	return mix(c[i], c[min(i + 1, 7)], fract(k));
}

// How far outside a box of half-size `h` rounded by `r` a point is.
float round_box(vec2 p, float h, float r) {
	vec2 q = abs(p) - vec2(h - r);
	return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

// How far along the edge of that box a point is, from its top left,
// clockwise; and the edge's length.
float along(vec2 p, float h, float r, out float whole) {
	float a = h - r;
	float quarter = 1.5707963 * r;
	whole = 8.0 * a + 4.0 * quarter;
	if (p.y <= -a && abs(p.x) <= a) return p.x + a;
	if (p.x >= a && p.y <= -a) return 2.0 * a + (atan(p.y + a, p.x - a) + 1.5707963) * r;
	if (p.x >= a && abs(p.y) <= a) return 2.0 * a + quarter + p.y + a;
	if (p.x >= a && p.y >= a) return 4.0 * a + quarter + atan(p.y - a, p.x - a) * r;
	if (p.y >= a && abs(p.x) <= a) return 4.0 * a + 2.0 * quarter + a - p.x;
	if (p.x <= -a && p.y >= a) return 6.0 * a + 2.0 * quarter + (atan(p.y - a, p.x + a) - 1.5707963) * r;
	if (p.x <= -a && abs(p.y) <= a) return 6.0 * a + 3.0 * quarter + a - p.y;
	return 8.0 * a + 3.0 * quarter + (atan(p.y + a, p.x + a) + 3.1415927) * r;
}

// A star of five points, its point up, `r` from its middle to a point.
float star5(vec2 p, float r, float rf) {
	p.y = -p.y;
	const vec2 k1 = vec2(0.809016994375, -0.587785252292);
	const vec2 k2 = vec2(-0.809016994375, -0.587785252292);
	p.x = abs(p.x);
	p -= 2.0 * max(dot(k1, p), 0.0) * k1;
	p -= 2.0 * max(dot(k2, p), 0.0) * k2;
	p.x = abs(p.x);
	p.y -= r;
	vec2 ba = rf * vec2(-k1.y, k1.x) - vec2(0.0, 1.0);
	float h = clamp(dot(p, ba) / dot(ba, ba), 0.0, r);
	return length(p - ba * h) * sign(p.y * ba.x - p.x * ba.y);
}

// A sparkle of four points, `r` from its middle to a point.
float sparkle(vec2 p, float r) {
	vec2 q = abs(p) / r;
	vec2 n = normalize(vec2(2.0, 8.0));
	float d = max(dot(q - vec2(1.0, 0.0), n), dot(q.yx - vec2(1.0, 0.0), n));
	return d * r;
}

vec2 turned(vec2 p, float a) {
	return vec2(cos(a) * p.x - sin(a) * p.y, sin(a) * p.x + cos(a) * p.y);
}

// Lays `c`, `a` of it, over what is there (premultiplied).
void over(inout vec4 acc, vec3 c, float a) {
	acc.rgb = c * a + acc.rgb * (1.0 - a);
	acc.a = a + acc.a * (1.0 - a);
}

float inside(float d, float aa) {
	return clamp(0.5 - d / aa, 0.0, 1.0);
}

vec3 srgb_to_linear(vec3 c) {
	return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c));
}

void fragment() {
	float s = side;
	vec2 p = UV * drawn - origin;
	float aa = max(fwidth(p.x), 1e-3) * 1.2;
	// The patch, tilted: its own frame, from its middle.
	vec2 l = turned(p - vec2(0.5 * s), TILT);
	bool reached = metal > 0;
	vec4 acc = vec4(0.0);

	if (part == 0) {
		// Its shadow on the page.
		vec2 below = turned(p - vec2(0.5 * s, 0.554 * s), TILT);
		float shade = 1.0 - smoothstep(-0.07 * s, 0.07 * s, round_box(below, 0.46 * s, 0.2944 * s));
		over(acc, INK, 0.28 * shade);
		// The rim.
		float rim = inside(round_box(l, 0.46 * s, 0.2944 * s), aa);
		vec2 way = vec2(0.5736, 0.8192);
		vec3 m = metal_at(dot(l, way) / (0.92 * s * 1.3928) + 0.5);
		if (metal == 5) {
			m = rainbow(atan(l.x, -l.y) / 6.2831853 - TIME / 3.2);
		}
		over(acc, m, rim);
		// The cloth: enamel, light at its top left, a weave over it.
		float cloth_in = inside(round_box(l, 0.40 * s, 0.216 * s), aa);
		vec2 focus = vec2(-0.144 * s, -0.192 * s);
		float t = length(l - focus) / (0.804 * s);
		vec3 c;
		if (dots && reached) {
			c = ramp(t, hex(0xffffff), 0.275, hex(0xfffaf6), 0.55, hex(0xfff4ec), 0.775, hex(0xf8e8df), hex(0xf1ddd2));
			float tile = 0.176 * s;
			vec2 cell = mod(l + vec2(0.4 * s), tile) - vec2(0.5 * tile);
			float dot_in = 1.0 - smoothstep(0.212 * tile, 0.233 * tile, length(cell));
			c = mix(c, cloth, dot_in);
		} else {
			vec3 base = reached ? cloth : mix(cloth, SLATE, 0.78);
			c = ramp(t, mix(base, vec3(1.0), 0.38), 0.24, mix(base, vec3(1.0), 0.19), 0.48, base, 0.74, mix(base, NIGHT, 0.19), mix(base, NIGHT, 0.38));
		}
		float weave = step(mod(dot(l, vec2(0.7071, -0.7071)), 5.0), 2.0);
		c = mix(c, vec3(1.0), 0.07 * weave);
		over(acc, c, cloth_in);
		// The stitches, dashed.
		float width = max(1.0, floor(0.018 * s + 0.5));
		float edge = round_box(l, 0.35 * s, 0.154 * s);
		float band = inside(edge, aa) - inside(edge + width, aa);
		float whole;
		float at = along(l, 0.35 * s, 0.154 * s, whole);
		float dashes = max(4.0, floor(whole / (3.0 * width) / 2.0) * 2.0);
		float dash = step(fract(at / whole * dashes), 0.5);
		over(acc, dots ? cloth : thread(), 0.9 * band * dash);
	} else {
		if (reached) {
			// A shine sweeping over it, every 4.2 s.
			float box = 0.92 * s;
			float wide = 0.3 * box;
			float phase = mod(TIME - delay, 4.2) / 4.2;
			float x = phase < 0.55
				? mix(-1.8 * wide, 4.2 * wide, smoothstep(0.0, 1.0, phase / 0.55))
				: 4.2 * wide;
			float left = -0.46 * s;
			float middle = left + 0.5 * wide;
			float ex = (l.x - x - middle) + 0.3249 * l.y + middle;
			float rel = (ex - left) / wide;
			float shine = 0.78 * max(0.0, 1.0 - abs(2.0 * rel - 1.0));
			shine *= inside(round_box(l, 0.46 * s, 0.2944 * s), aa);
			over(acc, vec3(1.0), shine);
		}
		if (metal >= 4) {
			// Sparkles, in platinum and the legendary.
			vec3 at[3] = vec3[3](vec3(0.88, 0.08, 0.2), vec3(0.01, 0.71, 0.14), vec3(0.095, 0.155, 0.11));
			float late[3] = float[3](0.0, 0.8, 1.6);
			for (int k = 0; k < 3; k++) {
				float phase = mod(TIME - delay - late[k], 2.6) / 2.6;
				float up = phase < 0.5 ? smoothstep(0.0, 1.0, phase / 0.5) : smoothstep(0.0, 1.0, (1.0 - phase) / 0.5);
				float r = 0.5 * at[k].z * s * mix(0.3, 1.0, up);
				vec2 q = turned(p - at[k].xy * s, -0.7853982 * up);
				float d = sparkle(q, r);
				over(acc, hex(0xffe696), 0.9 * up * (1.0 - smoothstep(0.0, 0.03 * s, d)) * 0.6);
				over(acc, vec3(1.0), up * inside(d, aa));
			}
		}
		if (starred && reached) {
			// Its three stars under it, the middle one bigger and higher.
			for (int k = 0; k < 3; k++) {
				float b = k == 1 ? 0.28 * s : 0.25 * s;
				float x0 = k == 0 ? 0.102 * s : (k == 1 ? 0.36 * s : 0.648 * s);
				float y1 = k == 1 ? 1.075 * s : 1.10 * s;
				vec2 middle = vec2(x0 + 0.5 * b, y1 - b + 0.5175 * b);
				float r = 0.425 * b;
				bool won = k < earned;
				float d = star5(p - middle, r, 0.49);
				float lift = 0.018 * s;
				float dropped = star5(p - middle - vec2(0.0, lift), r, 0.49);
				over(acc, INK, (won ? 0.35 : 0.25) * (1.0 - smoothstep(-0.5 * lift, 0.5 * lift, dropped)));
				if (won) {
					float glow = max(2.0, 0.03 * s);
					over(acc, hex(0xffd166), 0.75 * (1.0 - smoothstep(0.0, 2.0 * glow, d)) * 0.7);
				}
				float alpha = won ? 1.0 : 0.8;
				float stroke = 0.0708 * b;
				over(acc, won ? hex(0xffd166) : hex(0xfbf5ea), alpha * inside(d, aa));
				over(acc, INK, alpha * inside(abs(d) - 0.5 * stroke, aa));
			}
		}
	}
	vec3 rgb = acc.a > 0.0 ? acc.rgb / acc.a : vec3(0.0);
	if (linear_out) {
		rgb = srgb_to_linear(rgb);
	}
	COLOR = vec4(rgb, acc.a);
}
