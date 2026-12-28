#version 330

uniform vec2 _resolution = vec2(1200, 800);
uniform float _current_time = 0.3;
uniform vec2 _mouse_pos = vec2(400, 500);
uniform vec2 _center = vec2(500, 500);
uniform float _radius = 300;
uniform float _heading = 52 * 3.14159 / 180;
uniform float _direction_of_travel = 0.0;

float sdArc(in vec2 p, in vec2 sc, in float ra, float rb) {
    // sc is the sin/cos of the arc's aperture
    p.x = abs(p.x);
    return ((sc.y * p.x > sc.x * p.y) ? length(p - sc * ra) : abs(length(p) - ra)) - rb;
}

float sdRing(in vec2 p, in vec2 n, in float r, in float th) {
    p.x = abs(p.x);
    p = mat2(n.x, n.y, -n.y, n.x) * p;
    return max(abs(length(p) - r) - th * 0.5, length(vec2(p.x, max(0.0, abs(r - p.y) - th * 0.5))) * sign(p.x));
}

float sdSegment(in vec2 p, in vec2 a, in vec2 b) {
    vec2 pa = p - a, ba = b - a;
    float h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h);
}

float sdCircle(vec2 p, float r, float t) {
    float d = abs(length(p) - r) - t;
    return d;
}

mat2 rot2d(float angle) {
    float s = sin(angle);
    float c = cos(angle);
    return mat2(c, -s, s, c);
}

float sdTriangleIsosceles(in vec2 p, in vec2 q) {
    p.x = abs(p.x);
    vec2 a = p - q * clamp(dot(p, q) / dot(q, q), 0.0, 1.0);
    vec2 b = p - q * vec2(clamp(p.x / q.x, 0.0, 1.0), 1.0);
    float s = -sign(q.y);
    vec2 d = min(vec2(dot(a, a), s * (p.x * q.y - p.y * q.x)), vec2(dot(b, b), s * (p.y - q.y)));
    return -sqrt(d.x) * sign(d.y);
}

vec2 angle2vec(float angle) {
    return vec2(cos(angle), sin(angle));
}

// float angular_bar(vec2 p, float r, float t, float a) {
//     a = a / 2;
//     p = rot2d(-a) * p;
//     float th = 15;
//     vec2 cs = vec2(cos(a), sin(a));
//     return sdRing(p, cs, r, t);
// }

void main() {

    vec2 uv = gl_FragCoord.xy / _resolution;
    uv.y = -uv.y;

    // normalized pixel coordinates
    vec2 p = (2.0 * gl_FragCoord.xy - _resolution.xy) / min(_resolution.x, _resolution.y);

    p = (gl_FragCoord.xy - _center);

    float radius = max(_radius, 250);

    float major_tick_length = radius / 25;
    float minor_tick_length = radius / 500;

    float triangle_width = radius / 26;
    float triangle_height = radius / 22;

    gl_FragColor = vec4(0, 0, 0, 0);

    // tick marks
    {
        int n_major_ticks = 12;
        float radians_per_major_tick = 360.0 / n_major_ticks * 3.14159 / 180;

        int n_minor_ticks = n_major_ticks * 4;
        float radians_per_minor_tick = 360.0 / n_minor_ticks * 3.14159 / 180;

        float sdf = 9999999;

        for(int i = 0; i < n_minor_ticks; ++i) {
            float a = i * radians_per_minor_tick;
            float offset = -_heading;
            a += offset;
            vec2 p1 = angle2vec(a) * (radius - minor_tick_length / 2);
            vec2 p2 = angle2vec(a) * (radius + minor_tick_length / 2);

            float d = sdSegment(p, p1, p2) - 2;
            sdf = min(sdf, d);
        }

        for(int i = 0; i < n_major_ticks; ++i) {
            float a = i * radians_per_major_tick;
            float offset = -_heading;
            a += offset;
            vec2 p1 = angle2vec(a) * (radius - major_tick_length / 2);
            vec2 p2 = angle2vec(a) * (radius + major_tick_length / 2);

            float d = sdSegment(p, p1, p2) - 2;
            sdf = min(sdf, d);
        }

        float w = 1.0 - smoothstep(-2, 2, sdf);
        vec4 c = vec4(1);
        gl_FragColor = mix(gl_FragColor, c, w);
    }

    // north arrow
    {
        vec2 p = rot2d(-_heading) * p;
        p = vec2(0, radius - major_tick_length) - p;
        float d = sdTriangleIsosceles(p, vec2(triangle_width, triangle_height) / 1.4);
        float r = smoothstep(1, -1, d);
        gl_FragColor = mix(gl_FragColor, vec4(1, 1, 1, 1), r);
    }

    // current velocity arrow
    {
        vec2 p = rot2d(-_heading + _direction_of_travel) * p;
        p = vec2(0, radius - major_tick_length) - p;
        float d = sdTriangleIsosceles(p, vec2(triangle_width, triangle_height) / 1.4);
        float r = smoothstep(1, -1, d);
        gl_FragColor = mix(gl_FragColor, vec4(0, 1, 0, 1), r);
    }

    // current heading arrow
    {
        vec2 p = vec2(0, radius - major_tick_length) - p;
        float d = sdTriangleIsosceles(p, vec2(triangle_width, triangle_height));
        float r = smoothstep(1, -1, d);
        gl_FragColor = mix(gl_FragColor, vec4(1.0, 0.2, 0.2, 1.0), r);
    }
}
