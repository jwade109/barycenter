#version 330

uniform float _current_time = 0.3;
uniform vec2 _resolution;
uniform vec4 _color = vec4(0.3, 0.7, 0.2, 1.0);
uniform float _animation_param = 0.0;

float band(float x1, float x2, vec2 uv) {
    float val1 = smoothstep(x1, x1 + 0.003, uv.x - uv.y * 0.2);
    float val2 = 1.0 - smoothstep(x2, x2 + 0.003, uv.x - uv.y * 0.2);
    return val1 * val2;
}

void main() {
    vec2 uv = gl_FragCoord.xy / _resolution;

    float t = _animation_param;
    float speed = 1.5;
    t = fract(_current_time * speed);

    float x1 = 2.5 * t - 1.5;
    float x2 = 2.5 * t - 0.2;
    float val = band(x1, x2, uv);
    gl_FragColor = _color * val;
}
