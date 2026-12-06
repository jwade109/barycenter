#version 330

uniform float _current_time = 0.3;
uniform vec4 _color_bg = vec4(0.3, 0.7, 0.2, 1.0);
uniform vec4 _color_wipe = vec4(0.17, 0.49, 0.78, 1.0);
uniform vec2 _lower = vec2(300, 600);
uniform vec2 _dims = vec2(250, 45);

float sdBox(vec2 p, vec2 b) {
    vec2 d = abs(p) - b;
    return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0);
}

void main() {
    vec2 uv = (gl_FragCoord.xy - _lower) / _dims;

    if(uv.x > 1 || uv.y > 1 || uv.x < 0 || uv.y < 0) {
        return;
    }

    vec2 button_pixels = uv * _dims;

    float val = sdBox(button_pixels, _dims);

    float t = abs(sin(_current_time));
    float wipe_param = t;

    float wipe_x = wipe_param * _dims.x;

    float wipe = smoothstep(wipe_x - 1, wipe_x + 1, button_pixels.x);

    float alpha = 1.0 - smoothstep(-3, 0, val);

    gl_FragColor = mix(_color_bg, _color_wipe, wipe);
    gl_FragColor.a = alpha;
}
