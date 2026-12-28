#version 330

// standard uniforms
uniform float _current_time;
uniform vec2 _resolution;
uniform vec2 _mouse_pos;

// shader-specific uniforms
uniform vec3 _isometry = vec3(100, 100, 1.1);
uniform float _scale = 120.0;

float sdf_circle(vec2 center, float radius, vec2 sample) {
    return length(center - sample) - radius;
}

float sdf_diamond(float y, float slope, float width, vec2 sample) {
    float dy = abs(sample.y - y);
    float w = dy * slope + width;
    float dx = abs(sample.x) - w;
    return dx;
}

mat2 rot2d(float angle) {
    float c = cos(angle);
    float s = sin(angle);
    return mat2(c, s, -s, c);
}

void main() {

    vec2 coord = gl_FragCoord.xy;

    vec2 origin = _isometry.xy;
    float angle = _isometry.z;

    coord -= origin;

    coord = coord * rot2d(angle - 1.57);

    vec2 unscaled = coord / (0.01 * _scale);

    coord.x /= 0.002 * _scale;
    coord.y /= 0.02 * _scale;

    float len = 400;
    float r_start = 50;

    float field = 0.0;
    float r_slope = -1.5;
    float light_radius = 150;

    float rand = sin(coord.y / 10 + _current_time * 100);

    if(coord.y >= 0) {
        float extra_width = sin(coord.y / 50) * 5;
        float width = r_start - coord.y * r_slope + extra_width + rand * 8;
        field += max(-sdf_diamond(0, -0.3, width, coord), 0);
    }

    float val = step(0, field);

    gl_FragColor = vec4(0, 0, 0, 0);
    gl_FragColor = vec4(vec3(val * (rand * 0.03 + 1.0)), 1);
    gl_FragColor.a = smoothstep(0, 100, field) * 0.45;
    gl_FragColor.a *= smoothstep(0, len, len - coord.y);

    float light_sdf = sdf_circle(vec2(0), 0, unscaled);
    gl_FragColor += vec4(1, 1, 1, 0.2) * (1 - smoothstep(0, light_radius, light_sdf));
}
