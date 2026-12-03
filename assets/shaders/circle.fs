#version 330

uniform vec2 _resolution;
uniform vec2 _circle_center;
uniform vec2 _circle_dims;
uniform vec4 _circle_inner_color;
uniform vec4 _circle_outer_color;

void main() {
    float aa_radius = 1;
    vec2 p = gl_FragCoord.xy;
    p.y = _resolution.y - p.y;
    float r = _circle_dims.y / 2;
    vec2 delta = p - _circle_center;
    delta.x /= _circle_dims.x / _circle_dims.y;
    float l = length(delta);
    float sdf = l - r;
    float a = 1.0 - smoothstep(-aa_radius, aa_radius, sdf);
    float r_norm = l / r;
    vec4 color = mix(_circle_inner_color, _circle_outer_color, r_norm);
    gl_FragColor = color / 255;
    gl_FragColor.a *= a;
}
